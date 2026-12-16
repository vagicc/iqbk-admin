//! 书籍章节服务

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

pub struct BookChaptersService;

impl BookChaptersService {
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

    pub async fn list(
        db: &sea_orm::DatabaseConnection,
        params: &PageParams,
        filter: ChapterListFilter,
    ) -> AppResult<PagedData<ChapterModel>> {
        let mut query = ChapterEntity::find();
        let mut count_query = ChapterEntity::find();
        if let Some(title) = filter.title.filter(|value| !value.is_empty()) {
            let like = format!("%{}%", title);
            query = query.filter(Column::Title.like(&like));
            count_query = count_query.filter(Column::Title.like(&like));
        }
        if let Some(book_id) = filter.book_id.filter(|value| *value > 0) {
            query = query.filter(Column::BookId.eq(book_id));
            count_query = count_query.filter(Column::BookId.eq(book_id));
        }
        if let Some(book_name) = filter.book_name.filter(|value| !value.is_empty()) {
            let like = format!("%{}%", book_name);
            query = query.filter(Column::BookName.like(&like));
            count_query = count_query.filter(Column::BookName.like(&like));
        }
        if let Some(author) = filter.book_author.filter(|value| !value.is_empty()) {
            let like = format!("%{}%", author);
            query = query.filter(Column::Author.like(&like));
            count_query = count_query.filter(Column::Author.like(&like));
        }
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

    pub async fn find_content(
        db: &sea_orm::DatabaseConnection,
        chapter_id: i32,
    ) -> AppResult<Option<ChapterContentModel>> {
        Ok(ChapterContentEntity::find_by_id(chapter_id).one(db).await?)
    }

    /// 根据 ID 查找章节 (含正文，正文可能不存在)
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

    /// 更新章节 (同时 upsert 正文)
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

    /// 删除章节 (同时删除正文)
    pub async fn delete(db: &sea_orm::DatabaseConnection, id: i32) -> AppResult<u64> {
        let chapter = ChapterEntity::find_by_id(id)
            .one(db)
            .await?
            .ok_or_else(|| AppError::NotFound(format!("章节 ID={} 不存在", id)))?;

        // 先删正文
        let _ = ChapterContentEntity::delete_by_id(id).exec(db).await;

        let result = chapter.delete(db).await?;
        Ok(result.rows_affected)
    }
}

#[derive(Debug, Deserialize)]
pub struct UpdateChapterInput {
    pub title: String,
    pub book_name: Option<String>,
    pub author: Option<String>,
    pub publish: Option<bool>,
    pub seo_title: Option<String>,
    pub seo_keywords: Option<String>,
    pub seo_description: Option<String>,
    pub previous: Option<i32>,
    pub next: Option<i32>,
    pub content: String,
}

pub struct ChapterListFilter {
    pub title: Option<String>,
    pub book_id: Option<i32>,
    pub book_name: Option<String>,
    pub book_author: Option<String>,
    pub publish: Option<i8>,
}
