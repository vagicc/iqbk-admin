//! 认证控制器 —— 登录 / 登出 / 当前用户
//!
//! 提供 `/api/auth/*` 下的四个接口，是前端（以及第三方调用方）获取登录态的唯一入口。
//! 真正的密码校验在 `services::admins::AdminService::verify_login`，
//! Cookie 的编解码在 `middleware::session`，本文件只做编排。
//!
//! # 本文件用到的 Rust 概念
//!
//! - **`Form<T>` 提取器**：把 `application/x-www-form-urlencoded` 请求体反序列化成
//!   结构体；换成 `Json<T>` 就能接受 JSON —— 两者都依赖 `serde::Deserialize`。
//! - **`Session` 作为 handler 参数**：它实现了 `FromRequestParts`，axum 会在调用
//!   handler 之前自动完成「读 Cookie → 查库 → 校验」，失败直接返回 401，
//!   handler 内部拿到的就是「一定已登录」的状态。
//! - **`State<Arc<AppState>>`**：`Arc` 是原子引用计数，克隆只增加计数、不复制数据，
//!   因此可以把数据库连接池与配置廉价地共享给所有请求。
//! - **`Result<impl IntoResponse, AppError>`**：成功返回具体响应（`Json` / 带
//!   `Set-Cookie` 的响应），失败统一交给 `AppError` 转成 HTTP 错误。
//! - **`?` 与 `ok_or`**：`verify_login` 返回 `Option`，用 `ok_or(AppError::AuthFailed)?`
//!   把「查不到」转成 401 错误并立即返回。
//! - **`let _ = ...`**：显式忽略返回值（这里是「更新最后登录时间失败也不影响登录」）。
//! - **`header.parse().unwrap()`**：`HeaderValue` 由字符串解析而来；这里的字符串
//!   完全由我们自己构造，属于「不可能失败」的场景，故可安全 `unwrap`。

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

/// 注册认证相关路由（在 `routes/mod.rs` 里挂到 `/api/auth` 前缀下）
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

    // 1. 验证用户名密码；`ok_or(...)?` 把 None（用户名/密码不对）转成 401 错误
    let admin = AdminService::verify_login(&state.db, &input.username, &input.password)
        .await?
        .ok_or(crate::error::AppError::AuthFailed)?;

    // 2. 更新最后登录时间；失败不影响登录本身，所以用 `let _` 忽略结果
    let _ = AdminService::update_last_login(&state.db, admin.id).await;

    // 3. 构造并编码 SessionCookie（序列化成 JSON 再 base64）
    let cookie_data = SessionCookie::new(&admin);
    let cookie_value = encode_session_cookie(&cookie_data);

    // 4. 构造 Set-Cookie header，有效期 30 天（单位是秒）
    let cookie_header = build_cookie_header(&cfg.session_name, &cookie_value, Some(86400 * 30));

    // 5. 构造 JSON 响应体（`AdminResponse::from` 会去掉密码与盐）
    let admin_resp = crate::services::admins::AdminResponse::from(admin);
    let body = success(admin_resp);
    let mut response = axum::Json(body).into_response();

    // 6. 把 Set-Cookie 加到响应头（覆盖写，避免重复）
    response
        .headers_mut()
        .insert("set-cookie", cookie_header.parse().unwrap());

    Ok(response)
}

/// 登出接口
///
/// 让浏览器把 Cookie 置空并立即过期；服务端无状态，所以不需要额外的清理动作。
pub async fn logout(
    State(state): State<Arc<AppState>>,
) -> Result<impl IntoResponse, crate::error::AppError> {
    let cfg = &state.config;

    // Max-Age=0 的 Set-Cookie 会让浏览器删除同名 Cookie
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
/// handler 里直接写 `session: Session`，axum 会自动用我们在
/// `middleware/session.rs` 里实现的 `FromRequestParts` trait 从 Cookie 里解析并验证。
///
/// 如果用户未登录，`Session` 的提取会失败，axum 会调用 `AppError` 的 `IntoResponse`。
pub async fn current_user(
    State(_state): State<Arc<AppState>>,
    session: Session,
) -> Result<impl IntoResponse, crate::error::AppError> {
    // `_state` 下划线开头 = 本函数用不到它，但为了提取器顺序仍需声明
    let admin_resp = crate::services::admins::AdminResponse::from(session.admin);
    Ok(Json(success(admin_resp)))
}

/// 检查登录状态（轻量级）
///
/// 返回 JSON `{"status": 200, "data": true/false}`，
/// 只判断「浏览器是否带了 cookie」，不查库、不校验签名，适合前端做快速判断。
pub async fn check(headers: HeaderMap) -> Result<impl IntoResponse, crate::error::AppError> {
    // 简单检查是否有 cookie
    let has_cookie = headers.get("cookie").is_some();
    Ok(Json(success(has_cookie)))
}
