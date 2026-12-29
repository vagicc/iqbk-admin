//! 应用配置加载
//!
//! 所有「随环境变化」的参数（端口、数据库地址、cookie 名……）都集中在这里，
//! 由环境变量注入，代码里不写死，方便本地开发/测试/生产使用不同配置。
//!
//! # 配置从哪来?
//!
//! 1. `main.rs` 启动时先调用 `dotenvy::dotenv()` 把 `.env` 文件的内容
//!    读进「进程环境变量」；
//! 2. 本模块再用 `std::env::var` 把环境变量读成字符串；
//! 3. 需要数字类型的字段（如端口）再用 `str::parse` 转成 `u16`。
//!
//! # 本文件用到的 Rust 概念
//!
//! - **结构体 + `#[derive(Debug, Clone)]`**：`Debug` 让结构体能被 `{:?}` 打印，
//!   `Clone` 让结构体能 `.clone()`（main.rs 里需要复制一份配置进 AppState）。
//! - **`Option` 与 `Result` 的组合**：`env::var(...)` 返回 `Result`，
//!   `.ok()` 把它转成 `Option`（读不到就是 `None`，不关心具体错误），
//!   `.and_then(|p| p.parse().ok())` 再尝试解析数字，失败同样变成 `None`，
//!   最后 `unwrap_or(默认值)` 兜底。这一串是 Rust 里很典型的「链式处理失败」写法。
//! - **`impl` 块**：把与 `AppConfig` 关联的函数写在 `impl AppConfig { ... }` 里，
//!   这种没有 `self` 参数的函数叫「关联函数」，用 `AppConfig::from_env()` 调用。
//! - **`expect`**：`Result` 上的方法，遇到 `Err` 直接 panic 并打印消息，
//!   只适合「缺失就必须停机」的关键配置。
//!
//! # 典型用法
//!
//! ```rust,no_run
//! let config = AppConfig::from_env();
//! println!("监听端口: {}", config.port);
//! println!("数据库: {}", config.database_url);
//! ```

use std::env;

/// 应用配置结构体
///
/// 每个字段对应一个环境变量，`from_env()` 负责把它们读进来。
/// 因为程序启动后配置不再变化，字段全部是 `pub` 的普通值，访问没有任何开销。
#[derive(Debug, Clone)]
pub struct AppConfig {
    /// Web 服务监听端口（默认 5813，与旧项目保持一致）
    pub port: u16,

    /// 数据库连接 URL
    ///
    /// 格式: `postgres://用户名:密码@主机:端口/数据库名`
    pub database_url: String,

    /// 网站基础 URL（用于 cookie 路径、静态资源 `<base href>`、分页链接等）
    ///
    /// 例如: `//127.0.0.1:5813/`
    pub base_url: String,

    /// Cookie / Session 名称
    ///
    /// 浏览器里保存登录票据的 cookie key，改它等于让所有旧登录态失效。
    pub session_name: String,

    /// 每页显示的数据条数（分页默认值）
    pub per_page: u32,

    /// 日志级别（读给 tracing 使用，如 info / debug / sqlx=warn）
    pub rust_log: String,
}

impl AppConfig {
    /// 从环境变量构造配置
    ///
    /// # 环境变量列表
    ///
    /// | 变量名          | 必需 | 默认值   | 说明                    |
    /// |----------------|------|----------|-------------------------|
    /// | PORT           | 否   | 5813     | 服务监听端口             |
    /// | DATABASE_URL   | 是   | -        | PostgreSQL 连接字符串    |
    /// | BASE_URL       | 否   | //127.0.0.1:5813/ | 网站基础地址  |
    /// | SESSION_NAME   | 否   | xust_admin | Cookie 名称           |
    /// | PER_PAGE       | 否   | 18       | 分页默认每页条数         |
    /// | RUST_LOG       | 否   | Info     | 日志级别                |
    ///
    /// # Panics
    ///
    /// 如果 `DATABASE_URL` 环境变量缺失，会 panic
    /// （没有数据库地址，整个后台无法工作，早点失败比带着错误配置跑更好）。
    pub fn from_env() -> Self {
        Self {
            // 链式处理: Result -> Option -> 解析数字 -> 默认值
            port: env::var("PORT")
                .ok()
                .and_then(|p| p.parse().ok())
                .unwrap_or(5813),

            // DATABASE_URL 是必需的，缺失就 panic 并提示正确格式
            database_url: env::var("DATABASE_URL").expect(
                "DATABASE_URL 环境变量必须配置！格式: postgres://user:pass@host:port/dbname",
            ),

            // `unwrap_or_else(|_| ...)` 相比 `unwrap_or(...)` 的好处：
            // 默认值只在前者失败时才构造，避免无谓的字符串分配
            base_url: env::var("BASE_URL").unwrap_or_else(|_| "//127.0.0.1:5813/".to_string()),

            session_name: env::var("SESSION_NAME").unwrap_or_else(|_| "xust_admin".to_string()),

            per_page: env::var("PER_PAGE")
                .ok()
                .and_then(|p| p.parse().ok())
                .unwrap_or(18),

            rust_log: env::var("RUST_LOG").unwrap_or_else(|_| "Info".to_string()),
        }
    }
}
