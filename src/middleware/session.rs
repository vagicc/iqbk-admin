//! 会话 / Cookie 处理模块
//!
//! 旧项目的 session.rs 把 Cookie 编解码和权限校验混在一起。
//! 这里拆分成独立的函数，每个函数职责单一。
//!
//! # Cookie 格式 (与旧项目保持一致)
//!
//! 旧项目的 Cookie 值是:
//! ```
//! base64({
//!   "id": "随机字符串",
//!   "passwd": "密码哈希",
//!   "timestamp": "随机字符串",
//!   "userid": 1
//! })
//! ```
//!
//! 这里保持相同的格式，这样新旧项目可以无缝切换。

use crate::common::utils::random_key;
use crate::entities::admins::Model as AdminModel;

use axum::extract::{FromRef, FromRequestParts};
use axum::http::request::Parts;
use base64::{engine::general_purpose, Engine as _};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

use crate::AppState;

// =============================================================================
// Session 结构体
// -----------------------------------------------------------------------------
// 存 Cookie 里的内容 - 与旧项目 session::Cookie 一致

/// Cookie 中存储的会话数据
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct SessionCookie {
    pub id: String,
    pub passwd: String,
    pub timestamp: String,
    pub userid: i32,
}

impl SessionCookie {
    /// 创建新的会话 Cookie 数据
    pub fn new(admin: &AdminModel) -> Self {
        Self {
            id: random_key(34),
            passwd: admin.password.clone(),
            timestamp: random_key(8),
            userid: admin.id,
        }
    }
}

// =============================================================================
// Session (从 Cookie 解码后)
// -----------------------------------------------------------------------------
// 包含更丰富的信息，如 admin 完整模型、请求路径等

/// 解码后的完整会话对象 (在 handler 中使用)
#[derive(Debug, Clone)]
pub struct Session {
    /// 完整的管理员信息 (从数据库查出的最新状态)
    pub admin: AdminModel,
    /// 客户端 IP 地址
    pub ip: Option<String>,
    /// 当前请求的 URL 路径 (处理后: 只留前两段)
    pub url_path: String,
}

// =============================================================================
// Cookie 编解码
// -----------------------------------------------------------------------------

/// 把 SessionCookie 编码成 Cookie 字符串值 (base64 + json)
pub fn encode_session_cookie(cookie: &SessionCookie) -> String {
    let json = serde_json::to_string(cookie).expect("SessionCookie 序列化失败");
    general_purpose::STANDARD.encode(json.as_bytes())
}

/// 把 Cookie 字符串值解码成 SessionCookie
pub fn decode_session_cookie(value: &str) -> Result<SessionCookie, String> {
    let decoded_bytes = general_purpose::STANDARD
        .decode(value.as_bytes())
        .map_err(|e| format!("base64 解码失败: {}", e))?;

    let decoded_string =
        String::from_utf8(decoded_bytes).map_err(|e| format!("UTF-8 转换失败: {}", e))?;

    let cookie: SessionCookie =
        serde_json::from_str(&decoded_string).map_err(|e| format!("JSON 解析失败: {}", e))?;

    Ok(cookie)
}

/// 构造完整的 Set-Cookie header 值
pub fn build_cookie_header(
    session_name: &str,
    cookie_value: &str,
    max_age_secs: Option<i64>,
) -> String {
    let mut parts = vec![
        format!("{}={}", session_name, cookie_value),
        "Path=/".to_string(),
        "SameSite=Lax".to_string(),
        "HttpOnly".to_string(),
    ];

    if let Some(age) = max_age_secs {
        parts.push(format!("Max-Age={}", age));
    }

    parts.join("; ")
}

/// 构造清除 Cookie 的 header (退出登录时用)
pub fn clear_cookie_header(session_name: &str) -> String {
    build_cookie_header(session_name, "", Some(0))
}

// =============================================================================
// axum 提取器: 从 Cookie 中解析 Session
// -----------------------------------------------------------------------------
// 实现 FromRequestParts trait 后, handler 可以直接写:
// ```rust,no_run
// async fn list(session: Session) { ... }
// ```
// axum 会自动帮我们从 Request 里提取并验证

