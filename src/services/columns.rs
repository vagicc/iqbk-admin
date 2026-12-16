//! 专栏服务

use crate::common::pager::PageParams;
use crate::common::response::PagedData;
use crate::common::utils::now;
use crate::entities::column::{Column as ColColumn, Entity as ColEntity, Model as ColModel};
use crate::error::{AppError, AppResult};

use sea_orm::sea_query::Expr;
use sea_orm::{
    ActiveModelTrait, ColumnTrait, EntityTrait, IntoActiveModel, ModelTrait, PaginatorTrait,
    QueryFilter, QueryOrder, QuerySelect, Select,
};
use serde::Deserialize;

pub struct ColumnService;

/// 构造专栏查询语句。
///
/// column.price 是 PostgreSQL `money` 类型，sqlx 无法直接解码为 BigDecimal，
/// 因此 SQL 层转换为 `price::numeric`，再以 `AS price` 对齐实体字段名。
fn base_query() -> Select<ColEntity> {
    ColEntity::find()
        .select_only()
        .columns([
            ColColumn::Id,
            ColColumn::Title,
            ColColumn::Subhead,
            ColColumn::SurfacePlot,
            ColColumn::Author,
            ColColumn::Excerpt,
            // price 单独处理
            ColColumn::Visit,
            ColColumn::Collect,
            ColColumn::Amount,
            ColColumn::Complete,
            ColColumn::SeoTitle,
            ColColumn::SeoKeywords,
            ColColumn::SeoDescription,
            ColColumn::CreateId,
            ColColumn::CreateTime,
        ])
        .expr_as(Expr::cust("price::numeric"), "price")
}

impl ColumnService {
    pub async fn list(
        db: &sea_orm::DatabaseConnection,
        params: &PageParams,
        filter: Option<ListFilter>,
    ) -> AppResult<PagedData<ColModel>> {
        let mut query = base_query();
        let mut count_query = ColEntity::find();

        if let Some(f) = filter {
            if let Some(title) = f.title.filter(|s| !s.is_empty()) {
                let like = format!("%{}%", title);
                query = query.filter(ColColumn::Title.like(&like));
                count_query = count_query.filter(ColColumn::Title.like(&like));
            }
            if let Some(subhead) = f.subhead.filter(|s| !s.is_empty()) {
                let like = format!("%{}%", subhead);
                query = query.filter(ColColumn::Subhead.like(&like));
                count_query = count_query.filter(ColColumn::Subhead.like(&like));
            }
            if let Some(author) = f.author.filter(|s| !s.is_empty()) {
                let like = format!("%{}%", author);
                query = query.filter(ColColumn::Author.like(&like));
                count_query = count_query.filter(ColColumn::Author.like(&like));
            }
        }

        let total = count_query.count(db).await? as i64;
        let items = query
            .order_by_desc(ColColumn::Id)
            .limit(params.limit())
            .offset(params.offset())
            .all(db)
            .await?;

        Ok(PagedData::new(items, total, params.page, params.per_page))
    }

    pub async fn find_by_id(
        db: &sea_orm::DatabaseConnection,
        id: i32,
    ) -> AppResult<Option<ColModel>> {
        Ok(base_query().filter(ColColumn::Id.eq(id)).one(db).await?)
    }

    pub async fn create(
        db: &sea_orm::DatabaseConnection,
        input: CreateColumnInput,
    ) -> AppResult<ColModel> {
        let model = ColModel {
            id: 0,
            title: input.title,
            subhead: input.subhead,
            surface_plot: input.surface_plot,
            author: input.author,
            excerpt: input.excerpt,
            price: input.price,
            visit: 0,
            collect: 0,
            amount: input.amount,
            complete: input.complete.unwrap_or(0),
            seo_title: input.seo_title,
            seo_keywords: input.seo_keywords,
            seo_description: input.seo_description,
            create_id: input.create_id,
            create_time: Some(now()),
        };

        // 主键必须为 NotSet，否则会显式插入 id=0
        let mut active = model.into_active_model();
        active.id = sea_orm::ActiveValue::NotSet;

        // 插入只返回主键，避免 RETURNING money 列导致解码失败
        let keys = ColEntity::insert(active)
            .exec_with_returning_keys(db)
            .await?;
        let pk = keys
            .first()
            .copied()
            .ok_or_else(|| AppError::Database(sea_orm::DbErr::RecordNotInserted))?;

        // 用带 price::numeric 的查询读回完整记录
        base_query()
            .filter(ColColumn::Id.eq(pk))
            .one(db)
            .await?
            .ok_or_else(|| AppError::NotFound(format!("专栏 ID={} 不存在", pk)))
    }

    pub async fn delete(db: &sea_orm::DatabaseConnection, id: i32) -> AppResult<u64> {
        let col = base_query()
            .filter(ColColumn::Id.eq(id))
            .one(db)
            .await?
            .ok_or_else(|| AppError::NotFound(format!("专栏 ID={} 不存在", id)))?;

        let result = col.delete(db).await?;
        Ok(result.rows_affected)
    }

    /// 更新专栏
    pub async fn update(
        db: &sea_orm::DatabaseConnection,
        id: i32,
        input: CreateColumnInput,
    ) -> AppResult<ColModel> {
        use sea_orm::Set;

        let col = base_query()
            .filter(ColColumn::Id.eq(id))
            .one(db)
            .await?
            .ok_or_else(|| AppError::NotFound(format!("专栏 ID={} 不存在", id)))?;

        let mut active = col.into_active_model();
        active.title = Set(input.title);
        active.subhead = Set(input.subhead);
        active.surface_plot = Set(input.surface_plot);
        active.author = Set(input.author);
        active.excerpt = Set(input.excerpt);
        active.price = Set(input.price);
        active.amount = Set(input.amount);
        active.complete = Set(input.complete.unwrap_or(0));
        active.seo_title = Set(input.seo_title);
        active.seo_keywords = Set(input.seo_keywords);
        active.seo_description = Set(input.seo_description);

        let updated = active.update(db).await?;

        // money 列更新后需要用 price::numeric 重新读取
        base_query()
            .filter(ColColumn::Id.eq(updated.id))
            .one(db)
            .await?
            .ok_or_else(|| AppError::NotFound(format!("专栏 ID={} 不存在", updated.id)))
    }

    /// 获取所有专栏的 id 和 title (用于文章编辑页的下拉框)
    pub async fn all_id_title(db: &sea_orm::DatabaseConnection) -> AppResult<Vec<(i32, String)>> {
        let cols = ColEntity::find()
            .select_only()
            .columns([ColColumn::Id, ColColumn::Title])
            .order_by_asc(ColColumn::Id)
            .all(db)
            .await?;
        Ok(cols.into_iter().map(|c| (c.id, c.title)).collect())
    }
}

#[derive(Debug, Deserialize)]
pub struct ListFilter {
    pub title: Option<String>,
    pub subhead: Option<String>,
    pub author: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct CreateColumnInput {
    pub title: String,
    pub subhead: String,
    pub surface_plot: Option<String>,
    pub author: Option<String>,
    pub excerpt: Option<String>,
    pub price: Option<bigdecimal::BigDecimal>,
    pub amount: Option<i32>,
    pub complete: Option<i32>,
    pub seo_title: Option<String>,
    pub seo_keywords: Option<String>,
    pub seo_description: Option<String>,
    pub create_id: Option<i32>,
}
