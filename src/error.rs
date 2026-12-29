//! 统一错误类型
//!
//! 本模块用 `thiserror` 定义应用里所有可能出现的错误，并提供
//! 「错误 → HTTP 响应」的转换，使得 handler 里可以直接用 `?` 传播错误。
//!
//! # 为什么需要自定义错误类型?
//!
//! Rust 标准库和各第三方库的错误类型互不相同（`io::Error`、`sqlx::Error`、
//! `serde_json::Error` …）。自定义一个枚举把它们的「语义」统一起来有两个好处:
//!
//! 1. **统一**：所有层都可以返回 `AppResult<T>`，`?` 能一路往上抛；
//! 2. **语义化**：调用方可以 `match` 具体变体，决定返回 404 还是 400。
//!
//! # 本文件用到的 Rust 概念
//!
//! - **`enum` 枚举**：Rust 的枚举每个变体可以携带不同的数据
//!   （`Database(DbErr)` 带一个错误值，`AuthFailed` 不带），
//!   这比「一个错误码 + 一个字符串」表达能力强得多。
//! - **`#[derive(Debug, Error)]`**：`Debug` 让错误能打印/参与日志；
//!   `Error` 是 thiserror 的派生宏，自动实现 `std::error::Error` 与 `Display`，
//!   `#[error("...")]` 里的字符串就是 `Display` 的输出模板。
//! - **`#[from]`**：thiserror 收到它后会生成 `From<DbErr> for AppError`，
//!   于是函数里写 `?` 就能把 `DbErr` 自动转成 `AppError::Database`。
//! - **`trait` 实现（`impl IntoResponse for AppError`）**：给自定义类型实现
//!   axum 的 trait，它就能直接作为 handler 的错误返回类型。
//! - **`match` 的模式匹配**：穷尽枚举所有变体，编译器会检查有没有漏掉分支。
//!
//! # axum 中的错误
//!
//! handler 返回 `Result<T, AppError>` 时，若结果是 `Err`，axum 会自动调用
//! 我们下面的 `into_response()`，把错误变成 HTTP 响应返回给浏览器。

use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};

use thiserror::Error;

/// 应用级别的错误枚举
///
/// 每种变体对应一类失败情况；`#[error("...")]` 决定它的 `Display` 文本。
/// `{0}` 表示「第一个字段的值」，用于把内部错误信息拼进提示语。
#[derive(Debug, Error)]
pub enum AppError {
    /// 数据库错误（由 SeaORM 的 `DbErr` 自动转换而来）
    ///
    /// `#[from]` 宏让 `?` 在遇到 `DbErr` 时自动构造出这个变体。
    #[error("数据库错误: {0}")]
    Database(#[from] sea_orm::DbErr),

    /// JSON 序列化 / 反序列化错误（serde_json）
    #[error("JSON 错误: {0}")]
    Json(#[from] serde_json::Error),

    /// 表单解析错误（如 multipart 字段缺失）
    #[error("表单解析失败: {0}")]
    Form(String),

    /// 未找到记录
    ///
    /// 例如请求的管理员 ID 不存在，会返回 HTTP 404。
    #[error("记录未找到: {0}")]
    NotFound(String),

    /// 业务逻辑校验失败
    ///
    /// 例如 "用户名不能为空"，会返回 HTTP 400 并把消息原样给前端。
    #[error("{0}")]
    Validation(String),

    /// 认证失败（用户名或密码错误）
    #[error("认证失败")]
    AuthFailed,

    /// 未登录（session 过期或无效）
    #[error("未登录")]
    Unauthorized,

    /// 已登录但无权限访问该资源
    #[error("无权限访问")]
    Forbidden,

    /// 内部错误（程序 bug 或不该发生的情况）
    ///
    /// 对外只显示「服务器内部错误」，细节写进日志，避免泄露实现信息。
    #[error("内部错误: {0}")]
    Internal(String),

    /// 页面跳转（仅用于服务端渲染的页面路由）
    ///
    /// 例如未登录访问后台页面时返回 302 跳到 `/login`。
    /// JSON API 不用这个变体，它们返回 401 状态码。
    #[error("跳转到: {0}")]
    Redirect(String),
}

// =============================================================================
// IntoResponse 实现
// -----------------------------------------------------------------------------
// axum 的 handler 返回 Result<T, AppError> 时，
// axum 会自动调用 AppError::into_response() 生成 HTTP 响应，
// 于是 handler 里只需 `?`，不必层层手写「错误 → 状态码」的转换。

impl IntoResponse for AppError {
    fn into_response(self) -> Response {
        // 跳转是特殊情况：不返回 JSON，而是 302 + Location 响应头。
        // 这里用 `if let` 模式匹配，只关心 Redirect 这一个变体；
        // 注意用 `&self` 借用，因为后面还要继续使用 self。
        if let AppError::Redirect(location) = &self {
            return axum::response::Redirect::to(location).into_response();
        }

        // 其余变体统一映射成「状态码 + 提示文案」。
        // match 的分支必须覆盖所有变体，漏写会编译报错（这是 Rust 的安全性保证）。
        let (status, message) = match &self {
            AppError::Database(e) => {
                // 数据库错误必须记日志：响应体里只给笼统提示，否则无法排查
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
            // 上面的 if let 已经提前返回 Redirect，这里只是为了 match 穷尽
            AppError::Redirect(_) => (StatusCode::FOUND, ""),
        };

        // 用 json! 宏构造响应体（无需先定义结构体）
        let body = serde_json::json!({
            "status": status.as_u16(),
            "error": message,
        });

        // 元组 (状态码, 响应体) 也实现了 IntoResponse，可直接转成 Response
        (status, axum::Json(body)).into_response()
    }
}

// =============================================================================
// 便捷的 Result 类型别名
// -----------------------------------------------------------------------------
// 各层代码统一写 AppResult<T>，比 Result<T, AppError> 简洁，也便于日后整体换错误类型。

/// 应用内统一的 `Result` 类型
///
/// 用法: `fn foo() -> AppResult<Vec<User>>`，函数体内可直接对 `AppError` 使用 `?`。
pub type AppResult<T> = Result<T, AppError>;
