//! 文章服务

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

pub struct ArticleService;

impl ArticleService {
    /// 分页列表
    /// 支持可选的 title / category_id 过滤
    pub async fn list(
        db: &sea_orm::DatabaseConnection,
        params: &PageParams,
        filter: Option<ListFilter>,
    ) -> AppResult<PagedData<ArticleModel>> {
        let mut query = ArticleEntity::find();
        let mut count_query = ArticleEntity::find();

        if let Some(f) = filter {
            if let Some(title) = f.title.filter(|t| !t.is_empty()) {
                let like = format!("%{}%", title);
                query = query.filter(Column::Title.like(&like));
                count_query = count_query.filter(Column::Title.like(&like));
            }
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

    /// 根据 ID 查找 (含正文)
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

        Ok(Some((article, content)))
    }

    /// 新增文章 (同时写 article + article_content)
    pub async fn create(
        db: &sea_orm::DatabaseConnection,
        input: CreateArticleInput,
    ) -> AppResult<ArticleModel> {
        let article = ArticleModel {
            id: 0,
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
            visit: 0,
            collect: 0,
            share: 0,
            user_id: input.user_id,
            username: input.username,
            comment_count: 0,
            create: Some(crate::common::utils::unix_timestamp() as i64),
            last_time: Some(now()),
        };

        // 主键必须为 NotSet，否则会显式插入 id=0
        let mut active = article.into_active_model();
        active.id = sea_orm::ActiveValue::NotSet;

        let inserted = ArticleEntity::insert(active)
            .exec_with_returning(db)
            .await?;

        // 同时创建正文记录
        let content = ArticleContentModel {
            article_id: inserted.id,
            content: input.content,
            last_time: Some(now()),
        };
        let _ = ArticleContentEntity::insert(content.into_active_model())
            .exec(db)
            .await;

        Ok(inserted)
    }

    /// 删除文章 (同时删除正文)
    pub async fn delete(db: &sea_orm::DatabaseConnection, id: i32) -> AppResult<u64> {
        let article = ArticleEntity::find_by_id(id)
            .one(db)
            .await?
            .ok_or_else(|| AppError::NotFound(format!("文章 ID={} 不存在", id)))?;

        // 先删正文
        let _ = ArticleContentEntity::delete_by_id(id).exec(db).await;

        let result = article.delete(db).await?;
        Ok(result.rows_affected)
    }

    /// 更新文章 (同时更新正文)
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
                let mut active = c.into_active_model();
                active.content = Set(input.content);
                active.last_time = Set(Some(now()));
                active.update(db).await?;
            }
            None => {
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

#[derive(Debug, Deserialize)]
pub struct ListFilter {
    pub title: Option<String>,
    pub category_id: Option<i32>,
    pub columns_id: Option<i32>,
    pub available: Option<i16>,
}

#[derive(Debug, Deserialize)]
pub struct CreateArticleInput {
    pub title: String,
    pub cover: Option<String>,
    pub summary: Option<String>,
    pub seo_title: Option<String>,
    pub seo_keywords: Option<String>,
    pub seo_description: Option<String>,
    pub category_id: Option<i32>,
    pub category: Option<String>,
    pub columns_id: Option<i32>,
    pub available: Option<i16>,
    pub nav_id: Option<i32>,
    pub user_id: Option<i32>,
    pub username: Option<String>,
    pub content: String,
}

#[derive(Debug, Deserialize)]
pub struct UpdateArticleInput {
    pub title: String,
    pub cover: Option<String>,
    pub summary: Option<String>,
    pub seo_title: Option<String>,
    pub seo_keywords: Option<String>,
    pub seo_description: Option<String>,
    pub category_id: Option<i32>,
    pub category: Option<String>,
    pub columns_id: i32,
    pub available: Option<i16>,
    pub nav_id: Option<i32>,
    pub content: String,
}
