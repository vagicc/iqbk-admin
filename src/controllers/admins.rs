//! 管理员控制器
//!
//! # 路由清单
//!
//! | 方法   | 路径                     | 说明              |
//! |--------|-------------------------|-------------------|
//! | GET    | /api/admins             | 列表 (分页)       |
//! | GET    | /api/admins/{id}        | 详情              |
//! | POST   | /api/admins             | 新建              |
//! | PUT    | /api/admins/{id}        | 更新              |
//! | DELETE | /api/admins/{id}        | 删除              |
//!
//! # 统一返回格式
//!
//! ```json
//! {
//!   "status": 200,
//!   "message": "成功",
//!   "data": { ... }
//! }
//! ```

use crate::common::pager::PageParams;
use crate::common::response::{success, ApiResponse, PagedData};
use crate::services::admins::{AdminResponse, AdminService, CreateAdminInput, UpdateAdminInput};
use crate::AppState;

use axum::extract::{Path, Query, State};
use axum::response::IntoResponse;
use axum::routing::get;
use axum::{Json, Router};

use std::sync::Arc;

// =============================================================================
// 路由注册
// =============================================================================

pub fn routes() -> Router<Arc<AppState>> {
    Router::new()
        .route("/admins", get(list).post(create))
        .route("/admins/{id}", get(get_one).put(update).delete(remove))
}

// =============================================================================
// GET /api/admins - 列表
// =============================================================================

/// 分页获取管理员列表
pub async fn list(
    State(state): State<Arc<AppState>>,
    Query(params): Query<PageParams>,
    // 注释掉这行来允许未登录访问 API
    // session: Session,
) -> Result<impl IntoResponse, crate::error::AppError> {
    let paged = AdminService::list(&state.db, &params).await?;

    // 把 Model 转成 Response (脱敏)
    let items: Vec<AdminResponse> = paged.items.into_iter().map(AdminResponse::from).collect();

    let paged_data = PagedData::new(items, paged.total, paged.page, paged.per_page);
    Ok(Json(success(paged_data)))
}

// =============================================================================
// GET /api/admins/{id} - 详情
// =============================================================================

pub async fn get_one(
    State(state): State<Arc<AppState>>,
    Path(id): Path<i32>,
) -> Result<impl IntoResponse, crate::error::AppError> {
    let admin =
        AdminService::find_by_id(&state.db, id)
            .await?
            .ok_or(crate::error::AppError::NotFound(format!(
                "管理员 ID={} 不存在",
                id
            )))?;

    Ok(Json(success(AdminResponse::from(admin))))
}

// =============================================================================
// POST /api/admins - 新建
// =============================================================================

pub async fn create(
    State(state): State<Arc<AppState>>,
    Json(input): Json<CreateAdminInput>,
) -> Result<impl IntoResponse, crate::error::AppError> {
    input.validate()?;

    let admin = AdminService::create(&state.db, input).await?;
    Ok(Json(ApiResponse::<AdminResponse>::success_msg(
        AdminResponse::from(admin),
        "创建成功",
    )))
}

// =============================================================================
// PUT /api/admins/{id} - 更新
// =============================================================================

pub async fn update(
    State(state): State<Arc<AppState>>,
    Path(id): Path<i32>,
    Json(input): Json<UpdateAdminInput>,
) -> Result<impl IntoResponse, crate::error::AppError> {
    input.validate()?;

    let admin = AdminService::update(&state.db, id, input).await?;
    Ok(Json(ApiResponse::<AdminResponse>::success_msg(
        AdminResponse::from(admin),
        "更新成功",
    )))
}

// =============================================================================
// DELETE /api/admins/{id} - 删除
// =============================================================================

pub async fn remove(
    State(state): State<Arc<AppState>>,
    Path(id): Path<i32>,
) -> Result<impl IntoResponse, crate::error::AppError> {
    let affected = AdminService::delete(&state.db, id).await?;
    Ok(Json(ApiResponse::<u64>::success_msg(affected, "删除成功")))
}
