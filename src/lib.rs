//! admin-iqbk 库入口
//!
//! 这里是整个应用的库入口点。main.rs 二进制文件会使用这里定义的模块。
//! 把主要逻辑放在库里，可以方便将来做测试（集成测试可以直接 use admin_iqbk_lib）。

// ===== 声明所有子模块 =====
// mod 关键字会让 Rust 去 src/ 目录下找同名文件或目录
// 例如：mod config 会加载 src/config.rs
pub mod common; // 通用工具函数 (response 构造、分页等)
pub mod config; // 配置加载 (.env 读取)
pub mod controllers; // 控制器层 (HTTP handler)
pub mod db; // 数据库连接初始化
pub mod entities; // SeaORM 实体定义 (对应数据库表)
pub mod error; // 错误类型定义
pub mod middleware; // 中间件 (认证、会话等)
pub mod pages; // 服务端渲染的 HTML 页面 (后台界面)
pub mod routes; // 路由注册
pub mod services; // 业务逻辑层 (CRUD 操作)
pub mod template; // Handlebars 模板渲染

// 从子模块中重新导出常用类型，方便外部使用
pub use config::AppConfig;
pub use db::Database;
pub use error::AppError;

use std::sync::Arc;

/// 应用共享状态
///
/// axum 通过 `State<Arc<AppState>>` 提取器把共享状态注入到 handler 中。
/// 这里放的是在整个应用生命周期内都不会变的东西：
/// - 数据库连接
/// - 应用配置
/// - 可能的缓存 (比如菜单缓存)
///
/// # 为什么用 Arc 包裹?
///
/// axum 的 handler 是并发执行的，多个 handler 会同时访问 AppState。
/// Arc (Atomically Reference Counted) 是线程安全的引用计数智能指针，
/// 让多个线程可以安全共享同一份数据，且自动管理内存。
///
/// 如果 AppState 内部的某个字段需要可变 (比如 HashMap 缓存)，
/// 那该字段需要用 Mutex 或 RwLock 包裹。
pub struct AppState {
    /// SeaORM 数据库连接池
    pub db: Database,

    /// 应用配置 (从 .env 读取)
    pub config: AppConfig,
    // 将来可以扩展:
    // pub cache: AppCache,  // Redis 或内存缓存
    // pub jwt_secret: String,
}

// axum 要求 State 实现 Clone,Send,Sync,'static
// 我们用 derive 自动实现
pub type SharedState = Arc<AppState>;
