//! 操作日志服务（`record` 表）
//!
//! 后台「操作记录」页面的数据来源。本文件只提供「分页查询」一个能力，
//! 写日志由各业务处理函数在操作完成后自己插入（见 `pages` / `controllers`）。
//! 属于最薄的一层 service：只做查询拼装，不含业务规则。
//!
//! # 本文件用到的 Rust 概念
//!
//! - **无状态 Service 结构体**：`struct RecordService;` 只有类型没有字段，
//!   所有方法都是关联函数（第一个参数不是 `self`），不需要 `new()` 就能用。
//! - **`AppResult<T>` 与 `?`**：返回值统一包装成项目自定义的错误类型，
//!   数据库错误靠 `?` 自动 `From` 转换成 `AppError::Database`。
//! - **`as i64`**：SeaORM 的 `count()` 返回 `u64`，而 [`PagedData`] 用 `i64`
//!   存总数，这里显式做数值转换。
//! - **`Order` 方向**：`order_by_desc` 生成 `ORDER BY record_time DESC`，
//!   保证最新的日志排在最前面。

use crate::common::pager::PageParams;
use crate::common::response::PagedData;
use crate::entities::record::{Column, Entity as RecordEntity, Model as RecordModel};
use crate::error::AppResult;

use sea_orm::{EntityTrait, PaginatorTrait, QueryOrder, QuerySelect};

/// 操作日志业务服务（无状态，方法均为关联函数）
pub struct RecordService;

impl RecordService {
    /// 分页查询操作日志，按操作时间倒序（最新的在前）
    ///
    /// 先 `count` 出总条数，再按 `LIMIT/OFFSET` 取当前页——这是
    /// Offset 分页的标准两步走；日志表只增不改，所以顺序用 `record_time`。
    ///
    /// # 参数
    ///
    /// - `db`: 数据库连接
    /// - `params`: 分页参数（页码、每页条数，由查询字符串解析而来）
    ///
    /// # 返回
    ///
    /// 带总数与总页数的 [`PagedData<RecordModel>`]，直接交给模板渲染。
    pub async fn list(
        db: &sea_orm::DatabaseConnection,
        params: &PageParams,
    ) -> AppResult<PagedData<RecordModel>> {
        // 第一步：总数（用于算总页数）
        let total = RecordEntity::find().count(db).await? as i64;
        // 第二步：当前页数据
        let items = RecordEntity::find()
            .order_by_desc(Column::RecordTime) // ORDER BY record_time DESC
            .limit(params.limit()) // LIMIT
            .offset(params.offset()) // OFFSET
            .all(db)
            .await?;
        Ok(PagedData::new(items, total, params.page, params.per_page))
    }
}
