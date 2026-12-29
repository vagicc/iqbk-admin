//! 书籍控制器（JSON API）
//!
//! `/api/books` 的列表、详情、新建、删除。书籍与爬虫表是两套结构：
//! 本文件操作的是**正式表** `books`，爬虫中间表见 `services::reptile_zhdc`。
//!
//! # 本文件用到的 Rust 概念
//!
//! - **两个 `Query<T>` 提取器**：分页参数与业务筛选条件分别反序列化，
//!   axum 会在调用 handler 前依次执行它们。
//! - **`Option<ListFilter>`**：service 的列表方法接收可选筛选条件，
//!   控制器统一包成 `Some(...)` 传下去。
//! - **`Path<i32>`**：`/books/{id}` 中的 `{id}` 必须能解析成 `i32`，否则 400。
//! - **`ok_or(...)?` 链**：`find_by_id` 的 `Option` 直接转成 404 错误。
//! - **`ApiResponse::success_msg(...)`**：统一响应包装，`message` 字段固定为
//!   中文提示，前端只需判断 `status`。

use crate::common::pager::PageParams;
use crate::common::response::success;
use crate::services::books::{BookService, CreateBookInput, ListFilter};
use crate::AppState;

use axum::extract::{Path, Query, State};
use axum::response::IntoResponse;
use axum::routing::get;
use axum::{Json, Router};

use std::sync::Arc;

/// 注册书籍相关路由
pub fn routes() -> Router<Arc<AppState>> {
    Router::new()
        .route("/books", get(list).post(create))
        .route("/books/{id}", get(get_one).delete(remove))
}

/// 分页查询书籍列表（支持分类、关键字等筛选）
pub async fn list(
    State(state): State<Arc<AppState>>,
    Query(params): Query<PageParams>,
    Query(filter): Query<ListFilter>,
) -> Result<impl IntoResponse, crate::error::AppError> {
    let paged = BookService::list(&state.db, &params, Some(filter)).await?;
    Ok(Json(success(paged)))
}

/// 按 ID 查询单本书
pub async fn get_one(
    State(state): State<Arc<AppState>>,
    Path(id): Path<i32>,
) -> Result<impl IntoResponse, crate::error::AppError> {
    let book =
        BookService::find_by_id(&state.db, id)
            .await?
            .ok_or(crate::error::AppError::NotFound(format!(
                "书籍 ID={} 不存在",
                id
            )))?;
    Ok(Json(success(book)))
}

/// 新建书籍
pub async fn create(
    State(state): State<Arc<AppState>>,
    Json(input): Json<CreateBookInput>,
) -> Result<impl IntoResponse, crate::error::AppError> {
    let book = BookService::create(&state.db, input).await?;
    Ok(Json(crate::common::response::ApiResponse::success_msg(
        book,
        "创建成功",
    )))
}

/// 删除书籍（章节等关联数据的处理由 service 层负责）
pub async fn remove(
    State(state): State<Arc<AppState>>,
    Path(id): Path<i32>,
) -> Result<impl IntoResponse, crate::error::AppError> {
    let affected = BookService::delete(&state.db, id).await?;
    Ok(Json(crate::common::response::ApiResponse::success_msg(
        affected,
        "删除成功",
    )))
}
