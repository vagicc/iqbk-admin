//! 首页 (后台框架页的空白内容区)
//!
//! 旧项目路径: GET / (warp `home_route::index`)
//! 新项目路径: GET /
//!
//! 这里用 `render_page` 渲染 `index.html`：
//! - `index.html` 只定义 `{{#*inline "child"}}` 的内容
//! - 再通过 `parent = frame_base.html` 套上顶部导航 + 左侧菜单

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
pub async fn index(
    State(state): State<Arc<AppState>>,
    session: OptionalSession,
) -> AppResult<Response> {
    // 未登录 → 302 跳转到 /login
    let session = require_session(session)?;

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
