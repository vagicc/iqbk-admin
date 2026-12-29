//! 首页（后台框架页的空白内容区）
//!
//! 旧项目路径: GET / (warp `home_route::index`)
//! 新项目路径: GET /
//!
//! 这里用 `render_page` 渲染 `index.html`：
//! - `index.html` 只定义 `{{#*inline "child"}}` 的内容
//! - 再通过 `parent = frame_base.html` 套上顶部导航 + 左侧菜单
//!
//! # 本文件用到的 Rust 概念
//!
//! - **`Map::new()`**：`serde_json::Map` 是一张字符串键的 JSON 对象，
//!   作为 Handlebars 模板的数据源；首页没有动态数据，所以传空表。
//! - **`AppResult<Response>`**：返回值是「已经构造好的 HTTP 响应」，
//!   错误路径交给 `AppError` 统一转成页面/跳转。
//! - **`Html(html).into_response()`**：`Html` 是 axum 的响应构造器，
//!   `into_response` 把它变成统一的 `Response` 类型。
//! - **`require_session(...)?`**：未登录时通过 `?` 直接返回 302，不再往下渲染。
//! - **函数内 `use axum::routing::get;`**：只在 `routes()` 里用到 `get`，
//!   把导入写在函数体内可以避免污染模块顶部作用域。

use axum::extract::State;
use axum::response::{Html, IntoResponse, Response};
use axum::Router;
use serde_json::Map;
use std::sync::Arc;

use crate::error::AppResult;
use crate::middleware::session::OptionalSession;
use crate::pages::require_session;
use crate::template::render_page;
use crate::AppState;

/// 首页路由
pub fn routes() -> Router<Arc<AppState>> {
    use axum::routing::get;

    Router::new().route("/", get(index))
}

/// GET / - 后台首页
///
/// 需要登录：未登录会 302 到 `/login`；已登录则渲染框架页 `index.html`。
pub async fn index(
    State(state): State<Arc<AppState>>,
    session: OptionalSession,
) -> AppResult<Response> {
    // 未登录 → 302 跳转到 /login
    let session = require_session(session)?;

    // 渲染时会把左侧菜单、当前用户等信息一并注入模板
    let html = render_page(
        &state.db,
        "index.html",
        Map::new(),
        &session,
        &state.config.base_url,
    )
    .await?;

    Ok(Html(html).into_response())
}
