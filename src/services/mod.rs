//! 服务层（Services）模块入口
//!
//! 本层是「业务规则」的唯一归属地：controllers / pages 只负责收参数、
//! 拼响应，真正的数据库读写与业务判断都在这里。
//!
//! # 分层架构
//!
//! ```text
//! Controller / Page (HTTP handler, axum)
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
//! 1. **关注点分离**：handler 只关心 HTTP（提取参数、返回响应），
//!    业务规则集中在 Service，改业务不会波及路由代码；
//! 2. **可测试性**：Service 不依赖 HTTP，可以只给一个数据库连接就测试；
//! 3. **复用性**：同一个 Service 既能被 JSON API 调用，也能被 HTML 页面调用
//!    （本项目 `controllers` 和 `pages` 就是这样共用 services 的）。
//!
//! # Service 层的职责
//!
//! - 接收上层传来的参数（通常是 DTO 结构体）
//! - 调用 Entity 层做数据库操作
//! - 组装/转换数据（DTO ↔ Entity）
//! - 处理业务规则（密码加密、唯一性校验、权限判断等）
//! - 返回 `AppResult<T>`，由上层的 `?` 转成 HTTP 响应
//!
//! # 命名约定（看代码时会反复遇到）
//!
//! 每个模块都导出 `XxxService` 这种**空结构体**，方法全是关联函数：
//! `AdminService::find_by_id(&db, 1)`。因为所有状态都在参数里（`&db`），
//! 不需要创建实例，这样调用方也不用考虑「谁来持有 Service」的问题。
//!
//! # 与旧项目的对比
//!
//! 旧项目把数据库操作直接写在 models 里，handler 直接调 model 函数。
//! 新项目引入 service 层来隔离业务逻辑和数据访问。
//!
//! # 本文件用到的 Rust 概念
//!
//! - **`pub mod` / `pub use`**：声明子模块并重导出最常用的 Service，
//!   于是外部写 `use crate::services::AdminService` 即可。
//! - **模块可见性设计**：13 个业务模块全部 `pub`，但只有 4 个被重导出 ——
//!   这属于「暴露多少接口」的取舍，不是遗漏。

pub mod admins; // 管理员服务
pub mod article_category; // 文章分类服务
pub mod articles; // 文章服务
pub mod book_category; // 书籍分类服务
pub mod book_chapters; // 书籍章节服务
pub mod books; // 书籍服务
pub mod columns; // 专栏服务
pub mod comments; // 评论服务
pub mod menus; // 菜单服务（含左侧菜单树、权限判断）
pub mod record; // 操作日志服务
pub mod reptile_zhdc; // 中华典藏爬虫服务
pub mod rights; // 权限服务
pub mod roles; // 角色服务

// 重新导出最常用的 Service，避免调用方写长路径
pub use admins::AdminService;
pub use menus::MenuService;
pub use rights::RightsService;
pub use roles::RoleService;
