//! 会话（Session）与 Cookie 处理
//!
//! 本文件是「谁在访问系统」的唯一答案来源。它做三件事：
//!
//! 1. **编解码**：把登录信息序列化成 base64 字符串塞进 Cookie（以及反向解析）；
//! 2. **提取器**：实现 axum 的 `FromRequestParts`，让 handler 只要写
//!    `session: Session` 就自动完成「读 Cookie → 查库 → 校验 → 取 IP/路径/权限」；
//! 3. **可选提取器**：`OptionalSession` 在未登录时不报错而是返回 `None`，
//!    供页面路由做「未登录就跳转登录页」的处理。
//!
//! # Cookie 格式 (与旧项目保持一致)
//!
//! Cookie 的值是 `base64(json)`：
//!
//! ```text
//! base64({
//!   "id": "随机字符串",
//!   "passwd": "密码哈希",
//!   "timestamp": "随机字符串",
//!   "userid": 1
//! })
//! ```
//!
//! 保持相同格式意味着新旧系统可以共用同一份登录态，切换时用户无感知。
//!
//! # 本文件用到的 Rust 概念
//!
//! - **`#[derive(Serialize, Deserialize)]`**：让 `SessionCookie` 能在
//!   Rust 结构体与 JSON 之间自动互转，不需要手写字段拼装。
//! - **trait 实现泛型参数 `impl<S> FromRequestParts<S> for Session where ...`**：
//!   为「任意状态类型 S」实现提取器，但用 `where Arc<AppState>: FromRef<S>`
//!   约束「S 必须能取出 AppState」，于是框架能安全地把共享状态交给提取器。
//! - **关联类型 `type Rejection`**：定义「提取失败时返回什么错误」，
//!   这里直接用项目统一的 [`AppError`]，所以未登录会变成 401 响应。
//! - **`Option` 链式 `and_then` / `or_else`**：解析 IP 时层层尝试
//!   `X-Forwarded-For` → `X-Real-IP`，都不存在就是 `None`。
//! - **`match` + `?` + `ok_or`**：`Option` 转 `Result` 的惯用法
//!   （`ok_or(AppError::Unauthorized)?` 表示「没有就当作未登录」）。
//! - **`Infallible`**：表示「永不失败」的错误类型，用于 `OptionalSession`。
//!
//! [`AppError`]: crate::error::AppError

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
///
/// 这是「客户端可见」的最小凭据集合：
/// 只放能定位用户和验证身份的必要信息，不放昵称、权限等（那些每次查库取最新值）。
///
/// 四个字段都会参与 JSON 序列化，字段名就是 Cookie 里的 key。
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct SessionCookie {
    /// 随机串，用于让每次登录的 Cookie 值不同（避免固定值被复用）
    pub id: String,
    /// 密码哈希。与数据库里的 password 比对，用于「改密后旧 Cookie 立即失效」
    pub passwd: String,
    /// 随机串（旧系统遗留字段，用于区分同一次登录的多个 Cookie）
    pub timestamp: String,
    /// 管理员 ID，最关键字段：拿它去数据库查出完整用户
    pub userid: i32,
}

