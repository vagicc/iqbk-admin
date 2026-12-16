//! 角色服务

use crate::common::pager::PageParams;
use crate::common::response::PagedData;
use crate::entities::roles::{Column, Entity as RoleEntity, Model as RoleModel};
use crate::error::{AppError, AppResult};

use sea_orm::{
    ActiveModelTrait, ColumnTrait, EntityTrait, IntoActiveModel, ModelTrait, PaginatorTrait,
    QueryOrder, QuerySelect, Set,
};
use serde::{Deserialize, Serialize};

pub struct RoleService;

impl RoleService {
    /// 分页列表
    pub async fn list(
        db: &sea_orm::DatabaseConnection,
        params: &PageParams,
    ) -> AppResult<PagedData<RoleModel>> {
        let total = RoleEntity::find().count(db).await? as i64;
        let items = RoleEntity::find()
            .order_by_desc(Column::Id)
            .limit(params.limit())
            .offset(params.offset())
            .all(db)
            .await?;

        Ok(PagedData::new(items, total, params.page, params.per_page))
    }

    /// 根据 ID 查找
    pub async fn find_by_id(
        db: &sea_orm::DatabaseConnection,
        id: i32,
    ) -> AppResult<Option<RoleModel>> {
        Ok(RoleEntity::find_by_id(id).one(db).await?)
    }

    /// 获取所有角色 (用于下拉选择)
    pub async fn all(db: &sea_orm::DatabaseConnection) -> AppResult<Vec<RoleModel>> {
        Ok(RoleEntity::find().order_by_desc(Column::Id).all(db).await?)
    }

    /// 创建
    pub async fn create(
        db: &sea_orm::DatabaseConnection,
        input: CreateRoleInput,
    ) -> AppResult<RoleModel> {
        let model = RoleModel {
            id: 0,
            name: input.name,
            rights: Some(input.rights),
            default: input.default,
        };

        // 主键必须为 NotSet，否则会显式插入 id=0
        let mut active = model.into_active_model();
        active.id = sea_orm::ActiveValue::NotSet;

        Ok(RoleEntity::insert(active).exec_with_returning(db).await?)
    }

    /// 更新
    pub async fn update(
        db: &sea_orm::DatabaseConnection,
        id: i32,
        input: UpdateRoleInput,
    ) -> AppResult<RoleModel> {
        let role = RoleEntity::find_by_id(id)
            .one(db)
            .await?
            .ok_or_else(|| AppError::NotFound(format!("角色 ID={} 不存在", id)))?;

        let mut active = role.into_active_model();
        active.name = Set(input.name);
        active.rights = Set(Some(input.rights));
        active.default = Set(input.default);

        Ok(active.update(db).await?)
    }

    /// 删除
    pub async fn delete(db: &sea_orm::DatabaseConnection, id: i32) -> AppResult<u64> {
        let role = RoleEntity::find_by_id(id)
            .one(db)
            .await?
            .ok_or_else(|| AppError::NotFound(format!("角色 ID={} 不存在", id)))?;

        let result = role.delete(db).await?;
        Ok(result.rows_affected)
    }

    /// 从角色模型解析出 rights ID 列表
    pub fn parse_rights(model: &RoleModel) -> Vec<i32> {
        model.rights.clone().unwrap_or_default()
    }
}

#[derive(Debug, Deserialize)]
pub struct CreateRoleInput {
    pub name: String,
    pub rights: Vec<i32>,
    pub default: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct UpdateRoleInput {
    pub name: String,
    pub rights: Vec<i32>,
    pub default: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct RoleResponse {
    pub id: i32,
    pub name: String,
    pub rights: Vec<i32>,
    pub default: Option<String>,
}

impl From<RoleModel> for RoleResponse {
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
