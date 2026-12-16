//! HTTP 重定向与重复提交示例

use axum::extract::State;
use axum::http::{header::LOCATION, StatusCode};
use axum::response::{Html, IntoResponse, Redirect, Response};
use axum::{Form, Router};
use serde::Deserialize;
use serde_json::Map;
use std::sync::Arc;

use crate::error::{AppError, AppResult};
use crate::template::render_single;
use crate::AppState;

const TARGET: &str = "/demo/redirect/v";

pub fn routes() -> Router<Arc<AppState>> {
    use axum::routing::get;
    Router::new()
        .route("/demo/redirect", get(index))
        .route("/demo/redirect/v", get(v))
        .route("/demo/redirect/v1", get(moved_permanently))
        .route("/demo/redirect/v2", get(found))
        .route("/demo/redirect/v3", get(see_other))
        .route("/demo/redirect/v7", get(temporary))
        .route("/demo/redirect/v8", get(permanent))
        .route(
            "/demo/redirect/post_repeat",
            get(show_repeat).post(repeat_post),
        )
}

async fn index() -> Response {
    Html("重定向示例").into_response()
}

async fn v() -> Response {
    "这里是V".into_response()
}

async fn moved_permanently() -> Response {
    (StatusCode::MOVED_PERMANENTLY, [(LOCATION, TARGET)]).into_response()
}

async fn found() -> Response {
    (StatusCode::FOUND, [(LOCATION, TARGET)]).into_response()
}

async fn see_other() -> Response {
    (StatusCode::SEE_OTHER, [(LOCATION, TARGET)]).into_response()
}

async fn temporary() -> Response {
    Redirect::temporary(TARGET).into_response()
}

async fn permanent() -> Response {
    Redirect::permanent(TARGET).into_response()
}

async fn show_repeat(State(state): State<Arc<AppState>>) -> AppResult<Response> {
    let html = render_single("demo_repeat.html", Map::new(), &state.config.base_url)?;
    Ok(Html(html).into_response())
}

#[derive(Debug, Deserialize)]
pub struct RepeatForm {
    pub username: String,
}

async fn repeat_post(Form(form): Form<RepeatForm>) -> AppResult<Response> {
    if form.username.trim().is_empty() {
        return Err(AppError::Validation("用户名不能为空".into()));
    }
    Ok((StatusCode::SEE_OTHER, [(LOCATION, TARGET)]).into_response())
}
