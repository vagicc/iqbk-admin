//! 书籍章节服务 —— 章节列表、详情与增删改
//!
//! 章节同样是「主表 + 正文附表」结构（`book_chapters` + `book_chapters_content`），
//! 所以更新和删除都要成对处理两张表，逻辑结构与 [`articles`](super::articles) 类似。
//!
//! # 本文件用到的 Rust 概念
//!
//! - **`Option<(ChapterModel, Option<ChapterContentModel>)>`**：嵌套 `Option`，
//!   外层表示「章节是否存在」，内层表示「正文是否存在」。
//!   之所以比文章服务宽松，是因为「有章节没正文」在抓取/编辑流程中是常见状态。
//! - **`previous` / `next` 字段**：Rust 允许这种命名，但写 `active.next` 时
//!   容易误以为在调用迭代器方法 —— 它只是普通字段。
//! - **`publish == 1` 的显式转换**：前端 0/1/2 → 数据库 `bool`。
//! - **`match Option` 实现 upsert**：查到就改、没查到就插，避免「正文缺失」时保存失败。

use crate::common::pager::PageParams;
use crate::common::response::PagedData;
use crate::common::utils::now;
use crate::entities::book_chapters::{Column, Entity as ChapterEntity, Model as ChapterModel};
use crate::entities::book_chapters_content::{
    Entity as ChapterContentEntity, Model as ChapterContentModel,
};
use crate::error::{AppError, AppResult};
use sea_orm::{
    ActiveModelTrait, ColumnTrait, EntityTrait, IntoActiveModel, ModelTrait, PaginatorTrait,
    QueryFilter, QueryOrder, QuerySelect, Set,
};
use serde::Deserialize;

/// 书籍章节业务服务
pub struct BookChaptersService;

impl BookChaptersService {
    /// 取某本书的全部章节（章节编辑页左侧目录用，按 ID 升序即章节顺序）
    pub async fn get_by_book_id(
        db: &sea_orm::DatabaseConnection,
        book_id: i32,
    ) -> AppResult<Vec<ChapterModel>> {
        Ok(ChapterEntity::find()
            .filter(Column::BookId.eq(book_id))
            .order_by_asc(Column::Id)
            .all(db)
            .await?)
    }

