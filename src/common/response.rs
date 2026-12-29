//! 统一 HTTP 响应格式
//!
//! JSON 接口一律返回同一种结构，前端只要写一套解析逻辑。
//! 旧项目用的是手动拼装的 `response_json` 函数；
//! 这里改成「先定义结构体，再提供便捷构造函数」的 Rust 风格写法：
//! 结构体让字段类型在编译期就受到检查，序列化交给 serde 自动完成。
//!
//! # 响应格式
//!
//! ```json
//! // 成功响应
//! {
//!   "status": 200,
//!   "message": "成功",
//!   "data": { ... }
//! }
//!
//! // 列表响应 (带分页)
//! {
//!   "status": 200,
//!   "message": "成功",
//!   "data": {
//!     "items": [...],
//!     "total": 100,
//!     "page": 1,
//!     "per_page": 20,
//!     "total_pages": 5
//!   }
//! }
//! ```
//!
//! # 本文件用到的 Rust 概念
//!
//! - **泛型 `ApiResponse<T: Serialize>`**：`T` 是占位类型，实际用的时候才确定
//!   （`ApiResponse<Vec<Admin>>`、`ApiResponse<()>`…）。
//!   `T: Serialize` 是「trait 约束」：只有能被序列化的类型才能放进来，
//!   编译期就保证了 `Json(...)` 一定能工作。
//! - **`Option<T>` + `#[serde(skip_serializing_if = "...")]`**：错误响应没有
//!   `data` 时，整个字段从 JSON 里省略，而不是输出 `"data": null`。
//! - **`impl Into<String>` 参数**：既能传 `&str` 也能传 `String` 的省事写法，
//!   由编译器自动选择转换实现。
//! - **`impl<T> IntoResponse for ApiResponse<T>`**：实现 axum 的转换 trait 后，
//!   这个结构体可以直接 `return` 当响应，无需手动构造 `(StatusCode, Json)`。
//! - **`unwrap_or`**：把非法状态码兜底成 500，避免 `from_u16` 失败时 panic。

use axum::http::StatusCode;
use axum::response::IntoResponse;
use axum::Json;
use serde::Serialize;

/// 统一的 API 响应结构
///
/// # 类型参数
///
/// - `T`: `data` 字段的类型，可以是任何实现了 `Serialize` 的类型
///   （结构体、`Vec<T>`、`()`、甚至 `serde_json::Value`）
///
/// # 示例
///
/// ```rust
/// use serde::Serialize;
///
/// #[derive(Serialize)]
/// struct User { name: String }
///
/// // data 是单个对象
/// let resp = ApiResponse::success(User { name: "张三".into() });
///
/// // data 是数组
/// let resp = ApiResponse::success(vec![1, 2, 3]);
///
/// // data 是分页结构
/// let resp = ApiResponse::success(PagedData { items: vec![], total: 0, page: 1, per_page: 18, total_pages: 0 });
/// ```
#[derive(Debug, Serialize)]
pub struct ApiResponse<T: Serialize> {
    /// HTTP 状态码（200=成功, 400=参数错误, 404=未找到, 500=服务器错误）
    ///
    /// 用 `u16` 而不是 `StatusCode`，是为了序列化时直接输出数字，
    /// 前端不用解析枚举字符串。
    pub status: u16,

    /// 提示消息（"成功"、"用户名不存在" 等，可直接给用户看）
    pub message: String,

    /// 响应数据（成功时才有；错误响应里这个字段会被整个省略）
    #[serde(skip_serializing_if = "Option::is_none")]
    pub data: Option<T>,
}

impl<T: Serialize> ApiResponse<T> {
    // ---------------------------------------------------------------------
    // 构造函数
    // ---------------------------------------------------------------------

    /// 构造成功响应（status=200，默认消息 "成功"）
    pub fn success(data: T) -> Self {
        Self {
            status: 200,
            message: "成功".to_string(),
            data: Some(data),
        }
    }

    /// 构造成功响应（带自定义消息，如 "保存成功"）
    pub fn success_msg(data: T, message: impl Into<String>) -> Self {
        Self {
            status: 200,
            message: message.into(),
            data: Some(data),
        }
    }

    /// 构造错误响应
    ///
    /// 注意返回类型是 `ApiResponse<()>` 而不是 `ApiResponse<T>`：
    /// 错误场景没有数据，用 `()`（空类型）表达最贴切。
    pub fn error(status: u16, message: impl Into<String>) -> ApiResponse<()> {
        ApiResponse {
            status,
            message: message.into(),
            data: None,
        }
    }
}

// =============================================================================
// 便捷函数
// -----------------------------------------------------------------------------
// 在 handler 里可以直接写 success(data) 而不是 ApiResponse::success(data)

/// 快速构造成功响应（HTTP 200）
pub fn success<T: Serialize>(data: T) -> ApiResponse<T> {
    ApiResponse::success(data)
}

/// 快速构造参数错误响应（HTTP 400）
pub fn error(message: impl Into<String>) -> ApiResponse<()> {
    ApiResponse {
        status: 400,
        message: message.into(),
        data: None,
    }
}

/// 快速构造未找到响应（HTTP 404）
pub fn not_found(message: impl Into<String>) -> ApiResponse<()> {
    ApiResponse {
        status: 404,
        message: message.into(),
        data: None,
    }
}

// =============================================================================
// IntoResponse 实现
// -----------------------------------------------------------------------------
// 让 ApiResponse<T> 可以直接作为 axum handler 的返回值

impl<T: Serialize> IntoResponse for ApiResponse<T> {
    fn into_response(self) -> axum::response::Response {
        // 把结构体里的 status 字段转成真正的 HTTP 状态码。
        // from_u16 只接受 100..=599，非法值兜底成 500，保证一定有响应可发。
        let status = StatusCode::from_u16(self.status).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR);

        // 把 status/error 之外的字段（message、data）作为 JSON 体。
        // 注意 self 的 status 字段也会被一起序列化进 body（前端习惯这种做法）。
        (status, Json(self)).into_response()
    }
}

// =============================================================================
// 分页数据包装
// -----------------------------------------------------------------------------

/// 分页列表的 `data` 结构
///
/// 列表接口统一把数据包成这个形状，前端就能复用同一套分页组件。
///
/// handler 可以这样使用:
/// ```rust,no_run
/// let resp = ApiResponse::success(PagedData {
///     items: admins,
///     total: total_count,
///     page: 1,
///     per_page: 18,
///     total_pages: ((total_count as f32) / 18.0).ceil() as u32,
/// });
/// ```
#[derive(Debug, Serialize)]
pub struct PagedData<T: Serialize> {
    /// 当前页的数据列表
    pub items: Vec<T>,

    /// 总条数
    pub total: i64,

    /// 当前页码
    pub page: u32,

    /// 每页条数
    pub per_page: u32,

    /// 总页数（前端也能算，但后端给出来更省事、口径也更统一）
    pub total_pages: u32,
}

impl<T: Serialize> PagedData<T> {
    /// 构造分页数据（总页数自动按 `ceil(total / per_page)` 计算）
    pub fn new(items: Vec<T>, total: i64, page: u32, per_page: u32) -> Self {
        // ceil(total / per_page)；没有数据时总页数为 0
        let total_pages = if total <= 0 {
            0
        } else {
            ((total as f64) / (per_page as f64)).ceil() as u32
        };

        Self {
            items,
            total,
            page,
            per_page,
            total_pages,
        }
    }
}
