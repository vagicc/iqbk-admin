//! 管理员控制器（JSON API）
//!
//! 提供 `/api/admins` 下的标准 CRUD 接口。业务逻辑全部委托给
//! `services::admins::AdminService`，本文件只做三件事：
//! 「取参数 → 调服务 → 用 `ApiResponse` 包装成统一 JSON」。
//!
//! 注意：返回给前端的是 [`AdminResponse`] 而不是数据库 `Model`，
//! 因为 `Model` 里含有密码哈希与盐，绝不能直接序列化出去。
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
//!
//! # 本文件用到的 Rust 概念
//!
//! - **`Query<PageParams>`**：把 `?page=1&per_page=20` 反序列化成结构体。
//! - **`Path<i32>`**：把路径里的 `{id}` 解析成整数，解析失败即 400。
//! - **`Json<CreateAdminInput>`**：请求体必须是 JSON，反序列化失败即 400。
//! - **`Router::new().route(...).route(...)`**：链式调用，每个 `route` 返回 `Self`。
//! - **`.post(create)` 与 `.get(list)` 组合**：同一个路径可以挂多个方法。
//! - **`into_iter().map(...).collect()`**：把 `Vec<Model>` 逐项转成
//!   `Vec<AdminResponse>`，`collect` 依靠返回类型的标注决定目标集合类型。
//! - **`AppError::NotFound(...)` + `ok_or`**：数据库查不到时转成 404。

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

/// 注册管理员相关路由
pub fn routes() -> Router<Arc<AppState>> {
    Router::new()
        // 集合路径：GET 列表 / POST 新建
        .route("/admins", get(list).post(create))
        // 单条路径：GET 详情 / PUT 更新 / DELETE 删除
        .route("/admins/{id}", get(get_one).put(update).delete(remove))
}

// =============================================================================
// GET /api/admins - 列表
// =============================================================================

/// 分页获取管理员列表
///
/// 返回的每一项都已脱敏（不含 `password` / `salt` 字段）。
pub async fn list(
    State(state): State<Arc<AppState>>,
    Query(params): Query<PageParams>,
    // 注释掉这行来允许未登录访问 API
    // session: Session,
) -> Result<impl IntoResponse, crate::error::AppError> {
    let paged = AdminService::list(&state.db, &params).await?;

    // 把 Model 转成 Response (脱敏)
    let items: Vec<AdminResponse> = paged.items.into_iter().map(AdminResponse::from).collect();

    // 重新组装分页结果：数据换了类型，但总数/页码保持不变
    let paged_data = PagedData::new(items, paged.total, paged.page, paged.per_page);
    Ok(Json(success(paged_data)))
}

// =============================================================================
// GET /api/admins/{id} - 详情
// =============================================================================

/// 按 ID 查询单个管理员
pub async fn get_one(
    State(state): State<Arc<AppState>>,
    Path(id): Path<i32>,
) -> Result<impl IntoResponse, crate::error::AppError> {
    // `find_by_id` 返回 Option，这里把 None 视作 404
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

/// 新建管理员
///
/// `validate()?` 先做字段校验（非空、长度等），失败直接返回 422 之类的错误，
/// 不会进入 service 层。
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

/// 更新管理员资料（密码留空表示不修改）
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

/// 删除管理员，`data` 是受影响的行数
pub async fn remove(
    State(state): State<Arc<AppState>>,
    Path(id): Path<i32>,
) -> Result<impl IntoResponse, crate::error::AppError> {
    let affected = AdminService::delete(&state.db, id).await?;
    Ok(Json(ApiResponse::<u64>::success_msg(affected, "删除成功")))
}