// Rust 1.75+ 支持 async fn in trait, 不需要 #[async_trait] 宏了
impl<S> FromRequestParts<S> for Session
where
    S: Send + Sync,
    Arc<AppState>: FromRef<S>,
{
    type Rejection = crate::error::AppError;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        // 拿到 AppState
        let app_state = Arc::<AppState>::from_ref(state);

        // 1. 从 headers 里取 Cookie
        let cookie_header = parts.headers.get("cookie");
        let cookie_value = match cookie_header {
            Some(h) => {
                let cookie_str = h
                    .to_str()
                    .map_err(|_| crate::error::AppError::Unauthorized)?;
                // 从 cookie 字符串中找到我们的 session cookie
                find_cookie_value(cookie_str, &app_state.config.session_name)
                    .ok_or(crate::error::AppError::Unauthorized)?
            }
            None => return Err(crate::error::AppError::Unauthorized),
        };

        // 2. 解码 Cookie
        let session_cookie = decode_session_cookie(&cookie_value)
            .map_err(|_| crate::error::AppError::Unauthorized)?;

        if session_cookie.userid < 1 {
            return Err(crate::error::AppError::Unauthorized);
        }

        // 3. 查数据库验证管理员是否存在、密码是否匹配
        use crate::services::admins::AdminService;

        let admin = AdminService::find_by_id(&app_state.db, session_cookie.userid)
            .await?
            .ok_or(crate::error::AppError::Unauthorized)?;

        if admin.password != session_cookie.passwd {
            // 用户改过密码
            return Err(crate::error::AppError::Unauthorized);
        }

        // 4. 拿客户端 IP (从 X-Forwarded-For 或 RemoteAddr)
        let ip = parts
            .headers
            .get("x-forwarded-for")
            .and_then(|h| h.to_str().ok())
            .and_then(|s| s.split(',').next().map(|s| s.trim().to_string()))
            .or_else(|| {
                parts
                    .headers
                    .get("x-real-ip")
                    .and_then(|h| h.to_str().ok().map(|s| s.to_string()))
            });

        // 5. 获取请求路径并规范化 (只保留前两段，如 /article/edit/12 -> article/edit)
        let url_path = normalize_url_path(parts.uri.path());

        // 6. 权限校验：与旧项目一致，登录后仍需具备对应路径的权限
        // 旧项目没有 /api 路由，新版 JSON API 不在权限体系内，直接放行
        if !url_path.starts_with("api")
            && !crate::services::rights::RightsService::permit(
                &app_state.db,
                &url_path,
                admin.role.unwrap_or(0),
            )
            .await?
        {
            return Err(crate::error::AppError::Unauthorized);
        }

        Ok(Session {
            admin,
            ip,
            url_path,
        })
    }
}

/// 把请求路径规范化为权限表/菜单表使用的两段式路径。
///
/// 例如 `/article/edit/12` -> `article/edit`，根路径 `/` 保持不变。
fn normalize_url_path(path: &str) -> String {
    let trimmed = path.trim_matches('/');
    if trimmed.is_empty() {
        return "/".to_string();
    }
    let mut segments = trimmed.split('/');
    let first = segments.next().unwrap_or_default();
    match segments.next() {
        Some(second) => format!("{}/{}", first, second),
        None => first.to_string(),
    }
}

/// 从 Cookie 字符串中找到指定 name 的值
fn find_cookie_value(cookie_header: &str, target_name: &str) -> Option<String> {
    // Cookie 格式: "name1=value1; name2=value2; ..."
    cookie_header
        .split(';')
        .map(|s| s.trim())
        .filter_map(|pair| {
            let mut it = pair.splitn(2, '=');
            let name = it.next()?;
            let value = it.next()?;
            if name == target_name {
                Some(value.to_string())
            } else {
                None
            }
        })
        .next()
}

// =============================================================================
// 可选会话提取器 (给 HTML 页面路由用)
// -----------------------------------------------------------------------------
// 上面的 Session 提取器在未登录时会直接返回 401 JSON。
// 但页面路由希望「未登录就跳转到登录页」，所以这里提供一个不会失败的版本：
// 提取成功得到 Some(Session)，失败得到 None，由 handler 自己决定怎么办。

/// 可选会话: 未登录时为 None
pub struct OptionalSession(pub Option<Session>);

impl<S> FromRequestParts<S> for OptionalSession
where
    S: Send + Sync,
    Arc<AppState>: FromRef<S>,
{
    // 这个提取器永远不会拒绝请求, 所以用 Infallible
    type Rejection = std::convert::Infallible;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        match Session::from_request_parts(parts, state).await {
            Ok(session) => Ok(OptionalSession(Some(session))),
            Err(_) => Ok(OptionalSession(None)),
        }
    }
}