    /// 分页列表（支持章节标题、书籍 ID、书名、作者、发布状态筛选）
    pub async fn list(
        db: &sea_orm::DatabaseConnection,
        params: &PageParams,
        filter: ChapterListFilter,
    ) -> AppResult<PagedData<ChapterModel>> {
        let mut query = ChapterEntity::find();
        let mut count_query = ChapterEntity::find();
        // 章节标题模糊匹配
        if let Some(title) = filter.title.filter(|value| !value.is_empty()) {
            let like = format!("%{}%", title);
            query = query.filter(Column::Title.like(&like));
            count_query = count_query.filter(Column::Title.like(&like));
        }
        // 按书籍 ID 精确筛选（0 表示全部）
        if let Some(book_id) = filter.book_id.filter(|value| *value > 0) {
            query = query.filter(Column::BookId.eq(book_id));
            count_query = count_query.filter(Column::BookId.eq(book_id));
        }
        // 书名模糊匹配（查冗余字段，省一次 join）
        if let Some(book_name) = filter.book_name.filter(|value| !value.is_empty()) {
            let like = format!("%{}%", book_name);
            query = query.filter(Column::BookName.like(&like));
            count_query = count_query.filter(Column::BookName.like(&like));
        }
        // 作者模糊匹配
        if let Some(author) = filter.book_author.filter(|value| !value.is_empty()) {
            let like = format!("%{}%", author);
            query = query.filter(Column::Author.like(&like));
            count_query = count_query.filter(Column::Author.like(&like));
        }
        // 发布状态：0=全部, 1=已发布, 2=未发布
        if let Some(publish) = filter.publish.filter(|value| *value > 0) {
            let published = publish == 1;
            query = query.filter(Column::Publish.eq(published));
            count_query = count_query.filter(Column::Publish.eq(published));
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

    /// 只取章节正文（阅读页按章节 ID 直接取内容）
    pub async fn find_content(
        db: &sea_orm::DatabaseConnection,
        chapter_id: i32,
    ) -> AppResult<Option<ChapterContentModel>> {
        Ok(ChapterContentEntity::find_by_id(chapter_id).one(db).await?)
    }

    /// 根据 ID 查找章节（含正文，正文可能不存在）
    ///
    /// 与文章不同，这里不建议把「缺正文」当作错误：抓取入库的章节常常
    /// 先只有标题，正文稍后补 —— 所以内层用 `Option` 而不是 `NotFound`。
    pub async fn find_with_content(
        db: &sea_orm::DatabaseConnection,
        id: i32,
    ) -> AppResult<Option<(ChapterModel, Option<ChapterContentModel>)>> {
        let chapter = ChapterEntity::find_by_id(id).one(db).await?;
        let chapter = match chapter {
            Some(c) => c,
            None => return Ok(None),
        };
        let content = ChapterContentEntity::find_by_id(id).one(db).await?;
        Ok(Some((chapter, content)))
    }

    /// 更新章节（同时 upsert 正文）
    pub async fn update(
        db: &sea_orm::DatabaseConnection,
        id: i32,
        input: UpdateChapterInput,
    ) -> AppResult<ChapterModel> {
        let chapter = ChapterEntity::find_by_id(id)
            .one(db)
            .await?
            .ok_or_else(|| AppError::NotFound(format!("章节 ID={} 不存在", id)))?;

        let mut active = chapter.into_active_model();
        active.title = Set(input.title);
        active.book_name = Set(input.book_name);
        active.author = Set(input.author);
        active.publish = Set(input.publish);
        active.seo_title = Set(input.seo_title);
        active.seo_keywords = Set(input.seo_keywords);
        active.seo_description = Set(input.seo_description);
        // 上一章 / 下一章指针，阅读页靠它翻页
        active.previous = Set(input.previous);
        active.next = Set(input.next);
        active.last_time = Set(Some(now()));

        let updated = active.update(db).await?;

        // 正文: 存在则更新，不存在则插入
        let content = ChapterContentEntity::find_by_id(id).one(db).await?;
        match content {
            Some(c) => {
                let mut active = c.into_active_model();
                active.content = Set(input.content);
                active.last_time = Set(Some(now()));
                active.update(db).await?;
            }
            None => {
                let new_content = ChapterContentModel {
                    chapter_id: id,
                    content: input.content,
                    last_time: Some(now()),
                };
                ChapterContentEntity::insert(new_content.into_active_model())
                    .exec(db)
                    .await?;
            }
        }

        Ok(updated)
    }

    /// 删除章节（同时删除正文）
    pub async fn delete(db: &sea_orm::DatabaseConnection, id: i32) -> AppResult<u64> {
        let chapter = ChapterEntity::find_by_id(id)
            .one(db)
            .await?
            .ok_or_else(|| AppError::NotFound(format!("章节 ID={} 不存在", id)))?;

        // 先删正文（正文不存在也不算错，故忽略结果）
        let _ = ChapterContentEntity::delete_by_id(id).exec(db).await;

        let result = chapter.delete(db).await?;
        Ok(result.rows_affected)
    }
}

/// 更新章节的输入参数
#[derive(Debug, Deserialize)]
pub struct UpdateChapterInput {
    /// 章节标题
    pub title: String,
    /// 书名（冗余字段，跟着章节一起维护）
    pub book_name: Option<String>,
    /// 作者（冗余字段）
    pub author: Option<String>,
    /// 是否发布
    pub publish: Option<bool>,
    /// SEO 标题
    pub seo_title: Option<String>,
    /// SEO 关键词
    pub seo_keywords: Option<String>,
    /// SEO 描述
    pub seo_description: Option<String>,
    /// 上一章 ID
    pub previous: Option<i32>,
    /// 下一章 ID
    pub next: Option<i32>,
    /// 章节正文（写入 `book_chapters_content`）
    pub content: String,
}

/// 章节列表的过滤条件
pub struct ChapterListFilter {
    /// 章节标题关键字
    pub title: Option<String>,
    /// 书籍 ID
    pub book_id: Option<i32>,
    /// 书名关键字
    pub book_name: Option<String>,
    /// 作者关键字
    pub book_author: Option<String>,
    /// 发布状态: 0=全部, 1=已发布, 2=未发布
    pub publish: Option<i8>,
}
