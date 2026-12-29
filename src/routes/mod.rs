//! 路由注册
//!
//! 把 controllers（JSON API）和 pages（HTML 页面）定义的路由合并成一个
//! 完整的 `Router`，`main.rs` 里只需调用 [`register`]。
//!
//! # axum 路由特点
//!
//! 旧项目 warp 用 `.or()` 把 Filter 组合起来:
//! ```rust,no_run
//! warp::get().and(path("a")).or(warp::post().and(path("b")))
//! ```
//!
//! 新项目 axum 用 `Router::new().route().nest()`，一眼能看出「路径 → 处理函数」:
//! ```rust,no_run
//! Router::new()
//!     .route("/a", get(handler))
//!     .route("/b", post(handler))
//! ```
//!
//! 用 `nest` 可以把一组路由挂在某个前缀下（模块分组、版本控制等）:
//! ```rust,no_run
//! Router::new()
//!     .nest("/api/auth", auth_controller::routes())
//!     .nest("/api/admins", admins_controller::routes())
//! ```
//!
//! # 本文件用到的 Rust 概念
//!
//! - **构建器模式（Builder）**：`.route()` / `.nest()` / `.merge()` 都返回 `Self`，
//!   所以可以一路链式调用，最后得到一个完整 Router。
//! - **`Arc<AppState>` 与 `with_state`**：路由本身是「不持有数据」的描述，
//!   直到 `.with_state(state)` 才把状态绑定进去，得到最终可用的 Router。
//! - **`async fn healthz()`**：处理函数可以是普通异步函数；
//!   返回值只要实现了 `IntoResponse`（如 `Json<Value>`）就会被自动转成响应。
//! - **`json!` 宏**：直接写 JSON 字面量，得到 `serde_json::Value`。
//! - **`use` 路径写法**：这里大量使用全路径（`crate::controllers::auth::routes()`），
//!   避免顶部导入过多名字，读代码时也能一眼看出来自哪个模块。

use crate::AppState;

use axum::Router;
use std::sync::Arc;

/// 注册所有路由，返回完整的 Router
///
/// 最终路由结构：
///
/// ```text
/// /healthz            健康检查（JSON）
/// /api/auth/*         登录、退出
/// /api/admins         管理员 CRUD
/// /api/roles          角色
/// /api/articles       文章
/// /api/books          书籍
/// /api/columns        专栏
/// /api/comments       评论
/// /*（其余）           后台 HTML 页面（pages::routes）
/// /static/*           静态资源
/// /favicon.ico        站点图标
/// ```
///
/// # 调用方式
///
/// ```rust,no_run
/// let state = Arc::new(AppState { db, config });
/// let app = routes::register(state);
/// ```
pub fn register(state: Arc<AppState>) -> Router {
    // 先构造 /api 前缀下的所有业务路由
    // 说明:
    //   auth 模块内部路由是相对路径 ("/login")，所以用 nest("/auth") 加前缀;
    //   其余模块内部路由已自带前缀 ("/admins")，必须用 merge，
    //   否则会变成 /api/admins/admins 这种双前缀。
    let api = Router::new()
        // ============ 认证 (公开) ============
        .nest("/auth", crate::controllers::auth::routes())
        // ============ 管理员 ============
        .merge(crate::controllers::admins::routes())
        // ============ 角色 ============
        .merge(crate::controllers::roles::routes())
        // ============ 文章 ============
        .merge(crate::controllers::articles::routes())
        // ============ 书籍 ============
        .merge(crate::controllers::books::routes())
        // ============ 专栏 ============
        .merge(crate::controllers::columns::routes())
        // ============ 评论 ============
        .merge(crate::controllers::comments::routes());

    // 根路由: 健康检查 + API 路由 + HTML 页面 + 静态资源
    let app = Router::new()
        // 健康检查 endpoint (用于 Docker/监控)
        .route("/healthz", axum::routing::get(healthz))
        // API 路由 (返回 JSON)
        .nest("/api", api)
        // 后台页面路由 (返回 HTML, 未登录时 302 到 /login)
        .merge(crate::pages::routes())
        // 浏览器默认请求根路径 favicon.ico，直接映射到已有静态文件
        .route_service(
            "/favicon.ico",
            tower_http::services::ServeFile::new("static/favicon.ico"),
        )
        // 静态资源: /static/xxx -> 磁盘上的 static/xxx
        // 模板里的 <base href="{{base_url}}static/miminium/"> 依赖这个挂载
        .nest_service("/static", tower_http::services::ServeDir::new("static"))
        // 注入共享状态：此后每个 handler 都能通过 State 提取器拿到它
        .with_state(state);

    app
}

/// 健康检查 endpoint
///
/// 返回 HTTP 200 + JSON `{"status": "ok"}`，
/// 用于 Docker 容器健康检查、负载均衡器探活等场景。
///
/// 之所以单独提供而不是复用其它接口：
/// 它不查数据库、不做鉴权，只要进程活着就一定返回 200，
/// 这样才能准确反映「服务本身是否可用」。
async fn healthz() -> axum::Json<serde_json::Value> {
    axum::Json(serde_json::json!({
        "status": "ok",
        "service": "admin-iqbk"
    }))
}
