//! 自定义错误类型模块
//!
//! 本模块定义了应用里所有可能出现的错误。
//! 使用 thiserror 派生宏让错误定义非常简洁。
//!
//! # 为什么需要自定义错误类型?
//!
//! Rust 标准库里错误类型很多 (`io::Error`, `sqlx::Error`, `serde_json::Error` 等)
//! 但它们各不相同。自定义错误类型有两个好处:
//!
//! 1. **统一**: 所有错误都能通过同一个类型表示，方便用 `?` 传播
//! 2. **语义化**: 调用方可以 match 不同的错误变体，给出精确的错误提示
//!
//! # axum 中的错误
//!
//! 要让 axum 自动把 AppError 转成 HTTP 响应，需要实现 IntoResponse。
//! axum 会在 handler 返回 Err(AppError) 时调用我们的 IntoResponse 实现。

use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};

use thiserror::Error;

/// 应用级别的错误枚举
///
/// 每种错误对应一种可能的失败情况。
/// #[error("...")] 宏会自动帮我们实现 std::fmt::Display。
#[derive(Debug, Error)]
pub enum AppError {
    /// 数据库错误 (来自 SeaORM 的 DbErr)
    /// #[from] 宏让 SeaORM 的 DbErr 能自动转换为 AppError::Database
    #[error("数据库错误: {0}")]
    Database(#[from] sea_orm::DbErr),

    /// 序列化/反序列化错误 (serde_json)
    #[error("JSON 错误: {0}")]
    Json(#[from] serde_json::Error),

    /// 表单解析错误
    #[error("表单解析失败: {0}")]
    Form(String),

    /// 未找到记录
    /// 比如请求的管理员 ID 不存在
    #[error("记录未找到: {0}")]
    NotFound(String),

    /// 业务逻辑校验失败
    /// 比如 "用户名不能为空"
    #[error("{0}")]
    Validation(String),

    /// 认证失败 (用户名密码错误)
    #[error("认证失败")]
    AuthFailed,

    /// 未登录 (session 过期或无效)
    #[error("未登录")]
    Unauthorized,

    /// 无权限访问
    #[error("无权限访问")]
    Forbidden,

    /// 内部错误 (不应该发生的情况)
    #[error("内部错误: {0}")]
    Internal(String),

    /// 页面跳转 (仅用于服务端渲染的页面路由)
    ///
    /// 例如: 未登录访问后台页面时, 返回 302 跳到 /login。
    /// JSON API 不用这个变体, 它们返回 401 状态码。
    #[error("跳转到: {0}")]
    Redirect(String),
}

// =============================================================================
// IntoResponse 实现
// -----------------------------------------------------------------------------
// axum 的 handler 如果返回 Result<T, AppError>，
// axum 会自动调用 AppError::into_response() 来生成 HTTP 响应。
// 这样我们就可以在 handler 里用 ? 操作符优雅地传播错误。

impl IntoResponse for AppError {
    fn into_response(self) -> Response {
        // 跳转是特殊的: 不返回 JSON, 而是 302 + Location 头
        if let AppError::Redirect(location) = &self {
            return axum::response::Redirect::to(location).into_response();
        }

        // 根据错误类型选择合适的 HTTP 状态码
        let (status, message) = match &self {
            AppError::Database(e) => {
                // 数据库错误一定要记录到日志, 否则响应体里只有笼统提示, 无法排查
                tracing::error!("数据库错误: {}", e);
                (StatusCode::INTERNAL_SERVER_ERROR, "数据库操作失败")
            }
            AppError::Json(e) => {
                tracing::warn!("JSON 解析错误: {}", e);
                (StatusCode::BAD_REQUEST, "JSON 格式错误")
            }
            AppError::Form(msg) => {
                tracing::warn!("表单错误: {}", msg);
                (StatusCode::BAD_REQUEST, msg.as_str())
            }
            AppError::NotFound(msg) => (StatusCode::NOT_FOUND, msg.as_str()),
            AppError::Validation(msg) => (StatusCode::BAD_REQUEST, msg.as_str()),
            AppError::AuthFailed => (StatusCode::UNAUTHORIZED, "用户名或密码错误"),
            AppError::Unauthorized => (StatusCode::UNAUTHORIZED, "请先登录"),
            AppError::Forbidden => (StatusCode::FORBIDDEN, "没有权限执行此操作"),
            AppError::Internal(msg) => {
                tracing::error!("内部错误: {}", msg);
                (StatusCode::INTERNAL_SERVER_ERROR, "服务器内部错误")
            }
            // 上面的 if let 已经提前返回 Redirect, 这里只是为了 match 穷尽
            AppError::Redirect(_) => (StatusCode::FOUND, ""),
        };

        // 构造 JSON 响应
        let body = serde_json::json!({
            "status": status.as_u16(),
            "error": message,
        });

        (status, axum::Json(body)).into_response()
    }
}

// =============================================================================
// 便捷的 Result 类型别名
// -----------------------------------------------------------------------------
// 在各处使用时可以直接写 AppResult<T> 而不是 Result<T, AppError>

/// 应用内统一的 Result 类型
pub type AppResult<T> = Result<T, AppError>;
