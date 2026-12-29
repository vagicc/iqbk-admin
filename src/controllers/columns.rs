//! 专栏控制器（JSON API）
//!
//! `/api/columns` 的列表、详情、新建、删除。「专栏」是公众号式的分类容器，
//! 表结构单独一份（`column`），与文章分类不同。
//!
//! # 本文件用到的 Rust 概念
//!
//! - **`Query<T>` 出现两次**：一次取分页、一次取筛选，axum 分别反序列化。
//! - **`State<Arc<AppState>>`**：从共享状态里取 `db` 与 `config`。
//! - **`Path<i32>`**：路径参数，解析失败会由 axum 直接返回 400。
//! - **`ok_or` + `?`**：`Option` 转 404 的固定套路。
//! - **`Result<impl IntoResponse, AppError>`**：`AppError` 实现了 `IntoResponse`，
//!   所以错误分支不需要手写状态码与 JSON。

use crate::common::pager::PageParams;
use crate::common::response::success;
use crate::services::columns::{ColumnService, CreateColumnInput, ListFilter};
use crate::AppState;

use axum::extract::{Path, Query, State};
use axum::response::IntoResponse;
use axum::routing::get;
use axum::{Json, Router};

use std::sync::Arc;

/// 注册专栏相关路由
pub fn routes() -> Router<Arc<AppState>> {
    Router::new()
        .route("/columns", get(list).post(create))
        .route("/columns/{id}", get(get_one).delete(remove))
}

/// 分页查询专栏列表（支持名称/状态筛选）
pub async fn list(
    State(state): State<Arc<AppState>>,
    Query(params): Query<PageParams>,
    Query(filter): Query<ListFilter>,
) -> Result<impl IntoResponse, crate::error::AppError> {
    let paged = ColumnService::list(&state.db, &params, Some(filter)).await?;
    Ok(Json(success(paged)))
}

/// 按 ID 查询单个专栏
pub async fn get_one(
    State(state): State<Arc<AppState>>,
    Path(id): Path<i32>,
) -> Result<impl IntoResponse, crate::error::AppError> {
    let col =
        ColumnService::find_by_id(&state.db, id)
            .await?
            .ok_or(crate::error::AppError::NotFound(format!(
                "专栏 ID={} 不存在",
                id
            )))?;
    Ok(Json(success(col)))
}

/// 新建专栏
pub async fn create(
    State(state): State<Arc<AppState>>,
    Json(input): Json<CreateColumnInput>,
) -> Result<impl IntoResponse, crate::error::AppError> {
    let col = ColumnService::create(&state.db, input).await?;
    Ok(Json(crate::common::response::ApiResponse::success_msg(
        col,
        "创建成功",
    )))
}

/// 删除专栏，`data` 是受影响的行数
pub async fn remove(
    State(state): State<Arc<AppState>>,
    Path(id): Path<i32>,
) -> Result<impl IntoResponse, crate::error::AppError> {
    let affected = ColumnService::delete(&state.db, id).await?;
    Ok(Json(crate::common::response::ApiResponse::success_msg(
        affected,
        "删除成功",
    )))
}
