//! admin-iqbk 后台管理系统入口点
//!
//! 本文件是整个应用的启动入口。运行 `cargo run` 时就会执行这里的 main 函数。
//!
//! 启动流程:
//! 1. 加载 .env 配置文件 (dotenvy)
//! 2. 初始化日志系统 (tracing-subscriber)
//! 3. 读取配置 (AppConfig)
//! 4. 初始化数据库连接 (SeaORM)
//! 5. 构建应用共享状态 (AppState)
//! 6. 注册所有路由和中间件
//! 7. 启动 HTTP 服务并监听端口
//! 8. 等待优雅关闭信号 (Ctrl+C)

use iqbk_admin_lib::*;

use std::net::SocketAddr;
use std::sync::Arc;

use axum::serve;
use tower_http::cors::CorsLayer;
use tower_http::trace::TraceLayer;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    // =========================================================================
    // 第 1 步: 加载 .env 文件
    // -------------------------------------------------------------------------
    // 必须放在初始化日志之前, 因为 tracing-subscriber 会在 init() 时
    // 读取 RUST_LOG 环境变量; 先加载 .env 才能让 .env 里的日志级别生效。
    // 读取不到 .env 不会报错 (此时只使用系统环境变量)。
    dotenvy::dotenv().ok();

    // =========================================================================
    // 第 2 步: 初始化日志系统
    // -------------------------------------------------------------------------
    // tracing-subscriber 是 tracing 生态里的日志输出器
    // 它会读取 RUST_LOG 环境变量来决定日志级别 (info, debug, warn, error, trace)
    tracing_subscriber::fmt()
        // 从环境变量读取日志级别 (默认 info)
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()),
        )
        // 在日志里显示时间戳
        .with_target(true)
        // 在日志里显示代码位置 (文件:行号)
        .with_file(true)
        .with_line_number(true)
        .init();

    tracing::info!("========== admin-iqbk 启动 ==========");

    // =========================================================================
    // 第 3 步: 读取配置
    // -------------------------------------------------------------------------
    // AppConfig::from_env() 会把环境变量读进强类型结构体。
    // 注意: DATABASE_URL 是必需项, 缺失时会 panic。
    let config = AppConfig::from_env();
    tracing::info!("配置加载完成: PORT={}, DATABASE_URL=******", config.port);

    // =========================================================================
    // 第 4 步: 初始化数据库
    // -------------------------------------------------------------------------
    // SeaORM 的 connect 返回一个连接池 (sqlx 的 PgPool)
    // 整个应用共享这个连接池，SeaORM 会自动管理连接的获取和释放
    let db = iqbk_admin_lib::db::connect(&config.database_url).await?;
    tracing::info!("数据库连接成功");

    // =========================================================================
    // 第 5 步: 构建应用状态
    // -------------------------------------------------------------------------
    // Arc<AppState> 让 axum 的所有 handler 都能安全地访问同一份状态
    let state = Arc::new(AppState {
        db,
        config: config.clone(),
    });

    // =========================================================================
    // 第 6 步: 构建路由 (带中间件)
    // -------------------------------------------------------------------------
    // 先注册所有路由，返回一个完整的 Router
    let app = routes::register(state.clone());

    // 再用 Tower 的 ServiceBuilder 包装中间件
    let app = app
        // TraceLayer: 记录每个请求的耗时、状态码等信息
        .layer(TraceLayer::new_for_http())
        // CorsLayer: 跨域资源共享 (如果前后端分离需要)
        .layer(CorsLayer::permissive());

    // =========================================================================
    // 第 7 步: 启动 HTTP 服务
    // -------------------------------------------------------------------------
    // 构造监听地址
    let addr: SocketAddr = format!("0.0.0.0:{}", config.port).parse()?;
    tracing::info!("服务监听地址: http://{}", addr);

    // 绑定端口
    let listener = tokio::net::TcpListener::bind(addr).await?;

    tracing::info!("✅ 服务启动成功，等待请求中... (Ctrl+C 退出)");

    // =========================================================================
    // 第 8 步: 启动服务并等待优雅关闭
    // -------------------------------------------------------------------------
    // serve() 直接接受 TcpListener, 内部会自动 accept 新连接
    // 用 with_graceful_shutdown 可以在 Ctrl+C 时优雅关闭 (处理完已有请求再退出)
    serve(listener, app)
        .with_graceful_shutdown(shutdown_signal())
        .await?;

    tracing::info!("========== admin-iqbk 已退出 ==========");
    Ok(())
}

/// 监听 Ctrl+C 信号，用于优雅关闭
///
/// 当用户按 Ctrl+C 时，这个 future 会完成，
/// serve 的 with_graceful_shutdown 就会开始优雅关闭流程。
async fn shutdown_signal() {
    // 监听 Ctrl+C
    tokio::signal::ctrl_c().await.expect("无法监听 Ctrl+C 信号");

    tracing::info!("收到关闭信号，正在优雅退出...");
}
