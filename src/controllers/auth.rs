//! 认证控制器 - 登录 / 登出
//!
//! # 与旧项目的对比
//!
//! 旧项目 warp 把登录逻辑写在 login_handler.rs 里，通过 warpp Filter 注册到 login_route.rs。
//! 新项目 axum 直接在 controller 里写 handler，通过 Router.route() 注册。
//!
//! # 新特性
//!
//! 1. **统一 JSON 响应格式** (ApiResponse)
//! 2. **Form 提取器** 让表单解析更直观 (旧项目用 warp::body::form())
//! 3. **? 操作符** 让错误传播更简洁 (旧项目需要手动 match/Ok/Err)

use crate::common::response::{success, ApiResponse};
use crate::config::AppConfig;
use crate::middleware::{
    build_cookie_header, clear_cookie_header, encode_session_cookie, Session, SessionCookie,
};
use crate::services::admins::{AdminService, LoginInput};
use crate::AppState;

use axum::extract::{Form, State};
use axum::http::HeaderMap;
use axum::response::IntoResponse;
use axum::routing::{get, post};
use axum::{Json, Router};

use std::sync::Arc;

// =============================================================================
// 路由注册
// =============================================================================

/// 注册认证相关路由
pub fn routes() -> Router<Arc<AppState>> {
    Router::new()
        // POST /api/auth/login - 登录
        .route("/login", post(login))
        // POST /api/auth/logout - 登出
        .route("/logout", post(logout))
        // GET /api/auth/me - 获取当前登录用户信息
        .route("/me", get(current_user))
        // GET /api/auth/check - 检查登录状态
        .route("/check", get(check))
}

// =============================================================================
// Handler 实现
// =============================================================================

/// 登录接口
///
/// # 请求格式 (JSON)
///
/// ```json
/// {
///   "username": "admin",
///   "password": "123456"
/// }
/// ```
///
/// 或者表单: `application/x-www-form-urlencoded`
/// username=admin&password=123456
///
/// # 响应
///
/// 成功: HTTP 200, 自动设置 Set-Cookie
/// ```json
/// {"status": 200, "message": "登录成功", "data": {...admin信息...}}
/// ```
///
/// 失败: HTTP 401
/// ```json
/// {"status": 401, "error": "用户名或密码错误"}
/// ```
pub async fn login(
    State(state): State<Arc<AppState>>,
    Form(input): Form<LoginInput>,
) -> Result<impl IntoResponse, crate::error::AppError> {
    let cfg: &AppConfig = &state.config;

    // 1. 验证用户名密码
    let admin = AdminService::verify_login(&state.db, &input.username, &input.password)
        .await?
        .ok_or(crate::error::AppError::AuthFailed)?;

    // 2. 更新最后登录时间
    let _ = AdminService::update_last_login(&state.db, admin.id).await;

    // 3. 构造并编码 SessionCookie
    let cookie_data = SessionCookie::new(&admin);
    let cookie_value = encode_session_cookie(&cookie_data);

    // 4. 构造 Set-Cookie header
    let cookie_header = build_cookie_header(&cfg.session_name, &cookie_value, Some(86400 * 30));

    // 5. 构造响应
    let admin_resp = crate::services::admins::AdminResponse::from(admin);
    let body = success(admin_resp);
    let mut response = axum::Json(body).into_response();

    // 6. 把 Set-Cookie 加到响应头
    response
        .headers_mut()
        .insert("set-cookie", cookie_header.parse().unwrap());

    Ok(response)
}

/// 登出接口
///
/// 清除 Cookie 让 Session 失效
pub async fn logout(
    State(state): State<Arc<AppState>>,
) -> Result<impl IntoResponse, crate::error::AppError> {
    let cfg = &state.config;

    let clear_header = clear_cookie_header(&cfg.session_name);
    let body = ApiResponse::<()>::success_msg((), "已退出登录");
    let mut response = axum::Json(body).into_response();

    response
        .headers_mut()
        .insert("set-cookie", clear_header.parse().unwrap());

    Ok(response)
}

/// 获取当前登录用户信息
///
/// # 关键点
///
/// handler 里直接写 `session: Session`, axum 会自动用我们在
/// middleware/session.rs 里实现的 FromRequestParts trait 从 Cookie 里解析并验证.
///
/// 如果用户未登录, Session 的提取会失败, axum 会调用 AppError 的 IntoResponse.
pub async fn current_user(
    State(_state): State<Arc<AppState>>,
    session: Session,
) -> Result<impl IntoResponse, crate::error::AppError> {
    let admin_resp = crate::services::admins::AdminResponse::from(session.admin);
    Ok(Json(success(admin_resp)))
}

/// 检查登录状态 (轻量级)
///
/// 返回 JSON `{"status": 200, "data": true/false}`
/// 前端可以用来判断是否需要自动登录
pub async fn check(headers: HeaderMap) -> Result<impl IntoResponse, crate::error::AppError> {
    // 简单检查是否有 cookie
    let has_cookie = headers.get("cookie").is_some();
    Ok(Json(success(has_cookie)))
}
