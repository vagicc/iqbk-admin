//! 库入口 —— 把后台系统的全部逻辑组织成模块树
//!
//! 本项目同时产出两个 crate：
//! - 二进制 crate：`src/main.rs`（可执行程序）
//! - 库 crate：`src/lib.rs`（本文件，名字由 Cargo.toml 的 `[lib]` 指定为 `iqbk_admin_lib`）
//!
//! 把主要逻辑放在库里有两个好处：
//! 1. `main.rs` 只负责启动，代码更清爽；
//! 2. 集成测试 / 示例可以直接 `use iqbk_admin_lib::...`，不需要启动 HTTP 服务。
//!
//! # 各模块在架构中的位置
//!
//! ```text
//! main.rs                   启动入口（调用 routes::register）
//!   └── routes              路由表：URL → 处理函数
//!         ├── controllers   返回 JSON 的 HTTP 接口（/api/*）
//!         └── pages         返回 HTML 的页面（服务端渲染）
//!               ├── services     业务逻辑 + 数据库读写
//!               │     └── entities  SeaORM 实体（表结构映射）
//!               └── template     Handlebars 渲染
//! common / error / config / db / middleware  各层共用的基础设施
//! ```
//!
//! # 本文件用到的 Rust 概念
//!
//! - **`mod` 与模块系统**：`pub mod config;` 会让 Rust 去 `src/config.rs`
//!   或 `src/config/mod.rs` 找模块代码；`pub` 决定模块对外是否可见。
//! - **`pub use` 重导出**：把子模块里的类型「提到」当前模块路径下，
//!   外部写 `iqbk_admin_lib::AppConfig` 即可，不必写全 `config::AppConfig`。
//! - **结构体定义**：`pub struct AppState { ... }` 定义数据结构，
//!   字段前加 `pub` 才能被其它模块读写。
//! - **`Arc<T>` 类型别名**：`type SharedState = Arc<AppState>` 只是起别名，
//!   不产生新类型，纯粹为了可读性。

// ===== 声明所有子模块 =====
// mod 关键字会让 Rust 去 src/ 目录下找同名文件或目录
// 例如：mod config 会加载 src/config.rs
pub mod common; // 通用工具 (分页、响应包装、加密等)
pub mod config; // 配置加载 (.env 读取)
pub mod controllers; // 控制器层 (返回 JSON 的 HTTP handler)
pub mod db; // 数据库连接初始化
pub mod entities; // SeaORM 实体定义 (对应数据库表)
pub mod error; // 统一错误类型
pub mod middleware; // 中间件 (认证、会话)
pub mod pages; // 服务端渲染的 HTML 页面 (后台界面)
pub mod routes; // 路由注册
pub mod services; // 业务逻辑层 (CRUD 操作)
pub mod template; // Handlebars 模板渲染

// 从子模块中重新导出常用类型，方便外部使用（`pub use` = 转发出口）
pub use config::AppConfig;
pub use db::Database;
pub use error::AppError;

use std::sync::Arc;

/// 应用共享状态
///
/// axum 通过 `State<Arc<AppState>>` 提取器把共享状态注入到 handler 中：
/// handler 的参数写 `State(state): State<SharedState>`，框架就会自动传入。
/// 这里放的是整个应用生命周期内都不变的东西：
/// - 数据库连接池
/// - 应用配置
///
/// # 为什么用 Arc 包裹?
///
/// axum 的 handler 是并发执行的，同一时刻可能有成百上千个任务访问 AppState。
/// `Arc`（Atomically Reference Counted）是线程安全的引用计数智能指针：
/// 克隆它只增加计数、不复制数据，最后一个 Arc 被丢弃时才释放内存，
/// 于是多个任务可以安全地共享同一份状态。
///
/// 若 `AppState` 里将来要放「需要修改」的字段（比如 HashMap 缓存），
/// 该字段必须再用 `Mutex` / `RwLock` 包裹，因为 Rust 的共享引用 `&T` 默认不可变。
pub struct AppState {
    /// SeaORM 数据库连接池
    ///
    /// 连接池自身内部就是 `Send + Sync` 的，可以被多任务并发使用。
    pub db: Database,

    /// 应用配置（从 .env 读取）
    pub config: AppConfig,
    // 将来可以扩展（放开注释即可）:
    // pub cache: AppCache,  // Redis 或内存缓存
    // pub jwt_secret: String,
}

// axum 要求 State 实现 Clone + Send + Sync + 'static。
// AppState 的字段（DatabaseConnection、AppConfig）都满足这些约束，
// 所以 `Arc<AppState>` 天然满足，无需手写 unsafe impl。
pub type SharedState = Arc<AppState>;
