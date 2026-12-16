//! 权限服务

use crate::common::pager::PageParams;
use crate::common::response::PagedData;
use crate::entities::rights::{Column, Entity as RightsEntity, Model as RightsModel};
use crate::error::{AppError, AppResult};

use sea_orm::{
    ActiveModelTrait, ColumnTrait, EntityTrait, IntoActiveModel, ModelTrait, PaginatorTrait,
    QueryFilter, QueryOrder, QuerySelect, Set,
};
use serde::Deserialize;

pub struct RightsService;

impl RightsService {
    pub async fn list(
        db: &sea_orm::DatabaseConnection,
        params: &PageParams,
    ) -> AppResult<PagedData<RightsModel>> {
        let total = RightsEntity::find().count(db).await? as i64;
        let items = RightsEntity::find()
            .order_by_desc(Column::RightId)
            .limit(params.limit())
            .offset(params.offset())
            .all(db)
            .await?;

        Ok(PagedData::new(items, total, params.page, params.per_page))
    }

    /// 根据 path_full 查找权限 ID
    /// 旧项目会自动为新访问路径创建权限记录，这里也保留这个逻辑
    pub async fn find_or_create(
        db: &sea_orm::DatabaseConnection,
        path_full: &str,
    ) -> AppResult<RightsModel> {
        // 先查是否存在
        if let Some(r) = RightsEntity::find()
            .filter(Column::PathFull.eq(path_full))
            .one(db)
            .await?
        {
            return Ok(r);
        }

        // 不存在则创建
        let model = RightsModel {
            right_id: 0,
            right_name: None,
            path_full: path_full.to_string(),
            right_detail: None,
        };

        // 主键必须为 NotSet，否则会显式插入 right_id=0
        let mut active = model.into_active_model();
        active.right_id = sea_orm::ActiveValue::NotSet;

        Ok(RightsEntity::insert(active).exec_with_returning(db).await?)
    }

    pub async fn find_by_id(
        db: &sea_orm::DatabaseConnection,
        id: i32,
    ) -> AppResult<Option<RightsModel>> {
        Ok(RightsEntity::find_by_id(id).one(db).await?)
    }

    /// 判断角色是否有权访问某个规范化路径 (与旧项目 rights_model::permit 逻辑一致)
    ///
    /// - 超级管理组 (role_id = 1) 拥有全部权限
    /// - 其他角色必须在其 rights 列表中包含该路径对应的权限 ID
    /// - 权限表中不存在的路径会被自动登记，且仅超级管理组可访问
    pub async fn permit(
        db: &sea_orm::DatabaseConnection,
        path_full: &str,
        role_id: i32,
    ) -> AppResult<bool> {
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

        if role_id == 1 {
            return Ok(true);
        }

        use crate::entities::roles;
        let role = roles::Entity::find_by_id(role_id).one(db).await?;
        Ok(role
            .and_then(|role| role.rights)
            .map(|ids| ids.contains(&right.right_id))
            .unwrap_or(false))
    }

    /// 获取所有权限 (用于角色编辑页的复选框列表)
    pub async fn all(db: &sea_orm::DatabaseConnection) -> AppResult<Vec<RightsModel>> {
        Ok(RightsEntity::find()
            .order_by_asc(Column::RightId)
            .all(db)
            .await?)
    }

    /// 创建权限
    pub async fn create(
        db: &sea_orm::DatabaseConnection,
        input: CreateRightsInput,
    ) -> AppResult<RightsModel> {
        let model = RightsModel {
            right_id: 0,
            right_name: input.right_name,
            path_full: input.path_full,
            right_detail: input.right_detail,
        };

        let mut active = model.into_active_model();
        active.right_id = sea_orm::ActiveValue::NotSet;

        Ok(RightsEntity::insert(active).exec_with_returning(db).await?)
    }

    /// 更新权限
    pub async fn update(
        db: &sea_orm::DatabaseConnection,
        id: i32,
        input: CreateRightsInput,
    ) -> AppResult<RightsModel> {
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

    pub async fn delete(db: &sea_orm::DatabaseConnection, id: i32) -> AppResult<u64> {
        let rights = RightsEntity::find_by_id(id)
            .one(db)
            .await?
            .ok_or_else(|| AppError::NotFound(format!("权限 ID={} 不存在", id)))?;

        let result = rights.delete(db).await?;
        Ok(result.rows_affected)
    }
}

#[derive(Debug, Deserialize)]
pub struct CreateRightsInput {
    pub right_name: Option<String>,
    pub path_full: String,
    pub right_detail: Option<String>,
}
