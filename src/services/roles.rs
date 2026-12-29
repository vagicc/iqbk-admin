//! 角色服务 —— 角色组及其权限集合的增删改查
//!
//! 角色是权限体系的中间层：`admins.role` 指向角色，角色持有若干权限 ID
//! （`roles.rights`，PostgreSQL 原生数组 `int4[]`）。本文件负责维护这张表，
//! 被 `controllers/roles.rs`（JSON API）与 `pages/roles.rs`（HTML 页面）共同调用。
//!
//! # 本文件用到的 Rust 概念
//!
//! - **`Option<Vec<i32>>` 的双层含义**：外层 `Option` 表示「该列可为 NULL」，
//!   内层 `Vec` 表示「权限 ID 是一组」；读取时用 `unwrap_or_default()` 得到空 Vec。
//! - **DTO 与 Model 分离**：`CreateRoleInput` / `UpdateRoleInput` 是外部输入
//!   （`#[derive(Deserialize)]`），`RoleResponse` 是输出（`#[derive(Serialize)]`），
//!   这样数据库结构变化不会直接影响接口契约。
//! - **`From<RoleModel> for RoleResponse`**：实现标准库 `From`，于是
//!   `RoleResponse::from(model)` 与 `model.into()` 两种写法都可用，避免手写转换函数。
//! - **`ActiveModel` + `Set`**：更新时逐个字段赋 `Set(...)`，未赋值的列保持
//!   `NotSet`，不会被写进 UPDATE 语句。
//! - **`ok_or_else(|| ...)`**：把 `Option` 转成 `Result`，「查不到」→ 404 语义的错误，
//!   闭包保证错误信息只在真正出错时才拼接。
//! - **`?` 运算符与 `AppResult`**：数据库/业务错误统一收敛为 `AppError`。

use crate::common::pager::PageParams;
use crate::common::response::PagedData;
use crate::entities::roles::{Column, Entity as RoleEntity, Model as RoleModel};
use crate::error::{AppError, AppResult};

use sea_orm::{
    ActiveModelTrait, ColumnTrait, EntityTrait, IntoActiveModel, ModelTrait, PaginatorTrait,
    QueryOrder, QuerySelect, Set,
};
use serde::{Deserialize, Serialize};

/// 角色业务服务（无状态，方法均为关联函数）
pub struct RoleService;

impl RoleService {
    /// 分页获取角色列表，按 ID 倒序
    ///
    /// 两次查询：先 `count` 总数，再 `LIMIT/OFFSET` 取当前页。
    pub async fn list(
        db: &sea_orm::DatabaseConnection,
        params: &PageParams,
    ) -> AppResult<PagedData<RoleModel>> {
        // 总数（count 返回 u64，转 i64 供 PagedData 使用）
        let total = RoleEntity::find().count(db).await? as i64;
        // 当前页数据
        let items = RoleEntity::find()
            .order_by_desc(Column::Id)
            .limit(params.limit())
            .offset(params.offset())
            .all(db)
            .await?;

        Ok(PagedData::new(items, total, params.page, params.per_page))
    }

    /// 根据主键查找单个角色
    ///
    /// 返回 `Ok(None)` 表示「没有这条记录」，与查询失败（`Err`）区分开，
    /// 调用方（如编辑页回填、鉴权）需要分别处理。
    pub async fn find_by_id(
        db: &sea_orm::DatabaseConnection,
        id: i32,
    ) -> AppResult<Option<RoleModel>> {
        Ok(RoleEntity::find_by_id(id).one(db).await?)
    }

    /// 获取全部角色（用于管理员表单里的「所属角色」下拉框）
    pub async fn all(db: &sea_orm::DatabaseConnection) -> AppResult<Vec<RoleModel>> {
        Ok(RoleEntity::find().order_by_desc(Column::Id).all(db).await?)
    }

