//! 书籍服务

use crate::common::pager::PageParams;
use crate::common::response::PagedData;
use crate::common::utils::now;
use crate::entities::books::{Column, Entity as BookEntity, Model as BookModel};
use crate::error::{AppError, AppResult};

use sea_orm::sea_query::Expr;
use sea_orm::{
    ColumnTrait, EntityTrait, IntoActiveModel, ModelTrait, PaginatorTrait,
    QueryFilter, QueryOrder, QuerySelect, Select, Set,
};
use serde::Deserialize;

pub struct BookService;

/// 构造书籍查询语句。
///
/// 为什么不能直接用 `BookEntity::find()`？
/// 因为 books.price 在数据库里是 PostgreSQL 的 `money` 类型，而 sqlx 没有实现
/// `money -> BigDecimal` 的解码，直接查询会报 “mismatched types”。
/// 这里在 SQL 层把 price 转成 numeric（`price::numeric`）再取，
/// 并用 `AS price` 让列名与实体字段保持一致。
fn base_query() -> Select<BookEntity> {
    BookEntity::find()
        .select_only()
        .columns([
            Column::Id,
            Column::Name,
            Column::Author,
            Column::Publisher,
            Column::FrontCover,
            // price 单独处理，见下面的 expr_as
            Column::CategoryId,
            Column::Category,
            Column::Description,
            Column::Finish,
            Column::Collect,
            Column::SeoTitle,
            Column::SeoKeywords,
            Column::SeoDescription,
            Column::CreateId,
            Column::CreateTime,
        ])
        .expr_as(Expr::cust("price::numeric"), "price")
}

impl BookService {
    pub async fn list(
        db: &sea_orm::DatabaseConnection,
        params: &PageParams,
        filter: Option<ListFilter>,
    ) -> AppResult<PagedData<BookModel>> {
        let mut query = base_query();
        let mut count_query = BookEntity::find();

        if let Some(f) = filter {
            if let Some(name) = f.book_name.filter(|s| !s.is_empty()) {
                let like = format!("%{}%", name);
                query = query.filter(Column::Name.like(&like));
                count_query = count_query.filter(Column::Name.like(&like));
            }
            if let Some(author) = f.book_author.filter(|s| !s.is_empty()) {
                let like = format!("%{}%", author);
                query = query.filter(Column::Author.like(&like));
                count_query = count_query.filter(Column::Author.like(&like));
            }
            if let Some(cid) = f.category_id.filter(|c| *c > 0) {
                query = query.filter(Column::CategoryId.eq(cid));
                count_query = count_query.filter(Column::CategoryId.eq(cid));
            }
            if let Some(finish) = f.finish.filter(|f| *f > 0) {
                let val = finish == 1;
                query = query.filter(Column::Finish.eq(val));
                count_query = count_query.filter(Column::Finish.eq(val));
            }
        }

        let total = count_query.count(db).await? as i64;
        let items = query
            .order_by_desc(Column::Id)
            .limit(params.limit())
            .offset(params.offset())
            .all(db)
            .await?;

        Ok(PagedData::new(items, total, params.page, params.per_page))
    }

    pub async fn find_by_id(
        db: &sea_orm::DatabaseConnection,
        id: i32,
    ) -> AppResult<Option<BookModel>> {
        Ok(base_query().filter(Column::Id.eq(id)).one(db).await?)
    }

