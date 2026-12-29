//! 文章控制器（JSON API）
//!
//! 提供 `/api/articles` 的列表、详情、新建、删除。文章的正文单独存在
//! `article_content` 表，因此详情接口返回的是「文章 + 正文」的组合。
//!
//! # 本文件用到的 Rust 概念
//!
//! - **同一个 handler 里两个 `Query<T>`**：axum 允许同一请求被多个提取器解析，
//!   这里一个取分页参数、一个取业务筛选条件，互不干扰。
//! - **`Option<ListFilter>`**：service 层把筛选条件设计成可选，方便页面侧复用；
//!   控制器侧统一传 `Some(filter)`。
//! - **`Path<i32>` + `Query<PageParams>` 混用**：axum 会自动区分参数来源
//!   （路径段 vs 查询串），只要类型实现了对应的 trait 即可。
//! - **`?` 传播错误**：`ArticleService::*` 都返回 `AppResult`，
//!   handler 里只需 `?`，错误会沿调用链自动冒泡成 HTTP 响应。
//! - **`impl IntoResponse`**：返回类型由函数体决定，这里的实际类型是 `Json<...>`。

use crate::common::pager::PageParams;
use crate::common::response::success;
use crate::services::articles::{ArticleService, CreateArticleInput, ListFilter};
use crate::AppState;

use axum::extract::{Path, Query, State};
use axum::response::IntoResponse;
use axum::routing::get;
use axum::{Json, Router};

use std::sync::Arc;

/// 注册文章相关路由
pub fn routes() -> Router<Arc<AppState>> {
    Router::new()
        .route("/articles", get(list).post(create))
        .route("/articles/{id}", get(get_one).delete(remove))
}

/// 分页查询文章列表（支持按分类、关键字等筛选）
pub async fn list(
    State(state): State<Arc<AppState>>,
    Query(params): Query<PageParams>,
    Query(filter): Query<ListFilter>,
) -> Result<impl IntoResponse, crate::error::AppError> {
    let paged = ArticleService::list(&state.db, &params, Some(filter)).await?;
    Ok(Json(success(paged)))
}

/// 按 ID 查询文章及其正文（返回 `(文章, 正文)` 组合）
pub async fn get_one(
    State(state): State<Arc<AppState>>,
    Path(id): Path<i32>,
) -> Result<impl IntoResponse, crate::error::AppError> {
    let pair = ArticleService::find_with_content(&state.db, id)
        .await?
        .ok_or(crate::error::AppError::NotFound(format!(
            "文章 ID={} 不存在",
            id
        )))?;
    Ok(Json(success(pair)))
}

/// 新建文章（正文一并写入）
pub async fn create(
    State(state): State<Arc<AppState>>,
    Json(input): Json<CreateArticleInput>,
) -> Result<impl IntoResponse, crate::error::AppError> {
    let article = ArticleService::create(&state.db, input).await?;
    Ok(Json(crate::common::response::ApiResponse::success_msg(
        article,
        "创建成功",
    )))
}

/// 删除文章（正文由 service 层一并清理），`data` 是受影响的行数
pub async fn remove(
    State(state): State<Arc<AppState>>,
    Path(id): Path<i32>,
) -> Result<impl IntoResponse, crate::error::AppError> {
    let affected = ArticleService::delete(&state.db, id).await?;
    Ok(Json(crate::common::response::ApiResponse::success_msg(
        affected,
        "删除成功",
    )))
}
