//! 书籍控制器

use crate::common::pager::PageParams;
use crate::common::response::success;
use crate::services::books::{BookService, CreateBookInput, ListFilter};
use crate::AppState;

use axum::extract::{Path, Query, State};
use axum::response::IntoResponse;
use axum::routing::get;
use axum::{Json, Router};

use std::sync::Arc;

pub fn routes() -> Router<Arc<AppState>> {
    Router::new()
        .route("/books", get(list).post(create))
        .route("/books/{id}", get(get_one).delete(remove))
}

pub async fn list(
    State(state): State<Arc<AppState>>,
    Query(params): Query<PageParams>,
    Query(filter): Query<ListFilter>,
) -> Result<impl IntoResponse, crate::error::AppError> {
    let paged = BookService::list(&state.db, &params, Some(filter)).await?;
    Ok(Json(success(paged)))
}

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
