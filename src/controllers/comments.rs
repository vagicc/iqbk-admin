//! 评论控制器（JSON API）
//!
//! `/api/comments` 下的评论管理接口。评论表用「目标类型 + 目标 ID」的多态
//! 设计（`target_type` 区分是文章还是书籍的评论），所以路径里要带两段：
//! `/api/comments/{target_type}/{id}`。
//!
//! # 本文件用到的 Rust 概念
//!
//! - **`Path<(i16, i64)>`**：元组形式的路径提取器，按位置依次对应路由里的
//!   `{target_type}` 与 `{id}`；元组第 1 个必须能解析成 `i16`，第 2 个解析成 `i64`。
//! - **`#[derive(Debug, Deserialize)]`**：请求体结构体，`Deserialize` 让 axum 的
//!   `Json` 能直接反序列化，`Debug` 便于日志/测试打印。
//! - **`Router` 链式调用**：同一路径可以叠加多个 `post(...)` 子路径（`/status`、`/top`）。
//! - **`impl IntoResponse`**：handler 返回 `Json<ApiResponse<T>>`，但对外只暴露 trait。
//! - **`?` 传播 service 错误**：评论可能不存在，service 会返回 `AppError::NotFound`，
//!   控制器无需额外判断。
//!
//! 注意：`target_type` 用 `i16` 而不是字符串，是为了与数据库列类型保持一致。

use axum::extract::{Path, Query, State};
use axum::response::IntoResponse;
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::Deserialize;
use std::sync::Arc;

use crate::common::pager::PageParams;
use crate::common::response::success;
use crate::services::comments::{CommentListFilter, CommentService};
use crate::AppState;

/// 注册评论相关路由
pub fn routes() -> Router<Arc<AppState>> {
    Router::new()
        .route("/comments", get(list))
        .route("/comments/{target_type}/{id}", post(update).delete(remove))
        .route("/comments/{target_type}/{id}/status", post(set_status))
        .route("/comments/{target_type}/{id}/top", post(set_top))
}

/// 分页查询评论列表（可按目标类型、审核状态等筛选）
pub async fn list(
    State(state): State<Arc<AppState>>,
    Query(params): Query<PageParams>,
    Query(filter): Query<CommentListFilter>,
) -> Result<impl IntoResponse, crate::error::AppError> {
    let paged = CommentService::list(&state.db, &params, Some(filter)).await?;
    Ok(Json(success(paged)))
}

/// 「修改评论内容」的请求体
#[derive(Debug, Deserialize)]
pub struct UpdateCommentInput {
    /// 新的评论正文
    pub content: String,
}

/// 修改评论内容
pub async fn update(
    State(state): State<Arc<AppState>>,
    Path((target_type, id)): Path<(i16, i64)>,
    Json(input): Json<UpdateCommentInput>,
) -> Result<impl IntoResponse, crate::error::AppError> {
    let comment =
        CommentService::update_content(&state.db, target_type, id, &input.content).await?;
    Ok(Json(success(comment)))
}

/// 「设置审核状态」的请求体
#[derive(Debug, Deserialize)]
pub struct StatusInput {
    /// 审核状态：0=待审, 1=通过, 2=拒绝（具体取值见实体注释）
    pub status: i16,
}

/// 设置评论审核状态
pub async fn set_status(
    State(state): State<Arc<AppState>>,
    Path((target_type, id)): Path<(i16, i64)>,
    Json(input): Json<StatusInput>,
) -> Result<impl IntoResponse, crate::error::AppError> {
    let comment = CommentService::set_status(&state.db, target_type, id, input.status).await?;
    Ok(Json(success(comment)))
}

/// 「设置置顶」的请求体
#[derive(Debug, Deserialize)]
pub struct TopInput {
    /// 是否置顶
    pub is_top: bool,
}

/// 设置评论是否置顶
pub async fn set_top(
    State(state): State<Arc<AppState>>,
    Path((target_type, id)): Path<(i16, i64)>,
    Json(input): Json<TopInput>,
) -> Result<impl IntoResponse, crate::error::AppError> {
    let comment = CommentService::set_top(&state.db, target_type, id, input.is_top).await?;
    Ok(Json(success(comment)))
}

/// 删除评论，`data` 是被删除的评论数据
pub async fn remove(
    State(state): State<Arc<AppState>>,
    Path((target_type, id)): Path<(i16, i64)>,
) -> Result<impl IntoResponse, crate::error::AppError> {
    let comment = CommentService::delete(&state.db, target_type, id).await?;
    Ok(Json(success(comment)))
}
