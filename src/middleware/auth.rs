//! 认证辅助工具
//!
//! # RequireAuth 提取器
//!
//! 可以在 handler 参数里写 `session: RequireAuth` 来表示「此接口要求已登录」。
//! 实际上它就是 [`Session`] 的别名 —— 因为 `Session` 的 `FromRequestParts`
//! 实现本身就会校验登录态，拿不到合法会话就直接报错。
//!
//! # 权限检查
//!
//! 除了「登录校验」，某些接口还需要更细的权限判断（例如同一模块下的
//! 不同操作）。这时可以在 handler 里手动调用 [`check_permission`]。
//!
//! # 本文件用到的 Rust 概念
//!
//! - **`pub type` 类型别名**：`RequireAuth` 与 `Session` 是**同一个类型**，
//!   不产生新类型也没有运行开销，纯粹是「起个语义化名字」。
//! - **`&AppState` 借用参数**：函数只需要读状态，用不可变借用即可，
//!   不需要 `Arc` 的克隆，也不会转移所有权。
//! - **`async fn` + `AppResult<bool>`**：权限检查要查数据库所以是异步；
//!   返回 `bool` 而不是 `Err` 表示「拒绝」，让调用方自行决定报错还是跳转。

use crate::error::AppResult;
use crate::services::menus::MenuService;
use crate::AppState;

/// RequireAuth 别名 = [`Session`]
///
/// 因为 Session 的 `FromRequestParts` 实现本身就会检查登录，
/// 所以 RequireAuth 实际上就是 Session 的另一个名字。
/// 在 handler 里写哪个都行:
/// ```rust,no_run
/// async fn handler(session: RequireAuth) { ... }
/// async fn handler(session: Session) { ... }
/// ```
pub type RequireAuth = super::session::Session;

/// 检查当前 session 用户是否有权访问指定路径
///
/// 权限规则存在「权限表 + 角色」里，由 `MenuService::check_user_right` 负责查询。
/// 注意返回值语义：`Ok(false)` 表示「查到了，但没权限」，不是错误；
/// 只有数据库访问失败才会返回 `Err`。
///
/// # 参数
///
/// - `state`: 应用状态（这里只用到里面的数据库连接池）
/// - `role_id`: 当前用户的角色 ID
/// - `path`: 要检查的路径（两段式，如 `/admins/index`）
///
/// # 用法
///
/// ```rust,no_run
/// auth::check_permission(&app_state, &session.admin.role.unwrap_or(0), "/admins/index").await?;
/// ```
pub async fn check_permission(state: &AppState, role_id: i32, path: &str) -> AppResult<bool> {
    MenuService::check_user_right(&state.db, role_id, path).await
}
