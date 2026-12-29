//! 通用工具模块（基础设施层，不依赖业务）
//!
//! 这里放「谁都用得上、但又不属于某个业务表」的东西：
//! 分页参数与分页 HTML、统一 JSON 响应、随机串/时间/SHA1 等杂项函数。
//!
//! # 本文件用到的 Rust 概念
//!
//! - **`pub mod`**：声明子模块并对外公开。`pub mod pager;` 让外部可以写
//!   `crate::common::pager::PageParams`。
//! - **`pub use` 重导出**：把下层模块的代表性类型「提」到本模块路径下，
//!   调用方只需 `use crate::common::{PageInfo, ApiResponse}`，
//!   不必关心它们具体定义在哪个子模块 —— 这样日后挪动文件不会影响调用方。

pub mod pager; // 分页参数与分页 HTML 生成
pub mod response; // 统一 JSON 响应结构与便捷构造函数
pub mod utils; // 杂项工具（随机串、时间、SHA1 加密）

// 重新导出最常用的类型，方便外部使用
pub use pager::PageInfo;
pub use response::{error, success, ApiResponse};
