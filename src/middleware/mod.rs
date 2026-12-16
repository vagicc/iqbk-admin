//! 中间件 (Middleware) 模块入口
//!
//! # 旧项目 vs 新项目
//!
//! 旧项目用 warp 的 `Filter` 做请求管道:
//! ```rust,no_run
//! // 旧项目 warp 写法
//! warp::get()
//!     .and(warp::path("admins").and(warp::path("index")))
//!     .and(session::with_session())  // 检查登录 + 权限
//!     .and_then(admins_handler::list)
//!     .recover(session::inaccessible);
//! ```
//!
//! 新项目 axum 用 Tower 的 Service + Layer 做中间件:
//! ```rust,no_run
//! // 新项目 axum 写法
//! Router::new()
//!     .route("/api/admins", get(admins_controller::list))
//!     .route_layer(middleware::from_fn(require_auth));  // 中间件
//! ```
//!
//! 或者统一在路由组上加:
//! ```rust,no_run
//! let protected = Router::new()
//!     .route_layer(middleware::from_fn_with_state(state, require_auth_with_state));
//! ```
//!
//! # 中间件的工作原理
//!
//! Tower 的中间件是一个 `Service` 包装:
//! - 每个请求先经过中间件
//! - 中间件可以检查 cookie/header, 验证身份, 附加数据
//! - 然后把请求交给下一个 Service (通常是 handler)
//!
//! axum 提供了 `FromRequestParts` trait, 让我们用提取器的方式拿 Cookie/Header.
//! 所以新项目简化了: 直接在 handler 里用 `CookieJar` 提取器,
//! 而不是用中间件拦截. 这比 Tower 中间件更直观.

pub mod auth;
pub mod session; // 会话 / Cookie 处理 // 认证提取器 (RequireAuth)

// 重新导出常用的
pub use auth::RequireAuth;
pub use session::{
    build_cookie_header, clear_cookie_header, decode_session_cookie, encode_session_cookie,
    Session, SessionCookie,
};
