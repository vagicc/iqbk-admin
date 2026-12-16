//! 服务层 (Services) 模块入口
//!
//! # 分层架构
//!
//! ```
//! Controller (HTTP handler, axum)
//!    ↓ 调用
//! Service (业务逻辑, 这里)
//!    ↓ 调用
//! Entity (数据库实体, SeaORM)
//!    ↓ 调用
//! Database (SeaORM 异步驱动)
//! ```
//!
//! # 为什么要有 Service 层?
//!
//! 1. **关注点分离**: Controller 只负责 HTTP 请求/响应，Service 负责业务逻辑
//! 2. **可测试性**: Service 可以脱离 HTTP 单独测试
//! 3. **复用性**: 同一个 Service 可以被不同的 Controller (HTTP, CLI, Job) 调用
//!
//! # Service 层的职责
//!
//! - 接收 controller 传来的参数
//! - 调用 Entity 层做数据库操作
//! - 组装/转换数据 (DTO ↔ Entity)
//! - 处理业务规则 (密码加密、权限校验等)
//! - 返回结果或错误
//!
//! # 与旧项目的对比
//!
//! 旧项目把数据库操作直接写在 models 里，handler 直接调 model 函数。
//! 新项目引入 service 层来隔离业务逻辑和数据访问。

pub mod admins; // 管理员服务
pub mod article_category; // 文章分类服务
pub mod articles; // 文章服务
pub mod book_category; // 书籍分类服务
pub mod book_chapters; // 书籍章节服务
pub mod books; // 书籍服务
pub mod columns; // 专栏服务
pub mod menus; // 菜单服务
pub mod record; // 操作日志服务
pub mod reptile_zhdc; // 中华典藏爬虫服务
pub mod rights; // 权限服务
pub mod roles; // 角色服务

// 重新导出最常用的函数/结构体
pub use admins::AdminService;
pub use menus::MenuService;
pub use rights::RightsService;
pub use roles::RoleService;
