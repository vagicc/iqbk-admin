//! 书籍服务 —— 书籍的列表、详情与增删改
//!
//! 本文件最值得注意的是「`money` 类型怎么读」：PostgreSQL 的 `money` 列
//! 无法被 sqlx 直接解码成 `BigDecimal`，所以这里统一用一个专门的查询构造器
//! [`base_query`]，在 SQL 里把 `price` 转成 `numeric` 再映射回来。
//! 这是本项目里少见的「必须在 SQL 层绕路」的地方，读懂它对理解 ORM 的边界很有帮助。
//!
//! # 本文件用到的 Rust 概念
//!
//! - **`Select<BookEntity>` 作为返回值**：查询语句本身是普通 Rust 值，
//!   可以在函数间传来传去、逐步叠加条件（因此 `base_query()` 可以复用）。
//! - **`Expr::cust("price::numeric")`**：直接塞一段原生 SQL 表达式，
//!   配合 `expr_as(..., "price")` 让结果列名与实体字段对齐 —— ORM 提供的「逃生舱」。
//! - **`exec_with_returning_keys` / `exec_without_returning`**：
//!   插入/更新时可控制「要不要 RETURNING」；避开 money 列即可绕开解码失败。
//! - **`keys.first().copied()`**：`first()` 返回 `Option<&Value>`，
//!   `copied()` 把引用变成值拷贝，再 `ok_or_else` 转成 Result。
//! - **`filter(...)` 与 `Option::filter` 双重含义**：前面是 ORM 的「加 WHERE」，
//!   后面是 Option 的「不满足条件就当 None」，靠上下文区分。
//! - **`finish == 1` 的布尔转换**：前端用 1/2 表示「完结/连载」，
//!   数据库用 `bool`，所以这里做一次显式映射。

use crate::common::pager::PageParams;
use crate::common::response::PagedData;
use crate::common::utils::now;
use crate::entities::books::{Column, Entity as BookEntity, Model as BookModel};
use crate::error::{AppError, AppResult};

use sea_orm::sea_query::Expr;
use sea_orm::{
    ColumnTrait, EntityTrait, IntoActiveModel, ModelTrait, PaginatorTrait, QueryFilter, QueryOrder,
    QuerySelect, Select, Set,
};
use serde::Deserialize;

/// 书籍业务服务（无状态，方法均为关联函数）
pub struct BookService;

/// 构造书籍查询语句（所有读取书籍的地方都必须用它）
///
/// 为什么不能直接用 `BookEntity::find()`？
/// 因为 `books.price` 在数据库里是 PostgreSQL 的 `money` 类型，而 sqlx 没有实现
/// `money -> BigDecimal` 的解码，直接查询会报 "mismatched types"。
/// 这里在 SQL 层把 price 转成 numeric（`price::numeric`）再取，
/// 并用 `AS price` 让列名与实体字段保持一致（SeaORM 靠列名匹配字段）。
fn base_query() -> Select<BookEntity> {
    BookEntity::find()
        // select_only + columns：显式列出要查的列（避免 SELECT *）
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
        // 用原生表达式取 price，并把结果列别名设为 price
        .expr_as(Expr::cust("price::numeric"), "price")
}

