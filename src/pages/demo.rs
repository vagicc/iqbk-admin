//! HTTP 重定向与重复提交示例
//!
//! 这是一个教学用的「演示页」，没有业务含义：
//! 用几个不同状态码重定向到同一地址，展示 301/302/303/307/308 的区别，
//! 并演示「表单提交后重定向」如何避免刷新时重复提交（Post/Redirect/Get 模式）。
//!
//! # 本文件用到的 Rust 概念
//!
//! - **`const TARGET: &str`**：编译期常量，类型必须显式写出（这里是 `&'static str`）。
//! - **`Result<Response>` / 直接 `Response`**：不需要失败的 handler 就不写 `Result`，
//!   少一层包装，调用方也省一次匹配。
//! - **元组实现 `IntoResponse`**：`(StatusCode, [(LOCATION, TARGET)])` 直接变成
//!   「状态码 + Location 头」的响应，这是手动构造重定向的最短写法。
//! - **`Redirect::temporary` / `::permanent`**：axum 提供的便利构造函数（307/308）。
//! - **`impl IntoResponse` 的两种返回**：`"文本".into_response()` 与 `Html(...)`，
//!   都实现了该 trait，所以函数可以按需挑选。
//! - **`Err(AppError::Validation(...))` + `?`**：本函数返回 `AppResult<Response>`，
//!   于是校验失败可以像抛出异常一样提前结束。
//! - **全部 `async fn` 不写 `pub`**：这些 handler 只在本文件的路由里引用，模块私有即可。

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

/// 所有重定向示例最终都会跳到这个地址
const TARGET: &str = "/demo/redirect/v";

/// 演示路由集合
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

/// 演示入口页
async fn index() -> Response {
    Html("重定向示例").into_response()
}

/// 重定向目标页（所有示例最终落到这里）
async fn v() -> Response {
    "这里是V".into_response()
}

/// 301：永久重定向（浏览器会缓存，慎用）
async fn moved_permanently() -> Response {
    (StatusCode::MOVED_PERMANENTLY, [(LOCATION, TARGET)]).into_response()
}

/// 302：临时重定向（历史遗留，语义不严谨）
async fn found() -> Response {
    (StatusCode::FOUND, [(LOCATION, TARGET)]).into_response()
}

/// 303：临时重定向，且强制把后续请求改成 GET（Post/Redirect/Get 的标准做法）
async fn see_other() -> Response {
    (StatusCode::SEE_OTHER, [(LOCATION, TARGET)]).into_response()
}

/// 307：临时重定向，保持原请求方法与 body
async fn temporary() -> Response {
    Redirect::temporary(TARGET).into_response()
}

/// 308：永久重定向，保持原请求方法与 body
async fn permanent() -> Response {
    Redirect::permanent(TARGET).into_response()
}

/// 显示「重复提交」演示表单
async fn show_repeat(State(state): State<Arc<AppState>>) -> AppResult<Response> {
    let html = render_single("demo_repeat.html", Map::new(), &state.config.base_url)?;
    Ok(Html(html).into_response())
}

/// 「重复提交」表单的请求体
#[derive(Debug, Deserialize)]
pub struct RepeatForm {
    /// 演示用用户名，为空则拒绝提交
    pub username: String,
}

/// 处理表单提交：校验后 303 跳转，刷新页面不会重复提交
async fn repeat_post(Form(form): Form<RepeatForm>) -> AppResult<Response> {
    if form.username.trim().is_empty() {
        return Err(AppError::Validation("用户名不能为空".into()));
    }
    // 303 让浏览器改用 GET 访问目标页，这样刷新只会重新 GET 结果页
    Ok((StatusCode::SEE_OTHER, [(LOCATION, TARGET)]).into_response())
}
