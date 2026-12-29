//! 文章服务 —— 文章的列表、详情、增删改
//!
//! 与其它服务最大的不同：文章由「两张表」组成（`article` 概要 + `article_content` 正文），
//! 所以这里的增删改都要**成对操作两张表**。这是「主表 + 大字段附表」设计的直接代价。
//!
//! # 本文件用到的 Rust 概念
//!
//! - **`Option<ListFilter>` 过滤参数**：`None` 表示「不筛选」，
//!   避免非要用一个「空过滤条件结构体」来表达同样含义。
//! - **`Option::filter`**：`f.title.filter(|t| !t.is_empty())` 的意思是
//!   「是 `Some` 且内容非空才保留」，比写 `if let Some(t) = f.title { if !t.is_empty() {...} }`
//!   更紧凑。注意闭包参数是 `&String`（借用），所以判断 `*c > 0` 时要解引用。
//! - **`query` 变量可被反复覆盖**：SeaORM 的查询构建器是「消耗 self 返回新 Self」，
//!   所以必须写 `query = query.filter(...)`；同时维护 `count_query`
//!   是因为 `count()` 会消耗查询对象。
//! - **`match Option` 的两种改法**：更新正文时「有则改、无则插」（upsert 手写版）。
//! - **`let _ = ...` 忽略返回值**：插入正文失败时不中断主流程（下文会说明原因）。
//! - **元组作为返回类型**：`Option<(ArticleModel, ArticleContentModel)>`
//!   一次返回两张表的行，调用方用解构 `let (a, c) = ...` 接收。
//! - **函数内 `use sea_orm::Set;`**：把导入限制在需要的函数里，减少顶部噪音。

use crate::common::pager::PageParams;
use crate::common::response::PagedData;
use crate::common::utils::now;
use crate::entities::article::{Column, Entity as ArticleEntity, Model as ArticleModel};
use crate::entities::article_content::{
    Entity as ArticleContentEntity, Model as ArticleContentModel,
};
use crate::error::{AppError, AppResult};

use sea_orm::{
    ActiveModelTrait, ColumnTrait, EntityTrait, IntoActiveModel, ModelTrait, PaginatorTrait,
    QueryFilter, QueryOrder, QuerySelect,
};
use serde::Deserialize;

/// 文章业务服务（无状态，方法均为关联函数）
pub struct ArticleService;

