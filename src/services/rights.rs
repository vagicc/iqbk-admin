//! 权限服务 —— 权限点（可访问路径）的维护与鉴权判定
//!
//! 本文件回答两个问题：
//!
//! 1. **维护**：`rights` 表里有哪些权限点，怎么增删改（管理页面用）；
//! 2. **判定**：[`RightsService::permit`] 给定「路径 + 角色」，判断能不能进。
//!
//! 权限点的本质是「一条两段式路径」，如 `admins/index`；角色（`roles.rights`）
//! 存的是这些权限点的 ID 数组。`middleware::Session` 每次请求都会调用本文件的
//! 判定逻辑，所以这里是整个后台的安全入口。
//!
//! # 本文件用到的 Rust 概念
//!
//! - **`find_or_create` 的「查不到就建」**：`if let Some(r) = ...` 命中就直接返回，
//!   落空则继续往下走创建，是 `Option` 提前返回（early return）的典型写法。
//! - **`Option::and_then` 链**：`role.and_then(|r| r.rights)` 把
//!   `Option<Model>` 压成 `Option<Option<Vec<i32>>>` → `Option<Vec<i32>>`，
//!   再 `.map(...).unwrap_or(false)` 得到布尔值——全程无需 `unwrap`。
//! - **`ids.contains(&right.right_id)`**：切片线性查找，权限几十条，够用。
//! - **`use` 写在函数体内**：`permit` 里只在局部用到 `roles` 实体，
//!   把 `use` 放进函数体可以缩小作用域、避免顶部导入过长。
//! - **`#[derive(Debug, Deserialize)]`**：`CreateRightsInput` 既能从表单也能从
//!   JSON 反序列化，`Debug` 便于日志打印。
//! - **`AppResult<T>` + `?`**：所有数据库操作统一转成 `AppError`。
//! - **`Result::rows_affected`**：删除后返回真正被删的行数，便于调用方判断。

use crate::common::pager::PageParams;
use crate::common::response::PagedData;
use crate::entities::rights::{Column, Entity as RightsEntity, Model as RightsModel};
use crate::error::{AppError, AppResult};

use sea_orm::{
    ActiveModelTrait, ColumnTrait, EntityTrait, IntoActiveModel, ModelTrait, PaginatorTrait,
    QueryFilter, QueryOrder, QuerySelect, Set,
};
use serde::Deserialize;

/// 权限业务服务（无状态，方法均为关联函数）
pub struct RightsService;

impl RightsService {
    /// 分页获取权限列表，按权限 ID 倒序
    pub async fn list(
        db: &sea_orm::DatabaseConnection,
        params: &PageParams,
    ) -> AppResult<PagedData<RightsModel>> {
        // 总数（u64 → i64）
        let total = RightsEntity::find().count(db).await? as i64;
        // 当前页
        let items = RightsEntity::find()
            .order_by_desc(Column::RightId)
            .limit(params.limit())
            .offset(params.offset())
            .all(db)
            .await?;

        Ok(PagedData::new(items, total, params.page, params.per_page))
    }

    /// 根据 `path_full` 查找权限；**不存在则自动创建一条**
    ///
    /// 这是旧项目遗留的行为：新页面上线后第一次被访问时会自动登记权限点
    /// （默认没有任何角色拥有它），管理员随后可在角色页勾选授权。
    /// 好处是不会因为「查不到权限」而让页面直接报错。
    pub async fn find_or_create(
        db: &sea_orm::DatabaseConnection,
        path_full: &str,
    ) -> AppResult<RightsModel> {
        // 先查是否存在；命中直接返回（`if let Some` 提前返回）
        if let Some(r) = RightsEntity::find()
            .filter(Column::PathFull.eq(path_full))
            .one(db)
            .await?
        {
            return Ok(r);
        }

        // 不存在则创建：只填路径，名称/说明留空待人工补
        let model = RightsModel {
            right_id: 0, // 占位，下面改成 NotSet
            right_name: None,
            path_full: path_full.to_string(),
            right_detail: None,
        };

        // 主键必须为 NotSet，否则会显式插入 right_id=0
        let mut active = model.into_active_model();
        active.right_id = sea_orm::ActiveValue::NotSet;

        Ok(RightsEntity::insert(active).exec_with_returning(db).await?)
    }

    /// 根据主键查找权限（编辑页回填用）
    pub async fn find_by_id(
        db: &sea_orm::DatabaseConnection,
        id: i32,
    ) -> AppResult<Option<RightsModel>> {
        Ok(RightsEntity::find_by_id(id).one(db).await?)
    }