impl BookService {
    /// 分页列表（支持书名/作者模糊搜索、分类、完结状态筛选）
    pub async fn list(
        db: &sea_orm::DatabaseConnection,
        params: &PageParams,
        filter: Option<ListFilter>,
    ) -> AppResult<PagedData<BookModel>> {
        // 数据查询用 base_query（含 price 转换），计数不需要
        let mut query = base_query();
        let mut count_query = BookEntity::find();

        if let Some(f) = filter {
            // 书名模糊匹配
            if let Some(name) = f.book_name.filter(|s| !s.is_empty()) {
                let like = format!("%{}%", name);
                query = query.filter(Column::Name.like(&like));
                count_query = count_query.filter(Column::Name.like(&like));
            }
            // 作者模糊匹配
            if let Some(author) = f.book_author.filter(|s| !s.is_empty()) {
                let like = format!("%{}%", author);
                query = query.filter(Column::Author.like(&like));
                count_query = count_query.filter(Column::Author.like(&like));
            }
            // 分类精确匹配（0 表示全部）
            if let Some(cid) = f.category_id.filter(|c| *c > 0) {
                query = query.filter(Column::CategoryId.eq(cid));
                count_query = count_query.filter(Column::CategoryId.eq(cid));
            }
            // 完结状态：前端用 0=全部 / 1=完结 / 2=连载，数据库是 bool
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

    /// 按 ID 查找单本书（编辑页回填用）
    pub async fn find_by_id(
        db: &sea_orm::DatabaseConnection,
        id: i32,
    ) -> AppResult<Option<BookModel>> {
        Ok(base_query().filter(Column::Id.eq(id)).one(db).await?)
    }

    /// 新增书籍
    ///
    /// 分两步走：先插入并只取回主键，再用 [`base_query`] 把完整记录读回来。
    /// 这样 `price`（money 列）永远不会进入 sqlx 的解码路径。
    pub async fn create(
        db: &sea_orm::DatabaseConnection,
        input: CreateBookInput,
    ) -> AppResult<BookModel> {
        let model = BookModel {
            id: 0, // 占位，稍后改成 NotSet
            name: input.name,
            author: input.author,
            publisher: input.publisher,
            front_cover: input.front_cover,
            price: input.price,
            category_id: input.category_id,
            category: input.category,
            description: input.description,
            finish: input.finish,
            collect: Some(0), // 新书收藏数为 0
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
            // first() 借用第一个元素，copied() 取得值本身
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

    /// 删除书籍（不级联删除章节，章节需要单独清理）
    pub async fn delete(db: &sea_orm::DatabaseConnection, id: i32) -> AppResult<u64> {
        let book = base_query()
            .filter(Column::Id.eq(id))
            .one(db)
            .await?
            .ok_or_else(|| AppError::NotFound(format!("书籍 ID={} 不存在", id)))?;

        let result = book.delete(db).await?;
        Ok(result.rows_affected)
    }

    /// 更新书籍（price 是 money 类型，更新后用 base_query 重新读取）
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

/// 更新书籍的输入参数
#[derive(Debug, Deserialize)]
pub struct UpdateBookInput {
    /// 书名
    pub name: String,
    /// 作者
    pub author: Option<String>,
    /// 出版社
    pub publisher: Option<String>,
    /// 封面图
    pub front_cover: Option<String>,
    /// 价格（`BigDecimal`，对应数据库 money 列）
    pub price: Option<bigdecimal::BigDecimal>,
    /// 分类 ID
    pub category_id: Option<i32>,
    /// 分类名（冗余）
    pub category: Option<String>,
    /// 简介
    pub description: Option<String>,
    /// 是否完结
    pub finish: Option<bool>,
    /// SEO 标题
    pub seo_title: Option<String>,
    /// SEO 关键词
    pub seo_keywords: Option<String>,
    /// SEO 描述
    pub seo_description: Option<String>,
}

/// 书籍列表的过滤条件
#[derive(Debug, Deserialize)]
pub struct ListFilter {
    /// 书名关键字
    pub book_name: Option<String>,
    /// 作者关键字
    pub book_author: Option<String>,
    /// 分类 ID
    pub category_id: Option<i32>,
    /// 完结状态: 0=全部, 1=完结, 2=连载
    pub finish: Option<i8>,
}

/// 新增书籍的输入参数
#[derive(Debug, Deserialize)]
pub struct CreateBookInput {
    /// 书名
    pub name: String,
    /// 作者
    pub author: Option<String>,
    /// 出版社
    pub publisher: Option<String>,
    /// 封面图
    pub front_cover: Option<String>,
    /// 价格
    pub price: Option<bigdecimal::BigDecimal>,
    /// 分类 ID
    pub category_id: Option<i32>,
    /// 分类名（冗余）
    pub category: Option<String>,
    /// 简介
    pub description: Option<String>,
    /// 是否完结
    pub finish: Option<bool>,
    /// SEO 标题
    pub seo_title: Option<String>,
    /// SEO 关键词
    pub seo_keywords: Option<String>,
    /// SEO 描述
    pub seo_description: Option<String>,
    /// 创建人 ID（写入审计字段）
    pub create_id: Option<i32>,
}
