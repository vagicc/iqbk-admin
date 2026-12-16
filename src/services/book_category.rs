//! 书籍分类服务 (book_category 表)

use crate::common::pager::PageParams;
use crate::common::response::PagedData;
use crate::common::utils::now;
use crate::entities::book_category::{Column, Entity as CategoryEntity, Model as CategoryModel};
use crate::error::{AppError, AppResult};

use sea_orm::{
    ActiveModelTrait, ColumnTrait, EntityTrait, IntoActiveModel, PaginatorTrait, QueryFilter,
    QueryOrder, QuerySelect, Set,
};

pub struct BookCategoryService;

impl BookCategoryService {
    /// 全部分类 (按 id 升序，用于书籍表单下拉框)
    pub async fn all(db: &sea_orm::DatabaseConnection) -> AppResult<Vec<CategoryModel>> {
        Ok(CategoryEntity::find()
            .order_by_asc(Column::Id)
            .all(db)
            .await?)
    }

    /// 分页列表
    pub async fn list(
        db: &sea_orm::DatabaseConnection,
        params: &PageParams,
        filter: BookCategoryListFilter,
    ) -> AppResult<PagedData<CategoryModel>> {
        let mut query = CategoryEntity::find();
        let mut count_query = CategoryEntity::find();
        if let Some(category) = filter.category.filter(|value| !value.is_empty()) {
            let like = format!("%{}%", category);
            query = query.filter(Column::Category.like(&like));
            count_query = count_query.filter(Column::Category.like(&like));
        }
        if let Some(show) = filter.show.filter(|value| (0..=1).contains(value)) {
            query = query.filter(Column::Show.eq(show == 1));
            count_query = count_query.filter(Column::Show.eq(show == 1));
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
    ) -> AppResult<Option<CategoryModel>> {
        Ok(CategoryEntity::find_by_id(id).one(db).await?)
    }

    pub async fn create(
        db: &sea_orm::DatabaseConnection,
        input: BookCategoryInput,
        admin_id: i32,
    ) -> AppResult<CategoryModel> {
        let model = CategoryModel {
            id: 0,
            category: input.category,
            seo_title: Some(input.seo_title),
            seo_keywords: Some(input.seo_keywords),
            seo_description: Some(input.seo_description),
            show: Some(input.show == 1),
            order_by: Some(input.order_by),
            modify_id: None,
            modify_time: None,
            create_id: Some(admin_id),
            create_time: Some(now()),
        };
        let mut active = model.into_active_model();
        active.id = sea_orm::ActiveValue::NotSet;
        Ok(CategoryEntity::insert(active)
            .exec_with_returning(db)
            .await?)
    }

    pub async fn update(
        db: &sea_orm::DatabaseConnection,
        id: i32,
        input: BookCategoryInput,
        admin_id: i32,
    ) -> AppResult<CategoryModel> {
        let category = CategoryEntity::find_by_id(id)
            .one(db)
            .await?
            .ok_or_else(|| AppError::NotFound(format!("书籍分类 ID={} 不存在", id)))?;
        let mut active = category.into_active_model();
        active.category = Set(input.category);
        active.seo_title = Set(Some(input.seo_title));
        active.seo_keywords = Set(Some(input.seo_keywords));
        active.seo_description = Set(Some(input.seo_description));
        active.show = Set(Some(input.show == 1));
        active.order_by = Set(Some(input.order_by));
        active.modify_id = Set(Some(admin_id));
        active.modify_time = Set(Some(now()));
        Ok(active.update(db).await?)
    }

    pub async fn delete(db: &sea_orm::DatabaseConnection, id: i32) -> AppResult<u64> {
        Ok(CategoryEntity::delete_by_id(id)
            .exec(db)
            .await?
            .rows_affected)
    }
}

pub struct BookCategoryListFilter {
    pub category: Option<String>,
    pub show: Option<i16>,
}

pub struct BookCategoryInput {
    pub category: String,
    pub order_by: i16,
    pub show: i16,
    pub seo_title: String,
    pub seo_keywords: String,
    pub seo_description: String,
}