impl SessionCookie {
    /// 创建新的会话 Cookie 数据（登录成功时调用）
    ///
    /// `&AdminModel` 用借用而不是拿走所有权：登录流程后续还要用 admin。
    pub fn new(admin: &AdminModel) -> Self {
        Self {
            id: random_key(34),
            // 把密码哈希也放进来，改密后旧 Cookie 自然失效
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

/// 解码后的完整会话对象（在 handler 中使用）
///
/// 与 [`SessionCookie`] 的区别：`SessionCookie` 是「存到浏览器里的」，字段少、可信度低；
/// `Session` 是「服务端校验后构造的」，包含从数据库查出的**最新**用户信息，
/// handler 拿到它就说明对方已登录且权限校验通过。
#[derive(Debug, Clone)]
pub struct Session {
    /// 完整的管理员信息（每次请求从数据库查出，保证状态最新）
    pub admin: AdminModel,
    /// 客户端 IP 地址（优先取代理头，取不到则为 None）
    pub ip: Option<String>,
    /// 规范化后的请求路径（只留前两段，如 `article/edit`）
    ///
    /// 用途：权限表、菜单表、左侧菜单高亮都按这个粒度匹配。
    pub url_path: String,
}

// =============================================================================
// Cookie 编解码
// -----------------------------------------------------------------------------

/// 把 `SessionCookie` 编码成 Cookie 的值（JSON → base64）
///
/// 为什么要 base64？Cookie 值里不允许出现分号、逗号、空格等字符，
/// 而 JSON 里满是这些符号，直接放进去会被浏览器截断。base64 只含安全字符。
pub fn encode_session_cookie(cookie: &SessionCookie) -> String {
    // 序列化一个只含字符串和 i32 的结构体不会失败，故用 expect
    let json = serde_json::to_string(cookie).expect("SessionCookie 序列化失败");
    general_purpose::STANDARD.encode(json.as_bytes())
}

/// 把 Cookie 的值解码成 `SessionCookie`（base64 → JSON）
///
/// # 返回
///
/// - 成功返回 `SessionCookie`
/// - 失败返回 `String`（人类可读的失败原因），由调用方决定是否记日志
///
/// 注意这里**不用** `AppError`：Cookie 被篡改属于常见的恶意输入，
/// 上层统一当作「未登录」处理，不需要区分具体哪一步失败。
pub fn decode_session_cookie(value: &str) -> Result<SessionCookie, String> {
    // 三步都可能失败，每步用 map_err 转成 String，`?` 失败即返回
    let decoded_bytes = general_purpose::STANDARD
        .decode(value.as_bytes())
        .map_err(|e| format!("base64 解码失败: {}", e))?;

    let decoded_string =
        String::from_utf8(decoded_bytes).map_err(|e| format!("UTF-8 转换失败: {}", e))?;

    let cookie: SessionCookie =
        serde_json::from_str(&decoded_string).map_err(|e| format!("JSON 解析失败: {}", e))?;

    Ok(cookie)
}

/// 构造完整的 `Set-Cookie` 响应头值
///
/// # 参数
///
/// - `session_name`: Cookie 名（来自配置 `SESSION_NAME`）
/// - `cookie_value`: [`encode_session_cookie`] 生成的值
/// - `max_age_secs`: 有效期（秒）。`None` 表示「会话级 Cookie」，
///   关闭浏览器即失效
///
/// 生成的属性含义：
/// - `Path=/`：整个站点都可读
/// - `SameSite=Lax`：跨站请求默认不带 Cookie，缓解 CSRF
/// - `HttpOnly`：JavaScript 读不到，防止 XSS 偷走会话
pub fn build_cookie_header(
    session_name: &str,
    cookie_value: &str,
    max_age_secs: Option<i64>,
) -> String {
    // `vec![...]` 宏构造 Vec<String>
    let mut parts = vec![
        format!("{}={}", session_name, cookie_value),
        "Path=/".to_string(),
        "SameSite=Lax".to_string(),
        "HttpOnly".to_string(),
    ];

    // 只有传了有效期才追加 Max-Age，用 `if let Some(age)` 解包
    if let Some(age) = max_age_secs {
        parts.push(format!("Max-Age={}", age));
    }

    parts.join("; ")
}

/// 构造清除 Cookie 的 header（退出登录时用）
///
/// 原理：写一个同名、空值、`Max-Age=0` 的 Cookie，
/// 浏览器收到后立即把它删掉。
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
// axum 会自动帮我们从 Request 里提取并验证。
//
// 与 FromRequest 的区别：FromRequestParts 只访问请求的「元数据」
// （方法、路径、头、扩展），不消耗请求体，因此不为 body 的 handler
// （比如带 Json<Form> 参数的）也能同时使用。

// Rust 1.75+ 支持 async fn in trait, 不需要 #[async_trait] 宏了
impl<S> FromRequestParts<S> for Session
where
    S: Send + Sync,
    // 约束：从任意状态 S 都能取出 Arc<AppState>（由 with_state 提供）
    Arc<AppState>: FromRef<S>,
{
    // 提取失败时返回的错误类型，直接复用应用统一错误
    type Rejection = crate::error::AppError;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        // 从泛型状态 S 里取出 AppState（Arc 克隆，开销极小）
        let app_state = Arc::<AppState>::from_ref(state);

        // 1. 从 headers 里取 Cookie（注意 HTTP 头名不区分大小写）
        let cookie_header = parts.headers.get("cookie");
        let cookie_value = match cookie_header {
            Some(h) => {
                // to_str 失败说明头部含非 ASCII 字节，视为非法请求
                let cookie_str = h
                    .to_str()
                    .map_err(|_| crate::error::AppError::Unauthorized)?;
                // 一条 Cookie 头里可能有多个 name=value，只挑我们自己的那个
                find_cookie_value(cookie_str, &app_state.config.session_name)
                    .ok_or(crate::error::AppError::Unauthorized)?
            }
            // 完全没有 Cookie 头 → 未登录
            None => return Err(crate::error::AppError::Unauthorized),
        };

        // 2. 解码 Cookie（失败一律视为未登录，不泄露原因）
        let session_cookie = decode_session_cookie(&cookie_value)
            .map_err(|_| crate::error::AppError::Unauthorized)?;

        // userid 非法（0 或负数）说明 Cookie 被伪造过
        if session_cookie.userid < 1 {
            return Err(crate::error::AppError::Unauthorized);
        }

        // 3. 查数据库验证管理员是否存在、密码是否匹配
        use crate::services::admins::AdminService;

        // 两次 `?`：一次处理数据库错误，一次把 Option 转成「未登录」
        let admin = AdminService::find_by_id(&app_state.db, session_cookie.userid)
            .await?
            .ok_or(crate::error::AppError::Unauthorized)?;

        if admin.password != session_cookie.passwd {
            // 用户改过密码，或 Cookie 里的哈希是伪造的
            return Err(crate::error::AppError::Unauthorized);
        }

        // 4. 拿客户端 IP（优先 X-Forwarded-For，其次 X-Real-IP）
        // 这两个头由反向代理（Nginx 等）写入；
        // 链式调用含义：有头 → 转字符串 → 取逗号前第一段（最原始的客户端 IP）
        let ip = parts
            .headers
            .get("x-forwarded-for")
            .and_then(|h| h.to_str().ok())
            .and_then(|s| s.split(',').next().map(|s| s.trim().to_string()))
            // 前者全失败时才执行 or_else 里的闭包
            .or_else(|| {
                parts
                    .headers
                    .get("x-real-ip")
                    .and_then(|h| h.to_str().ok().map(|s| s.to_string()))
            });

        // 5. 把请求路径规范化（/article/edit/12 -> article/edit）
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

        // 走到这里说明：已登录 + 有权限，构造 Session 交给 handler
        Ok(Session {
            admin,
            ip,
            url_path,
        })
    }
}

/// 把请求路径规范化为权限表 / 菜单表使用的两段式路径
///
/// 例如 `/article/edit/12` → `article/edit`，根路径 `/` 保持不变。
/// 设计原因：权限是按「模块/动作」授权的，后面的记录 ID 不参与判断。
fn normalize_url_path(path: &str) -> String {
    // trim_matches 去掉首尾所有 '/'
    let trimmed = path.trim_matches('/');
    if trimmed.is_empty() {
        return "/".to_string();
    }
    // split 返回迭代器，逐个 next() 取段
    let mut segments = trimmed.split('/');
    let first = segments.next().unwrap_or_default();
    match segments.next() {
        // 有两段及以上：拼成 "first/second"
        Some(second) => format!("{}/{}", first, second),
        // 只有一段：原样返回
        None => first.to_string(),
    }
}

/// 从 Cookie 头字符串中找到指定 name 的值
///
/// Cookie 头格式：`"name1=value1; name2=value2; ..."`
///
/// 实现思路：先按 `;` 切成若干对，再按 `=` 切成 name/value，
/// 用 `filter_map` 丢掉「格式不对」的项，只保留名字匹配的那一个。
/// `filter_map` 的闭包里用 `?` 在 `Option` 上提前返回 —— 这是允许的，
/// 因为闭包返回类型就是 `Option<String>`。
fn find_cookie_value(cookie_header: &str, target_name: &str) -> Option<String> {
    // Cookie 格式: "name1=value1; name2=value2; ..."
    cookie_header
        .split(';')
        .map(|s| s.trim())
        .filter_map(|pair| {
            // 用 splitn(2, '=') 只切一刀，这样 value 里即使含 '=' 也不会被切断
            let mut it = pair.splitn(2, '=');
            let name = it.next()?;
            let value = it.next()?;
            if name == target_name {
                Some(value.to_string())
            } else {
                None
            }
        })
        // 可能一个都没有，取第一个（.next() 返回 Option）
        .next()
}

// =============================================================================
// 可选会话提取器 (给 HTML 页面路由用)
// -----------------------------------------------------------------------------
// 上面的 Session 提取器在未登录时会直接返回 401 JSON。
// 但页面路由希望「未登录就跳转到登录页」，所以这里提供一个不会失败的版本：
// 提取成功得到 Some(Session)，失败得到 None，由 handler 自己决定怎么办。

/// 可选会话：未登录时为 `None`
///
/// 这是一个「新类型包装」（newtype wrapper）：`tuple struct` 只包一个 `Option<Session>`，
/// 目的不是加字段，而是**给 `Option<Session>` 一个独立的类型身份**，
/// 才能为它实现 axum 的提取器 trait（Rust 不允许给外部类型实现外部 trait）。
pub struct OptionalSession(pub Option<Session>);

impl<S> FromRequestParts<S> for OptionalSession
where
    S: Send + Sync,
    Arc<AppState>: FromRef<S>,
{
    // 这个提取器永远不会拒绝请求, 所以用 Infallible（「不可能发生」的空类型）
    type Rejection = std::convert::Infallible;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        // 直接复用严格版的逻辑，把错误「吞掉」变成 None。
        // 注意这里必须保留 `?` 的语义差异：我们是主动把 Err 转成 Ok(None)。
        match Session::from_request_parts(parts, state).await {
            Ok(session) => Ok(OptionalSession(Some(session))),
            Err(_) => Ok(OptionalSession(None)),
        }
    }
}
