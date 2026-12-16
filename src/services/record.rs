//! 操作日志服务 (record 表)

use crate::common::pager::PageParams;
use crate::common::response::PagedData;
use crate::entities::record::{Column, Entity as RecordEntity, Model as RecordModel};
use crate::error::AppResult;

use sea_orm::{EntityTrait, PaginatorTrait, QueryOrder, QuerySelect};

pub struct RecordService;

impl RecordService {
    /// 分页列表，按操作时间倒序
    pub async fn list(
        db: &sea_orm::DatabaseConnection,
        params: &PageParams,
    ) -> AppResult<PagedData<RecordModel>> {
        let total = RecordEntity::find().count(db).await? as i64;
        let items = RecordEntity::find()
            .order_by_desc(Column::RecordTime)
            .limit(params.limit())
            .offset(params.offset())
            .all(db)
            .await?;
        Ok(PagedData::new(items, total, params.page, params.per_page))
    }
}