impl ArticleService {
    /// 分页列表
    ///
    /// 支持可选过滤：标题模糊匹配、分类、专栏、阅读权限。
    ///
    /// 注意 `count_query` 与 `query` 必须同步加同样的过滤条件，
    /// 否则「总数」和「当前页数据」的口径会不一致（分页条会算错）。
    pub async fn list(
        db: &sea_orm::DatabaseConnection,
        params: &PageParams,
        filter: Option<ListFilter>,
    ) -> AppResult<PagedData<ArticleModel>> {
        let mut query = ArticleEntity::find();
        let mut count_query = ArticleEntity::find();

        if let Some(f) = filter {
            // 标题过滤：空字符串视为「不过滤」
            if let Some(title) = f.title.filter(|t| !t.is_empty()) {
                // LIKE 模式：前后加 % 表示任意包含
                let like = format!("%{}%", title);
                query = query.filter(Column::Title.like(&like));
                count_query = count_query.filter(Column::Title.like(&like));
            }
            // 分类过滤：0 视为「不过滤」（前端下拉框的「全部」通常提交 0）
            if let Some(cid) = f.category_id.filter(|c| *c > 0) {
                query = query.filter(Column::CategoryId.eq(cid));
                count_query = count_query.filter(Column::CategoryId.eq(cid));
            }
            // 专栏筛选 (专栏列表的“此专栏文章”链接会带 columns_id)
            if let Some(col) = f.columns_id.filter(|c| *c > 0) {
                query = query.filter(Column::ColumnsId.eq(col));
                count_query = count_query.filter(Column::ColumnsId.eq(col));
            }
            // 阅读权限：0免费、1登录、2私密；3 是“阅读权限”占位值，不参与筛选
            if let Some(avail) = f.available.filter(|a| *a < 3) {
                query = query.filter(Column::Available.eq(avail));
                count_query = count_query.filter(Column::Available.eq(avail));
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

    /// 根据 ID 查找（同时取出正文）
    ///
    /// 先查主表：没有就直接 `Ok(None)`（文章不存在，这是正常结果）。
    /// 再查正文：主表存在但正文缺失属于**数据不一致**，所以返回 `NotFound` 错误，
    /// 让问题暴露出来而不是悄悄返回空内容。
    pub async fn find_with_content(
        db: &sea_orm::DatabaseConnection,
        id: i32,
    ) -> AppResult<Option<(ArticleModel, ArticleContentModel)>> {
        let article = ArticleEntity::find_by_id(id).one(db).await?;
        let article = match article {
            Some(a) => a,
            None => return Ok(None),
        };

        let content = ArticleContentEntity::find_by_id(id)
            .one(db)
            .await?
            .ok_or_else(|| AppError::NotFound(format!("文章正文 ID={} 不存在", id)))?;

        // 用元组把两张表的行一起返回
        Ok(Some((article, content)))
    }

    /// 新增文章（同时写 `article` + `article_content`）
    ///
    /// # 参数
    ///
    /// - `input.columns_id` 为 `None` 时用 0 兜底，因为 `article.columns_id`
    ///   这一列在数据库里是 `NOT NULL`（`unwrap_or(0)` 避免插入失败）。
    pub async fn create(
        db: &sea_orm::DatabaseConnection,
        input: CreateArticleInput,
    ) -> AppResult<ArticleModel> {
        let article = ArticleModel {
            id: 0, // 占位，稍后改成 NotSet 交给数据库自增
            title: input.title,
            cover: input.cover,
            summary: input.summary,
            seo_title: input.seo_title,
            seo_keywords: input.seo_keywords,
            seo_description: input.seo_description,
            category_id: input.category_id,
            category: input.category,
            columns_id: input.columns_id.unwrap_or(0),
            available: input.available,
            nav_id: input.nav_id,
            visit: 0,   // 新文章浏览量为 0
            collect: 0, // 收藏数为 0
            share: 0,   // 分享数为 0
            user_id: input.user_id,
            username: input.username,
            comment_count: 0, // 评论数为 0
            create: Some(crate::common::utils::unix_timestamp() as i64),
            last_time: Some(now()),
        };

        // 主键必须为 NotSet，否则会显式插入 id=0
        let mut active = article.into_active_model();
        active.id = sea_orm::ActiveValue::NotSet;

        let inserted = ArticleEntity::insert(active)
            .exec_with_returning(db)
            .await?;

        // 同时创建正文记录：article_id 用数据库生成的自增 ID
        let content = ArticleContentModel {
            article_id: inserted.id,
            content: input.content,
            last_time: Some(now()),
        };
        // `let _ = ...` 忽略结果：主表已插入成功，正文失败时不回滚
        // （这里没有事务；若需要强一致应改用 db.transaction）
        let _ = ArticleContentEntity::insert(content.into_active_model())
            .exec(db)
            .await;

        Ok(inserted)
    }

    /// 删除文章（同时删除正文）
    ///
    /// 先查主表确认存在（不存在返回 404），再删正文，最后删主表。
    /// 删除正文用 `delete_by_id` 直接按主键删，省一次查询。
    pub async fn delete(db: &sea_orm::DatabaseConnection, id: i32) -> AppResult<u64> {
        let article = ArticleEntity::find_by_id(id)
            .one(db)
            .await?
            .ok_or_else(|| AppError::NotFound(format!("文章 ID={} 不存在", id)))?;

        // 先删正文（忽略「正文本来就不存在」的情况）
        let _ = ArticleContentEntity::delete_by_id(id).exec(db).await;

        let result = article.delete(db).await?;
        Ok(result.rows_affected)
    }

    /// 更新文章（同时更新正文）
    ///
    /// 正文部分实现了一个「手写 upsert」：查到就 `update`，没查到就 `insert`。
    /// 这样即便历史数据缺正文，编辑保存后也能自动补齐。
    pub async fn update(
        db: &sea_orm::DatabaseConnection,
        id: i32,
        input: UpdateArticleInput,
    ) -> AppResult<ArticleModel> {
        use sea_orm::Set;

        let article = ArticleEntity::find_by_id(id)
            .one(db)
            .await?
            .ok_or_else(|| AppError::NotFound(format!("文章 ID={} 不存在", id)))?;

        let mut active = article.into_active_model();
        active.title = Set(input.title);
        active.cover = Set(input.cover);
        active.summary = Set(input.summary);
        active.seo_title = Set(input.seo_title);
        active.seo_keywords = Set(input.seo_keywords);
        active.seo_description = Set(input.seo_description);
        active.category_id = Set(input.category_id);
        active.category = Set(input.category);
        active.columns_id = Set(input.columns_id);
        active.available = Set(input.available);
        active.nav_id = Set(input.nav_id);
        active.last_time = Set(Some(now()));

        let updated = active.update(db).await?;

        // 更新正文 (存在则更新，不存在则插入)
        let content = ArticleContentEntity::find_by_id(id).one(db).await?;
        match content {
            Some(c) => {
                // 已有正文：只改内容与更新时间
                let mut active = c.into_active_model();
                active.content = Set(input.content);
                active.last_time = Set(Some(now()));
                active.update(db).await?;
            }
            None => {
                // 缺正文：用文章 ID 补插一条
                let new_content = ArticleContentModel {
                    article_id: id,
                    content: input.content,
                    last_time: Some(now()),
                };
                ArticleContentEntity::insert(new_content.into_active_model())
                    .exec(db)
                    .await?;
            }
        }

        Ok(updated)
    }
}

/// 列表过滤条件
///
/// 所有字段都是 `Option`：`None` 表示前端没传这个筛选条件。
#[derive(Debug, Deserialize)]
pub struct ListFilter {
    /// 标题关键字（模糊匹配）
    pub title: Option<String>,
    /// 分类 ID
    pub category_id: Option<i32>,
    /// 专栏 ID
    pub columns_id: Option<i32>,
    /// 阅读权限: 0=免费, 1=登录, 2=私密
    pub available: Option<i16>,
}

/// 新增文章的输入参数
#[derive(Debug, Deserialize)]
pub struct CreateArticleInput {
    /// 标题
    pub title: String,
    /// 封面图
    pub cover: Option<String>,
    /// 摘要
    pub summary: Option<String>,
    /// SEO 标题
    pub seo_title: Option<String>,
    /// SEO 关键词
    pub seo_keywords: Option<String>,
    /// SEO 描述
    pub seo_description: Option<String>,
    /// 分类 ID
    pub category_id: Option<i32>,
    /// 分类名（冗余）
    pub category: Option<String>,
    /// 所属专栏 ID（`None` 时落库为 0）
    pub columns_id: Option<i32>,
    /// 阅读权限
    pub available: Option<i16>,
    /// 导航 ID
    pub nav_id: Option<i32>,
    /// 作者 ID
    pub user_id: Option<i32>,
    /// 作者名
    pub username: Option<String>,
    /// 正文内容（写进 `article_content` 表）
    pub content: String,
}

/// 更新文章的输入参数
#[derive(Debug, Deserialize)]
pub struct UpdateArticleInput {
    /// 标题
    pub title: String,
    /// 封面图
    pub cover: Option<String>,
    /// 摘要
    pub summary: Option<String>,
    /// SEO 标题
    pub seo_title: Option<String>,
    /// SEO 关键词
    pub seo_keywords: Option<String>,
    /// SEO 描述
    pub seo_description: Option<String>,
    /// 分类 ID
    pub category_id: Option<i32>,
    /// 分类名（冗余）
    pub category: Option<String>,
    /// 所属专栏 ID（更新时是必填，因为库里该列 NOT NULL）
    pub columns_id: i32,
    /// 阅读权限
    pub available: Option<i16>,
    /// 导航 ID
    pub nav_id: Option<i32>,
    /// 正文内容
    pub content: String,
}
