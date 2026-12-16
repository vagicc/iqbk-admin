//! 通用工具模块入口
//!
//! 把公共工具函数集中在这里，其他模块可以 use crate::common::xxx 来使用。

pub mod pager; // 分页工具
pub mod response; // HTTP 响应构造
pub mod utils; // 杂项工具函数

// 重新导出最常用的类型，方便外部使用
pub use pager::PageInfo;
pub use response::{error, success, ApiResponse};
