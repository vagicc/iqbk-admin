//! 路由注册模块
//!
//! 把所有 controller 定义的路由合并成一个完整的 Router。
//! 在 main.rs 里只调用 `routes::register(state)` 即可。
//!
//! # axum 路由特点
//!
//! 旧项目 warp 用 `.or()` 把 Filter 组合起来:
//! ```rust,no_run
//! warp::get().and(path("a")).or(warp::post().and(path("b")))
//! ```
//!
//! 新项目 axum 用 `Router::new().route().nest()` 更清晰:
//! ```rust,no_run
//! Router::new()
//!     .route("/a", get(handler))
//!     .route("/b", post(handler))
//! ```
//!
//! 用 `nest` 可以把一组路由挂在某个前缀下 (版本控制、模块分组等)
//! ```rust,no_run
//! Router::new()
//!     .nest("/api/auth", auth_controller::routes())
//!     .nest("/api/admins", admins_controller::routes())
//! ```

use crate::AppState;

use axum::Router;
use std::sync::Arc;

/// 注册所有路由，返回完整的 Router
///
/// 调用方式:
/// ```rust,no_run
/// let state = Arc::new(AppState { db, config });
/// let app = routes::register(state);
/// ```
pub fn register(state: Arc<AppState>) -> Router {
    // 先构造 /api 前缀下的所有业务路由
    // 说明:
    //   auth 模块内部路由是相对路径 ("/login"), 所以用 nest("/auth") 加前缀;
    //   其余模块内部路由已自带前缀 ("/admins"), 必须用 merge 否则会变成
    //   /api/admins/admins 这种双前缀。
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
        .merge(crate::controllers::columns::routes());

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
        // 注入共享状态
        .with_state(state);

    app
}

/// 健康检查 endpoint
///
/// 返回 HTTP 200 + JSON `{"status": "ok"}`
/// 用于 Docker 容器健康检查、负载均衡器探活等场景
async fn healthz() -> axum::Json<serde_json::Value> {
    axum::Json(serde_json::json!({
        "status": "ok",
        "service": "admin-iqbk"
    }))
}
