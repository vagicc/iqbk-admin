//! 服务端渲染页面模块（后台 HTML 界面）
//!
//! 本模块是「HTML 层」：每个文件对应后台的一个页面（或一组页面），
//! 处理函数从 service 取数据、拼 Handlebars 上下文、渲染模板返回 HTML。
//! 它与 `controllers` 模块共用同一套 `services`，区别只在响应格式。
//!
//! # 为什么 API 和页面要分两个模块？
//!
//! 这个项目同时提供两种响应：
//!
//! | 模块          | 响应格式 | 认证失败时        | 典型路径            |
//! |---------------|----------|-------------------|---------------------|
//! | `controllers` | JSON     | 401 JSON          | `/api/admins`       |
//! | `pages`       | HTML     | 302 跳转 `/login` | `/admins/index`     |
//!
//! 旧项目 warp 里两者混在 handlers/routes 中，新手很难分清哪个是接口、哪个是页面。
//! 这里按「响应格式」拆开，看目录就知道自己在改哪一层。
//!
//! # 本文件用到的 Rust 概念
//!
//! - **`pub mod`**：把所有页面子模块声明为公开，`routes()` 才能引用它们。
//! - **`Router::merge`**：把多个同状态类型的 `Router` 合并成一个；
//!   要求每个子路由的状态都是 `Arc<AppState>`，否则编译不通过。
//! - **`Option::ok_or_else`**：把「没有 session」转成 `AppError::Redirect`，
//!   于是未登录访问页面会收到 302 而不是 401。
//! - **返回值 `AppResult<Session>`**：`AppResult<T>` 是 `Result<T, AppError>` 的别名，
//!   配合 `?` 就能在 handler 里「未登录直接跳转」。

pub mod admins;
pub mod article;
pub mod article_category;
pub mod book;
pub mod book_category;
pub mod check;
pub mod column;
pub mod comments;
pub mod demo;
pub mod home;
pub mod login;
pub mod menus;
pub mod record;
pub mod reptile;
pub mod rights;
pub mod roles;
pub mod upload;

use axum::Router;
use std::sync::Arc;

use crate::error::{AppError, AppResult};
use crate::middleware::session::{OptionalSession, Session};
use crate::AppState;

/// 合并所有页面路由
///
/// 注意: 页面路由是根路径 (`/login`、`/admins/index` 等)，
/// 和 `/api` 前缀下的 JSON 接口互不干扰。
pub fn routes() -> Router<Arc<AppState>> {
    Router::new()
        .merge(login::routes())
        .merge(home::routes())
        .merge(admins::routes())
        .merge(roles::routes())
        .merge(menus::routes())
        .merge(record::routes())
        .merge(rights::routes())
        .merge(article::routes())
        .merge(article_category::routes())
        .merge(book::routes())
        .merge(book_category::routes())
        .merge(column::routes())
        .merge(comments::routes())
        .merge(upload::routes())
        .merge(check::routes())
        .merge(demo::routes())
        .merge(reptile::routes())
}

/// 页面级登录校验：未登录就跳转登录页
///
/// 页面 handler 统一以 `session: OptionalSession` 接收会话，
/// 再调用本函数把它「升级」成必定存在 `Session`；失败时返回
/// `AppError::Redirect("/login")`，由错误层转成 302 响应。
///
/// 用法:
/// ```rust,no_run
/// let session = require_session(opt_session)?; // 未登录时直接 302
/// ```
pub fn require_session(session: OptionalSession) -> AppResult<Session> {
    session
        .0
        .ok_or_else(|| AppError::Redirect("/login".to_string()))
}
