//! 专栏服务 —— 专栏的列表、详情与增删改
//!
//! 与 [`books`](super::books) 一样存在 `money` 列的坑：`column.price` 是
//! PostgreSQL `money`，sqlx 不能直接解码为 `BigDecimal`，所以统一用
//! [`base_query`] 在 SQL 层转成 `numeric` 再读。
//!
//! # 本文件用到的 Rust 概念
//!
//! - **`Column as ColColumn` 改名导入**：本文件自身的模块名/概念都叫 column，
//!   直接导入 `Column` 会混淆，所以把列枚举改名为 `ColColumn` 以示区分。
//! - **`Vec<(i32, String)>`**：用元组装「ID + 标题」，够用就不必额外定义结构体。
//! - **`into_iter().map(...).collect()`**：把 `Vec<Model>` 转成 `Vec<(i32, String)>`，
//!   注意 `into_iter` 会消耗原 Vec（移动所有权），`map` 只取需要的两个字段。
//! - **`input.complete.unwrap_or(0)`**：`complete` 列在数据库里 `NOT NULL`，
//!   所以前端没填时用 0 兜底，避免插入失败。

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

/// 专栏业务服务
pub struct ColumnService;

/// 构造专栏查询语句（所有读取专栏的地方都必须用它）
///
/// `column.price` 是 PostgreSQL `money` 类型，sqlx 无法直接解码为 BigDecimal，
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
            // price 单独处理，见下面的 expr_as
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
    /// 分页列表（支持标题 / 副标题 / 作者模糊搜索）
    pub async fn list(
        db: &sea_orm::DatabaseConnection,
        params: &PageParams,
        filter: Option<ListFilter>,
    ) -> AppResult<PagedData<ColModel>> {
        let mut query = base_query();
        let mut count_query = ColEntity::find();

        if let Some(f) = filter {
            // 标题模糊匹配
            if let Some(title) = f.title.filter(|s| !s.is_empty()) {
                let like = format!("%{}%", title);
                query = query.filter(ColColumn::Title.like(&like));
                count_query = count_query.filter(ColColumn::Title.like(&like));
            }
            // 副标题模糊匹配
            if let Some(subhead) = f.subhead.filter(|s| !s.is_empty()) {
                let like = format!("%{}%", subhead);
                query = query.filter(ColColumn::Subhead.like(&like));
                count_query = count_query.filter(ColColumn::Subhead.like(&like));
            }
            // 作者模糊匹配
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

    /// 按 ID 查找单个专栏（编辑页回填）
    pub async fn find_by_id(
        db: &sea_orm::DatabaseConnection,
        id: i32,
    ) -> AppResult<Option<ColModel>> {
        Ok(base_query().filter(ColColumn::Id.eq(id)).one(db).await?)
    }

    /// 新增专栏
    ///
    /// 与书籍一致：插入只取回主键，再用 [`base_query`] 读完整记录，
    /// 从而绕开 money 列的解码问题。
    pub async fn create(
        db: &sea_orm::DatabaseConnection,
        input: CreateColumnInput,
    ) -> AppResult<ColModel> {
        let model = ColModel {
            id: 0, // 占位，稍后改成 NotSet
            title: input.title,
            subhead: input.subhead,
            surface_plot: input.surface_plot,
            author: input.author,
            excerpt: input.excerpt,
            price: input.price,
            visit: 0,   // 新专栏浏览量为 0
            collect: 0, // 收藏数为 0
            amount: input.amount,
            complete: input.complete.unwrap_or(0), // NOT NULL 列，缺省按 0 处理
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

    /// 删除专栏（专栏下的文章不会被级联删除）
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
    ///
    /// 注意这里复用了 `CreateColumnInput` 作为入参（新增与编辑字段几乎相同），
    /// 更新后同样需要用 [`base_query`] 重新读取，才能拿到正确的 price。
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

    /// 获取所有专栏的 id 和 title（用于文章编辑页的专栏下拉框）
    ///
    /// 只 `select_only` 两列，避免把简介等大字段查出来；返回元组而不是完整 Model，
    /// 因为下拉框只需要「值 + 显示名」。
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

/// 专栏列表的过滤条件
#[derive(Debug, Deserialize)]
pub struct ListFilter {
    /// 标题关键字
    pub title: Option<String>,
    /// 副标题关键字
    pub subhead: Option<String>,
    /// 作者关键字
    pub author: Option<String>,
}

/// 新增 / 更新专栏的输入参数
#[derive(Debug, Deserialize)]
pub struct CreateColumnInput {
    /// 专栏标题
    pub title: String,
    /// 副标题
    pub subhead: String,
    /// 封面图
    pub surface_plot: Option<String>,
    /// 作者
    pub author: Option<String>,
    /// 专栏简介
    pub excerpt: Option<String>,
    /// 价格（money 列）
    pub price: Option<bigdecimal::BigDecimal>,
    /// 章节数量
    pub amount: Option<i32>,
    /// 完成度（0~100，缺省 0）
    pub complete: Option<i32>,
    /// SEO 标题
    pub seo_title: Option<String>,
    /// SEO 关键词
    pub seo_keywords: Option<String>,
    /// SEO 描述
    pub seo_description: Option<String>,
    /// 创建人 ID
    pub create_id: Option<i32>,
}