    pub async fn create(
        db: &sea_orm::DatabaseConnection,
        input: CreateBookInput,
    ) -> AppResult<BookModel> {
        let model = BookModel {
            id: 0,
            name: input.name,
            author: input.author,
            publisher: input.publisher,
            front_cover: input.front_cover,
            price: input.price,
            category_id: input.category_id,
            category: input.category,
            description: input.description,
            finish: input.finish,
            collect: Some(0),
            seo_title: input.seo_title,
            seo_keywords: input.seo_keywords,
            seo_description: input.seo_description,
            // comment_count: 0,
            create_id: input.create_id,
            create_time: Some(now()),
        };

        // 主键必须为 NotSet，否则会显式插入 id=0
        let mut active = model.into_active_model();
        active.id = sea_orm::ActiveValue::NotSet;

        // 插入时只 RETURNING 主键，避免返回 money 列导致解码失败
        let keys = BookEntity::insert(active)
            .exec_with_returning_keys(db)
            .await?;
        let pk = keys
            .first()
            .copied()
            .ok_or_else(|| AppError::Database(sea_orm::DbErr::RecordNotInserted))?;

        // 再用带 price::numeric 的查询把完整记录读回来
        base_query()
            .filter(Column::Id.eq(pk))
            .one(db)
            .await?
            .ok_or_else(|| AppError::NotFound(format!("书籍 ID={} 不存在", pk)))
    }

    pub async fn delete(db: &sea_orm::DatabaseConnection, id: i32) -> AppResult<u64> {
        let book = base_query()
            .filter(Column::Id.eq(id))
            .one(db)
            .await?
            .ok_or_else(|| AppError::NotFound(format!("书籍 ID={} 不存在", id)))?;

        let result = book.delete(db).await?;
        Ok(result.rows_affected)
    }

    /// 更新书籍 (price 是 money 类型，更新后用 base_query 重新读取)
    pub async fn update(
        db: &sea_orm::DatabaseConnection,
        id: i32,
        input: UpdateBookInput,
    ) -> AppResult<BookModel> {
        let book = base_query()
            .filter(Column::Id.eq(id))
            .one(db)
            .await?
            .ok_or_else(|| AppError::NotFound(format!("书籍 ID={} 不存在", id)))?;

        let mut active = book.into_active_model();
        active.name = Set(input.name);
        active.author = Set(input.author);
        active.publisher = Set(input.publisher);
        active.front_cover = Set(input.front_cover);
        active.price = Set(input.price);
        active.category_id = Set(input.category_id);
        active.category = Set(input.category);
        active.description = Set(input.description);
        active.finish = Set(input.finish);
        active.seo_title = Set(input.seo_title);
        active.seo_keywords = Set(input.seo_keywords);
        active.seo_description = Set(input.seo_description);

        // money 列不能出现在 UPDATE ... RETURNING 结果里：
        // sqlx 无法把 MONEY 解码为 BigDecimal（插入时同样用 exec_with_returning_keys 规避）。
        // 这里只执行更新不取回行，随后用带 price::numeric 的 base_query 重新读取。
        BookEntity::update(active)
            .exec_without_returning(db)
            .await?;

        base_query()
            .filter(Column::Id.eq(id))
            .one(db)
            .await?
            .ok_or_else(|| AppError::NotFound(format!("书籍 ID={} 不存在", id)))
    }
}

#[derive(Debug, Deserialize)]
pub struct UpdateBookInput {
    pub name: String,
    pub author: Option<String>,
    pub publisher: Option<String>,
    pub front_cover: Option<String>,
    pub price: Option<bigdecimal::BigDecimal>,
    pub category_id: Option<i32>,
    pub category: Option<String>,
    pub description: Option<String>,
    pub finish: Option<bool>,
    pub seo_title: Option<String>,
    pub seo_keywords: Option<String>,
    pub seo_description: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct ListFilter {
    pub book_name: Option<String>,
    pub book_author: Option<String>,
    pub category_id: Option<i32>,
    pub finish: Option<i8>,
}

#[derive(Debug, Deserialize)]
pub struct CreateBookInput {
    pub name: String,
    pub author: Option<String>,
    pub publisher: Option<String>,
    pub front_cover: Option<String>,
    pub price: Option<bigdecimal::BigDecimal>,
    pub category_id: Option<i32>,
    pub category: Option<String>,
    pub description: Option<String>,
    pub finish: Option<bool>,
    pub seo_title: Option<String>,
    pub seo_keywords: Option<String>,
    pub seo_description: Option<String>,
    pub create_id: Option<i32>,
}
