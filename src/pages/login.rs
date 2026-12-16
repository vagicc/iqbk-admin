//! 登录 / 退出登录页面
//!
//! # 旧项目 vs 新项目的路径对照
//!
//! | 功能     | 旧项目 (warp)         | 新项目 (axum)        |
//! |----------|-----------------------|----------------------|
//! | 登录页   | GET  /login           | GET  /login          |
//! | 提交登录 | POST /login/check     | POST /login/check    |
//! | 退出登录 | GET  /logout          | GET  /logout         |
//!
//! # 表单字段
//!
//! 登录页模板 `views/login.html` 里写的是:
//! ```html
//! <input type="text" name="username">
//! <input type="password" name="passwd">
//! ```
//! 所以 `LoginForm` 的字段名必须与它一致 (`passwd` 而不是 `password`)。
//!
//! # 登录成功后的流程
//!
//! 1. 生成会话 Cookie (与旧项目格式完全一致，可共用登录态)
//! 2. 响应里带 `Set-Cookie`
//! 3. 直接以 303 跳转到后台首页 `/`

use axum::extract::State;
use axum::http::header::SET_COOKIE;
use axum::response::{Html, IntoResponse, Redirect, Response};
use axum::{Form, Router};
use serde::Deserialize;
use serde_json::{Map, Value};
use std::sync::Arc;

use crate::error::AppResult;
use crate::middleware::session::{
    build_cookie_header, clear_cookie_header, encode_session_cookie, SessionCookie,
};
use crate::services::admins::AdminService;
use crate::template::render_single;
use crate::AppState;

/// 登录相关路由
pub fn routes() -> Router<Arc<AppState>> {
    use axum::routing::{get, post};

    Router::new()
        .route("/login", get(show_login))
        .route("/login/check", post(check_login))
        .route("/logout", get(logout))
}

/// GET /login - 显示登录页
pub async fn show_login(State(state): State<Arc<AppState>>) -> AppResult<impl IntoResponse> {
    let html = render_single("login.html", Map::new(), &state.config.base_url)?;
    Ok(Html(html))
}

/// 登录表单
///
/// `Deserialize` 让 axum 能把 `application/x-www-form-urlencoded`
/// 的请求体自动转成这个结构体 (替代 warp 的 `warp::body::form()`)。
#[derive(Debug, Deserialize)]
pub struct LoginForm {
    pub username: String,
    pub passwd: String,
}

/// POST /login/check - 校验登录
pub async fn check_login(
    State(state): State<Arc<AppState>>,
    Form(form): Form<LoginForm>,
) -> AppResult<Response> {
    // 1. 基础校验
    if form.username.trim().is_empty() || form.passwd.is_empty() {
        return Ok(hint_page(&state, "/login", "登录名和密码不能为空"));
    }

    // 2. 校验用户名 + 密码 (sha1 加盐，与旧项目算法一致)
    let admin = match AdminService::verify_login(&state.db, &form.username, &form.passwd).await? {
        Some(admin) => admin,
        None => return Ok(hint_page(&state, "/login", "用户名或密码错误")),
    };

    // 3. 更新最后登录时间 (失败不影响登录)
    let _ = AdminService::update_last_login(&state.db, admin.id).await;

    // 4. 生成 Cookie: base64(json{id, passwd, timestamp, userid})
    let cookie = SessionCookie::new(&admin);
    let cookie_value = encode_session_cookie(&cookie);
    // 30 天免登录 (与旧项目 Max-Age 一致)
    let cookie_header = build_cookie_header(
        &state.config.session_name,
        &cookie_value,
        Some(30 * 24 * 60 * 60),
    );

    // 5. 带上 Set-Cookie，直接跳转到后台首页，不再经过提示页
    Ok(([(SET_COOKIE, cookie_header)], Redirect::to("/")).into_response())
}

/// GET /logout - 退出登录
pub async fn logout(State(state): State<Arc<AppState>>) -> AppResult<Response> {
    // 清除 Cookie (Max-Age=0)，然后提示页跳回登录页
    let cookie_header = clear_cookie_header(&state.config.session_name);
    let html = hint_html(&state, "/login", "退出登录成功!!")?;
    Ok(([(SET_COOKIE, cookie_header)], Html(html)).into_response())
}

// =============================================================================
// 内部辅助函数
// =============================================================================

/// 渲染跳转提示页并包装成 HTML 响应
fn hint_page(state: &AppState, jump_url: &str, message: &str) -> Response {
    match hint_html(state, jump_url, message) {
        Ok(html) => Html(html).into_response(),
        Err(e) => e.into_response(),
    }
}

/// 渲染 hint.html (3 秒自动跳转的提示页)
fn hint_html(state: &AppState, jump_url: &str, message: &str) -> AppResult<String> {
    let mut data = Map::new();
    data.insert("jump_url".to_string(), Value::String(jump_url.to_string()));
    data.insert("message".to_string(), Value::String(message.to_string()));
    render_single("hint.html", data, &state.config.base_url)
}
