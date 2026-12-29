//! 应用入口 —— 二进制 crate 的 `main` 函数
//!
//! 运行 `cargo run` 时执行的就是这个文件里的 `main`。
//! 它负责「把零件组装起来」：读配置、连数据库、建状态、挂路由、起服务，
//! 具体的业务逻辑都放在库 crate（`src/lib.rs` 及其子模块）里。
//!
//! # 启动流程（8 步）
//!
//! 1. 加载 `.env` 文件（dotenvy）
//! 2. 初始化日志（tracing-subscriber）
//! 3. 读取配置（[`AppConfig`]）
//! 4. 建立数据库连接池（SeaORM）
//! 5. 构建应用共享状态（[`AppState`]）
//! 6. 注册路由与中间件
//! 7. 绑定端口、启动 HTTP 服务
//! 8. 等待 Ctrl+C，优雅关闭
//!
//! # 本文件用到的 Rust 概念
//!
//! - **`#[tokio::main]`**：属性宏，把 `async fn main` 展开成
//!   「创建 Tokio 运行时 → 在运行时里跑这个异步函数」，所以 `main` 里可以 `.await`。
//! - **`anyhow::Result<()>`**：错误处理。返回 `Ok(())` 表示正常结束；
//!   函数体里的 `?` 会把下层错误（如 `DbErr`、解析错误）自动转成 `anyhow::Error` 并提前返回。
//! - **`Arc<T>`**：原子引用计数智能指针，让多个异步任务共享同一份 `AppState`。
//! - **闭包与 `unwrap_or_else`**：`Result`/`Option` 上的「兜底」方法，
//!   只有前一步失败时才执行闭包里的代码。
//! - **`async fn`**：异步函数，返回一个需要被 `.await` 的 "Future"，
//!   这里用于「等待关闭信号」。
//!
//! [`AppConfig`]: iqbk_admin_lib::config::AppConfig
//! [`AppState`]: iqbk_admin_lib::AppState

use iqbk_admin_lib::*;

use std::net::SocketAddr;
use std::sync::Arc;

use axum::serve;
use tower_http::cors::CorsLayer;
use tower_http::trace::TraceLayer;