    /// 创建角色
    ///
    /// 主键占位 0 后必须改为 `NotSet`，否则 SeaORM 会显式插入 `id = 0`，
    /// 破坏数据库的自增序列。`exec_with_returning` 会把数据库生成的行（含自增 ID）返回。
    pub async fn create(
        db: &sea_orm::DatabaseConnection,
        input: CreateRoleInput,
    ) -> AppResult<RoleModel> {
        // 用 Model 当数据容器，随后转成 ActiveModel
        let model = RoleModel {
            id: 0, // 占位，下面改成 NotSet
            name: input.name,
            rights: Some(input.rights), // 空数组也会写入，表示「有角色但无权限」
            default: input.default,
        };

        // 主键必须为 NotSet，否则会显式插入 id=0
        let mut active = model.into_active_model();
        active.id = sea_orm::ActiveValue::NotSet;

        Ok(RoleEntity::insert(active).exec_with_returning(db).await?)
    }

    /// 更新角色（整行覆盖：名称、权限数组、默认配置）
    ///
    /// 若 ID 不存在，`ok_or_else` 会转成 `AppError::NotFound`（HTTP 404）。
    pub async fn update(
        db: &sea_orm::DatabaseConnection,
        id: i32,
        input: UpdateRoleInput,
    ) -> AppResult<RoleModel> {
        // 先取原行，拿不到直接报错
        let role = RoleEntity::find_by_id(id)
            .one(db)
            .await?
            .ok_or_else(|| AppError::NotFound(format!("角色 ID={} 不存在", id)))?;

        // 只覆盖表单提交的字段
        let mut active = role.into_active_model();
        active.name = Set(input.name);
        active.rights = Set(Some(input.rights));
        active.default = Set(input.default);

        Ok(active.update(db).await?)
    }

    /// 删除角色，返回受影响行数（正常为 1）
    ///
    /// 先 `find_by_id` 确认存在，避免「删了不存在的 ID 却返回成功」。
    pub async fn delete(db: &sea_orm::DatabaseConnection, id: i32) -> AppResult<u64> {
        let role = RoleEntity::find_by_id(id)
            .one(db)
            .await?
            .ok_or_else(|| AppError::NotFound(format!("角色 ID={} 不存在", id)))?;

        let result = role.delete(db).await?;
        Ok(result.rows_affected)
    }

    /// 从角色模型解析出权限 ID 列表（`None` → 空 Vec）
    ///
    /// 写成独立函数是因为「角色 → 权限 ID」的转换在多处（鉴权、编辑页回填）都要用，
    /// 统一入口避免漏掉 `unwrap_or_default()` 而触发 `Option` 解包 panic。
    pub fn parse_rights(model: &RoleModel) -> Vec<i32> {
        model.rights.clone().unwrap_or_default()
    }
}

/// 创建角色的输入参数（从请求体/表单反序列化）
#[derive(Debug, Deserialize)]
pub struct CreateRoleInput {
    /// 角色名，如「超级管理员」
    pub name: String,
    /// 勾选的权限 ID 列表
    pub rights: Vec<i32>,
    /// 角色默认配置（可空）
    pub default: Option<String>,
}

/// 更新角色的输入参数（字段与创建相同，单独定义便于将来独立演进）
#[derive(Debug, Deserialize)]
pub struct UpdateRoleInput {
    /// 角色名
    pub name: String,
    /// 勾选的权限 ID 列表
    pub rights: Vec<i32>,
    /// 角色默认配置（可空）
    pub default: Option<String>,
}

/// 角色的 JSON 输出结构（对外暴露的字段，权限统一为 `Vec<i32>`）
#[derive(Debug, Serialize)]
pub struct RoleResponse {
    /// 角色 ID
    pub id: i32,
    /// 角色名
    pub name: String,
    /// 权限 ID 列表（NULL 已归一为空数组）
    pub rights: Vec<i32>,
    /// 角色默认配置
    pub default: Option<String>,
}

impl From<RoleModel> for RoleResponse {
    /// 把数据库行转成对外结构：顺便把 `Option<Vec<i32>>` 摊平成 `Vec<i32>`
    fn from(model: RoleModel) -> Self {
        let rights = RoleService::parse_rights(&model);
        Self {
            id: model.id,
            name: model.name,
            rights,
            default: model.default,
        }
    }
}
