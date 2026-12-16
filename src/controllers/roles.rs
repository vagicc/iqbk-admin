//! 角色控制器

use crate::common::pager::PageParams;
use crate::common::response::success;
use crate::services::roles::{CreateRoleInput, RoleService, UpdateRoleInput};
use crate::AppState;

use axum::extract::{Path, Query, State};
use axum::response::IntoResponse;
use axum::routing::get;
use axum::{Json, Router};

use std::sync::Arc;

pub fn routes() -> Router<Arc<AppState>> {
    Router::new()
        .route("/roles", get(list).post(create))
        // 注意: /roles/all 必须与 /roles/{id} 并存时放在前面声明,
        // 否则 "all" 会被当作 id 参数匹配 (axum 静态段优先, 实际不会冲突)
        .route("/roles/all", get(all))
        .route("/roles/{id}", get(get_one).put(update).delete(remove))
}

/// 分页列表
pub async fn list(
    State(state): State<Arc<AppState>>,
    Query(params): Query<PageParams>,
) -> Result<impl IntoResponse, crate::error::AppError> {
    let paged = RoleService::list(&state.db, &params).await?;
    Ok(Json(success(paged)))
}

/// 获取全部 (下拉选择用)
pub async fn all(
    State(state): State<Arc<AppState>>,
) -> Result<impl IntoResponse, crate::error::AppError> {
    let list = RoleService::all(&state.db).await?;
    Ok(Json(success(list)))
}

pub async fn get_one(
    State(state): State<Arc<AppState>>,
    Path(id): Path<i32>,
) -> Result<impl IntoResponse, crate::error::AppError> {
    let role =
        RoleService::find_by_id(&state.db, id)
            .await?
            .ok_or(crate::error::AppError::NotFound(format!(
                "角色 ID={} 不存在",
                id
            )))?;
    Ok(Json(success(role)))
}

pub async fn create(
    State(state): State<Arc<AppState>>,
    Json(input): Json<CreateRoleInput>,
) -> Result<impl IntoResponse, crate::error::AppError> {
    let role = RoleService::create(&state.db, input).await?;
    Ok(Json(crate::common::response::ApiResponse::success_msg(
        role,
        "创建成功",
    )))
}

pub async fn update(
    State(state): State<Arc<AppState>>,
    Path(id): Path<i32>,
    Json(input): Json<UpdateRoleInput>,
) -> Result<impl IntoResponse, crate::error::AppError> {
    let role = RoleService::update(&state.db, id, input).await?;
    Ok(Json(crate::common::response::ApiResponse::success_msg(
        role,
        "更新成功",
    )))
}

pub async fn remove(
    State(state): State<Arc<AppState>>,
    Path(id): Path<i32>,
) -> Result<impl IntoResponse, crate::error::AppError> {
    let affected = RoleService::delete(&state.db, id).await?;
    Ok(Json(crate::common::response::ApiResponse::success_msg(
        affected,
        "删除成功",
    )))
}
