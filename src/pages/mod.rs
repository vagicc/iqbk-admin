//! 服务端渲染页面模块 (后台 HTML 界面)
//!
//! # 为什么 API 和页面要分两个模块?
//!
//! 这个项目同时提供两种响应:
//!
//! | 模块          | 响应格式 | 认证失败时        | 典型路径            |
//! |---------------|----------|-------------------|---------------------|
//! | `controllers` | JSON     | 401 JSON          | `/api/admins`       |
//! | `pages`       | HTML     | 302 跳转 `/login` | `/admins/index`     |
//!
//! 旧项目 warp 里两者混在 handlers/routes 中，新手很难分清哪个是接口、哪个是页面。
//! 这里按「响应格式」拆开，看目录就知道自己在改哪一层。

pub mod admins;
pub mod article;
pub mod article_category;
pub mod book;
pub mod book_category;
pub mod check;
pub mod column;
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
        .merge(upload::routes())
        .merge(check::routes())
        .merge(demo::routes())
        .merge(reptile::routes())
}

/// 页面级登录校验: 未登录就跳转登录页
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
