//! 认证相关工具
//!
//! # RequireAuth 提取器
//!
//! 可以在 handler 里写 `session: RequireAuth` 来强制要求已登录用户。
//! 但实际上我们的 `Session` 提取器本身就要求登录, 所以这个类型只是个 alias。
//!
//! # 权限检查
//!
//! 这里提供一个辅助函数检查用户是否有权访问某个路径。
//! 可以在需要精确控制的 handler 里手动调用。

use crate::error::AppResult;
use crate::services::menus::MenuService;
use crate::AppState;

/// RequireAuth 别名 = middleware::Session
///
/// 因为 Session 的 FromRequestParts 实现本身就会检查登录，
/// 所以 RequireAuth 实际上就是 Session 的另一个名字。
/// 在 handler 里写哪个都行:
/// ```rust,no_run
/// async fn handler(session: RequireAuth) { ... }
/// async fn handler(session: Session) { ... }
/// ```
pub type RequireAuth = super::session::Session;

/// 检查当前 session 用户是否有权访问指定路径
///
/// 可以在 handler 里额外调用:
/// ```rust,no_run
/// auth::check_permission(&app_state, &session.admin.role.unwrap_or(0), "/admins/index").await?;
/// ```
pub async fn check_permission(state: &AppState, role_id: i32, path: &str) -> AppResult<bool> {
    MenuService::check_user_right(&state.db, role_id, path).await
}
