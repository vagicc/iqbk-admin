//! 中间件 / 请求提取器模块入口
//!
//! 本模块负责「请求进入业务逻辑之前」的事情：解析 Cookie、校验登录态、
//! 检查权限。拆成两个子模块：
//!
//! - [`session`]：Cookie 编解码 + `Session` 提取器（含登录与权限校验）
//! - [`auth`]：`RequireAuth` 别名 + 手动权限检查辅助函数
//!
//! # 旧项目 vs 新项目
//!
//! 旧项目用 warp 的 `Filter` 做请求管道（只能在路由上串起来）:
//! ```rust,no_run
//! // 旧项目 warp 写法
//! warp::get()
//!     .and(warp::path("admins").and(warp::path("index")))
//!     .and(session::with_session())  // 检查登录 + 权限
//!     .and_then(admins_handler::list)
//!     .recover(session::inaccessible);
//! ```
//!
//! 新项目 axum 有两种选择：Tower 中间件，或**提取器**。
//! ```rust,no_run
//! // 方式一: Tower 中间件
//! Router::new()
//!     .route("/api/admins", get(admins_controller::list))
//!     .route_layer(middleware::from_fn(require_auth));
//! ```
//!
//! ```rust,no_run
//! // 方式二（本项目采用）: 在 handler 参数里写 Session，框架自动校验
//! async fn list(session: Session) { /* 能进到这里说明已登录 */ }
//! ```
//!
//! # 为什么本项目选提取器?
//!
//! axum 的 `FromRequestParts` trait 让我们把「取 Cookie → 校验 → 查出用户」
//! 封装成一个类型。handler 只要声明参数类型，框架就会在调用前完成校验，
//! 失败则短路返回错误响应。相比中间件，它更直观、更类型安全：
//! **没拿到 `Session` 就拿不到用户身份，不可能忘记鉴权**。
//!
//! # 本文件用到的 Rust 概念
//!
//! - **`pub mod` / `pub use`**：声明子模块，并把常用项提升到本模块路径，
//!   于是外部只需 `use crate::middleware::Session;`。
//! - **重导出（re-export）让接口稳定**：将来把 `Session` 挪到别的文件，
//!   只要这个 `pub use` 还在，调用方代码一行都不用改。

pub mod auth; // 认证辅助（RequireAuth 别名、权限检查）
pub mod session; // 会话 / Cookie 处理与 Session 提取器

// 重新导出常用的，简化外部 `use` 路径
pub use auth::RequireAuth;
pub use session::{
    build_cookie_header, clear_cookie_header, decode_session_cookie, encode_session_cookie,
    Session, SessionCookie,
};