    /// 判断某角色是否有权访问某规范化路径（与旧项目 `rights_model::permit` 一致）
    ///
    /// 规则：
    ///
    /// - 超级管理组（`role_id == 1`）拥有全部权限，直接放行；
    /// - 其他角色必须在其 `rights` 数组中包含该路径对应的权限 ID；
    /// - 权限表中不存在的路径会被自动登记，并且只有超级管理组可用。
    ///
    /// # 参数说明
    ///
    /// `path_full` 应当是**已规范化**的路径（只保留前两段），
    /// 规范化工作由调用方（`middleware::session`）完成。
    pub async fn permit(
        db: &sea_orm::DatabaseConnection,
        path_full: &str,
        role_id: i32,
    ) -> AppResult<bool> {
        // 取权限点；没有就顺手创建一条（默认不授权给普通角色）
        let right = match RightsEntity::find()
            .filter(Column::PathFull.eq(path_full))
            .one(db)
            .await?
        {
            Some(right) => right,
            None => {
                let right = Self::find_or_create(db, path_full).await?;
                // 新登记的路径默认只有超级管理组可用，其他角色需在权限页勾选授权
                if role_id != 1 {
                    return Ok(false);
                }
                right
            }
        };

        // 超级管理员无条件放行
        if role_id == 1 {
            return Ok(true);
        }

        // 局部引入实体，避免顶部 `use` 过长
        use crate::entities::roles;
        let role = roles::Entity::find_by_id(role_id).one(db).await?;
        // Option 链：角色存在 → 有 rights 列 → 数组里含该权限 ID；任一环节缺失即 false
        Ok(role
            .and_then(|role| role.rights)
            .map(|ids| ids.contains(&right.right_id))
            .unwrap_or(false))
    }

    /// 获取全部权限（角色编辑页的复选框列表用，顺序稳定便于人工比对）
    pub async fn all(db: &sea_orm::DatabaseConnection) -> AppResult<Vec<RightsModel>> {
        Ok(RightsEntity::find()
            .order_by_asc(Column::RightId)
            .all(db)
            .await?)
    }

    /// 创建权限点
    ///
    /// 同样要把主键置为 `NotSet`，交给数据库自增。
    pub async fn create(
        db: &sea_orm::DatabaseConnection,
        input: CreateRightsInput,
    ) -> AppResult<RightsModel> {
        let model = RightsModel {
            right_id: 0, // 占位
            right_name: input.right_name,
            path_full: input.path_full,
            right_detail: input.right_detail,
        };

        let mut active = model.into_active_model();
        active.right_id = sea_orm::ActiveValue::NotSet;

        Ok(RightsEntity::insert(active).exec_with_returning(db).await?)
    }

    /// 更新权限点的名称、路径与说明（主键与 ID 数组不受影响）
    pub async fn update(
        db: &sea_orm::DatabaseConnection,
        id: i32,
        input: CreateRightsInput,
    ) -> AppResult<RightsModel> {
        // 先确认存在，否则 404
        let rights = RightsEntity::find_by_id(id)
            .one(db)
            .await?
            .ok_or_else(|| AppError::NotFound(format!("权限 ID={} 不存在", id)))?;

        let mut active = rights.into_active_model();
        active.right_name = Set(input.right_name);
        active.path_full = Set(input.path_full);
        active.right_detail = Set(input.right_detail);

        Ok(active.update(db).await?)
    }

    /// 删除权限点，返回删除行数（正常为 1）
    ///
    /// 注意：`roles.rights` 数组里残留的旧 ID 不会自动清理，
    /// 只是匹配不到任何权限点，等同于「无权限」，不影响安全。
    pub async fn delete(db: &sea_orm::DatabaseConnection, id: i32) -> AppResult<u64> {
        let rights = RightsEntity::find_by_id(id)
            .one(db)
            .await?
            .ok_or_else(|| AppError::NotFound(format!("权限 ID={} 不存在", id)))?;

        let result = rights.delete(db).await?;
        Ok(result.rows_affected)
    }
}

/// 创建 / 更新权限点的输入参数（两者字段一致，共用此结构）
#[derive(Debug, Deserialize)]
pub struct CreateRightsInput {
    /// 权限名称（可空，仅用于展示）
    pub right_name: Option<String>,
    /// 完整路径，如 `admins/index`（不可空，是权限的唯一标识）
    pub path_full: String,
    /// 权限说明（可空，备注用）
    pub right_detail: Option<String>,
}
