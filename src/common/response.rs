//! HTTP 响应构造工具
//!
//! 统一 API 返回格式。旧项目用的是手动拼装的 response_json 函数，
//! 这里用更 Rust 风格的方式：先定义响应结构体，再提供便捷函数。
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
//! # 为什么不直接返回数据?
//!
//! 统一的响应格式让前端更容易处理（所有接口返回相同结构）。
//! 也方便加上 `message` 字段来传递额外信息。

use axum::http::StatusCode;
use axum::response::IntoResponse;
use axum::Json;
use serde::Serialize;

/// 统一的 API 响应结构
///
/// # 类型参数
///
/// - `T`: data 字段的类型，可以是任何实现了 Serialize 的类型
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
    /// HTTP 状态码 (200=成功, 400=参数错误, 404=未找到, 500=服务器错误)
    pub status: u16,

    /// 提示消息 ("成功", "用户名不存在", "..." )
    pub message: String,

    /// 响应数据 (可能是 null)
    #[serde(skip_serializing_if = "Option::is_none")]
    pub data: Option<T>,
}

impl<T: Serialize> ApiResponse<T> {
    // ---------------------------------------------------------------------
    // 构造函数
    // ---------------------------------------------------------------------

    /// 构造成功响应 (status=200)
    pub fn success(data: T) -> Self {
        Self {
            status: 200,
            message: "成功".to_string(),
            data: Some(data),
        }
    }

    /// 构造成功响应 (带自定义消息)
    pub fn success_msg(data: T, message: impl Into<String>) -> Self {
        Self {
            status: 200,
            message: message.into(),
            data: Some(data),
        }
    }

    /// 构造错误响应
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
// 在 handler 里可以直接 success(data) 而不是 ApiResponse::success(data)

/// 快速构造成功响应
pub fn success<T: Serialize>(data: T) -> ApiResponse<T> {
    ApiResponse::success(data)
}

/// 快速构造错误响应 (HTTP 400)
pub fn error(message: impl Into<String>) -> ApiResponse<()> {
    ApiResponse {
        status: 400,
        message: message.into(),
        data: None,
    }
}

/// 快速构造未找到响应 (HTTP 404)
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
        // 把 status 字段转成 HTTP StatusCode
        let status = StatusCode::from_u16(self.status).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR);

        // 包装成 JSON 响应
        (status, Json(self)).into_response()
    }
}

// =============================================================================
// 分页数据包装
// -----------------------------------------------------------------------------

/// 分页列表的 data 结构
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

    /// 总页数 (前端可以自己算，但后端也给出来方便)
    pub total_pages: u32,
}

impl<T: Serialize> PagedData<T> {
    pub fn new(items: Vec<T>, total: i64, page: u32, per_page: u32) -> Self {
        // ceil(total / per_page)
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
