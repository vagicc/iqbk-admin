//! 应用配置加载模块
//!
//! 本模块负责从环境变量和 .env 文件中读取应用配置。
//! 所有配置集中在这里，方便统一管理。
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
/// 每个字段对应一个环境变量。
/// from_env() 会用 `std::env::var` 读取它们。
/// 如果环境变量不存在，会 panic（用 expect），因为关键配置缺失时程序无法启动。
#[derive(Debug, Clone)]
pub struct AppConfig {
    /// Web 服务监听端口 (默认 5813，与旧项目保持一致)
    pub port: u16,

    /// 数据库连接 URL
    /// 格式: postgres://用户名:密码@主机:端口/数据库名
    pub database_url: String,

    /// 网站基础 URL (用于 cookie 路径、分页链接等)
    /// 例如: //127.0.0.1:5813/
    pub base_url: String,

    /// Cookie/Session 名称
    pub session_name: String,

    /// 每页显示的数据条数 (分页用)
    pub per_page: u32,

    /// 日志级别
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
    /// 如果 DATABASE_URL 环境变量缺失，会 panic。
    pub fn from_env() -> Self {
        Self {
            port: env::var("PORT")
                .ok()
                .and_then(|p| p.parse().ok())
                .unwrap_or(5813),

            // DATABASE_URL 是必需的，如果没配置就 panic
            database_url: env::var("DATABASE_URL").expect(
                "DATABASE_URL 环境变量必须配置！格式: postgres://user:pass@host:port/dbname",
            ),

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