/// 程序入口
///
/// 这是整个后台系统的起点：完成初始化后进入 `serve` 的请求循环，
/// 直到收到 Ctrl+C 才返回。
///
/// # 返回值
///
/// 用 `anyhow::Result<()>` 而不是裸 `Result<_, Box<dyn Error>>`，
/// 好处是任何实现了 `std::error::Error` 的错误都能用 `?` 直接向上抛。
#[tokio::main]
async fn main() -> anyhow::Result<()> {
    // =========================================================================
    // 第 1 步: 加载 .env 文件
    // -------------------------------------------------------------------------
    // 必须放在初始化日志之前: tracing-subscriber 在 init() 时就会读取
    // RUST_LOG 环境变量，只有先加载 .env，.env 里配置的日志级别才会生效。
    //
    // `dotenvy::dotenv()` 返回 Result；找不到 .env 属于正常情况
    // （生产环境一般直接用真实的系统环境变量），所以用 `.ok()` 把它变成
    // `Option` 丢掉错误，避免用 `?` 让程序启动失败。
    dotenvy::dotenv().ok();

    // =========================================================================
    // 第 2 步: 初始化日志系统
    // -------------------------------------------------------------------------
    // tracing-subscriber 是 tracing 生态里的「日志输出器」，
    // 它的作用是收集 tracing::info!/debug! 等宏产生的日志并打印到终端。
    tracing_subscriber::fmt()
        // 日志级别从 RUST_LOG 环境变量读取（如 RUST_LOG=debug）。
        // try_from_default_env() 失败（没设置环境变量）时，用 unwrap_or_else
        // 兜底成 "info"：这里的 `|_| "info".into()` 是一个闭包，
        // 参数是被丢弃的错误，`.into()` 把 &str 转成 EnvFilter。
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()),
        )
        // 输出日志所属的模块路径（如 iqbk_admin_lib::db）
        .with_target(true)
        // 输出源码文件与行号，方便定位日志是在哪一行打印的
        .with_file(true)
        .with_line_number(true)
        // init() 是全局操作：整个进程只能初始化一次，重复调用会 panic
        .init();

    tracing::info!("========== admin-iqbk 启动 ==========");

    // =========================================================================
    // 第 3 步: 读取配置
    // -------------------------------------------------------------------------
    // AppConfig::from_env() 把散落在环境变量里的字符串读进一个强类型结构体，
    // 之后用 config.port 这类字段访问，编译期就能检查字段名有没有写错。
    // 注意: DATABASE_URL 是必需项，缺失时 from_env() 内部会 panic。
    let config = AppConfig::from_env();
    tracing::info!("配置加载完成: PORT={}, DATABASE_URL=******", config.port);

    // =========================================================================
    // 第 4 步: 初始化数据库
    // -------------------------------------------------------------------------
    // 返回的是 SeaORM 的连接池（底层是 sqlx 的 PgPool），
    // 整个应用共享它，取连接/还连接都由连接池自动完成。
    // 这里的 `?` 表示：连接失败就把错误抛给 main 的调用方（进程以非 0 码退出）。
    let db = iqbk_admin_lib::db::connect(&config.database_url).await?;
    tracing::info!("数据库连接成功");

    // =========================================================================
    // 第 5 步: 构建应用状态
    // -------------------------------------------------------------------------
    // AppState 里放的是「全局共享、只读」的数据（连接池 + 配置）。
    // 用 Arc 包一层，克隆 Arc 只是把引用计数 +1，不会复制里面的连接池，
    // 这样每个请求的处理函数都能拿到同一份状态且开销极小。
    let state = Arc::new(AppState {
        db,
        config: config.clone(),
    });
    // 说明: `config.clone()` 而不是移动 config，
    // 是因为后面第 7 步还要用 config.port，移动后就借不到了。

    // =========================================================================
    // 第 6 步: 构建路由 (带中间件)
    // -------------------------------------------------------------------------
    // 先把所有路由注册成一个完整的 Router（含 /api、页面路由、静态资源）
    let app = routes::register(state.clone());

    // 再用 Tower 的 Layer 机制给整个 Router 套上「洋葱式」的中间件：
    // 请求从外往里穿过每一层，响应再从里往外穿回去。
    let app = app
        // TraceLayer: 自动为每个请求打日志（方法、路径、耗时、状态码）
        .layer(TraceLayer::new_for_http())
        // CorsLayer: 跨域策略。permissive() 允许任意来源，
        // 因为本项目是纯服务端渲染 + 同源 AJAX；若前后端分离部署应改成白名单。
        .layer(CorsLayer::permissive());

    // =========================================================================
    // 第 7 步: 启动 HTTP 服务
    // -------------------------------------------------------------------------
    // 拼出 "0.0.0.0:端口" 再解析成 SocketAddr。
    // `0.0.0.0` 表示监听所有网卡（局域网内其它机器也能访问）。
    let addr: SocketAddr = format!("0.0.0.0:{}", config.port).parse()?;
    tracing::info!("服务监听地址: http://{}", addr);

    // 绑定端口。绑定失败（比如端口被占用）会通过 `?` 直接退出并报错。
    let listener = tokio::net::TcpListener::bind(addr).await?;

    tracing::info!("✅ 服务启动成功，等待请求中... (Ctrl+C 退出)");

    // =========================================================================
    // 第 8 步: 启动服务并等待优雅关闭
    // -------------------------------------------------------------------------
    // serve() 直接接受 TcpListener，内部循环 accept 新连接并交给 Router。
    // with_graceful_shutdown 传入一个 Future：它完成时服务停止接受新连接，
    // 但会等已建立的请求处理完再退出（避免用户看到「连接被重置」）。
    serve(listener, app)
        .with_graceful_shutdown(shutdown_signal())
        .await?;

    tracing::info!("========== admin-iqbk 已退出 ==========");
    Ok(())
}

/// 监听 Ctrl+C 信号，用于优雅关闭
///
/// 这是一个 `async fn`，但它返回的是 `()` 而不是 `Result<()>`：
/// 因为「拿到信号」这件事在本进程里不应该失败，真失败了也只会记日志。
///
/// 当用户按下 Ctrl+C，这个 Future 完成，
/// `with_graceful_shutdown` 便开始优雅关闭流程。
async fn shutdown_signal() {
    // ctrl_c() 返回 Result<(), io::Error>；
    // expect() 在 Err 时 panic 并打印给定消息，用于「理论上不可能失败」的场合。
    tokio::signal::ctrl_c().await.expect("无法监听 Ctrl+C 信号");

    tracing::info!("收到关闭信号，正在优雅退出...");
}
