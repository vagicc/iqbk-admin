//! 书籍分类服务（`book_category` 表）
//!
//! 结构与 [`article_category`](super::article_category) 基本一致，
//! 唯一区别是本表的 `show` 列是真正的 `bool`，所以输入输出要做
//! `0/1`（前端习惯）↔ `bool`（数据库类型）的转换。
//!
//! # 本文件用到的 Rust 概念
//!
//! - **`input.show == 1`**：把前端的整数约定压成布尔值，
//!   用 `Some(...)` 再包一层表示「这一列有值」（数据库列可空）。
//! - **`(0..=1).contains(value)`**：闭包参数是 `&i16`，`contains` 也接受引用，
//!   所以不用写 `*value`。
//! - **两个查询对象**：`query` 取数据、`count_query` 取总数，
//!   因为 `count()` 会消耗查询值，二者必须各建一份并加相同条件。

use crate::common::pager::PageParams;
use crate::common::response::PagedData;
use crate::common::utils::now;
use crate::entities::book_category::{Column, Entity as CategoryEntity, Model as CategoryModel};
use crate::error::{AppError, AppResult};

use sea_orm::{
    ActiveModelTrait, ColumnTrait, EntityTrait, IntoActiveModel, PaginatorTrait, QueryFilter,
    QueryOrder, QuerySelect, Set,
};

/// 书籍分类业务服务
pub struct BookCategoryService;

impl BookCategoryService {
    /// 全部分类（按 id 升序，用于书籍表单下拉框）
    pub async fn all(db: &sea_orm::DatabaseConnection) -> AppResult<Vec<CategoryModel>> {
        Ok(CategoryEntity::find()
            .order_by_asc(Column::Id)
            .all(db)
            .await?)
    }

    /// 分页列表（按分类名模糊搜索 + 是否显示筛选）
    pub async fn list(
        db: &sea_orm::DatabaseConnection,
        params: &PageParams,
        filter: BookCategoryListFilter,
    ) -> AppResult<PagedData<CategoryModel>> {
        let mut query = CategoryEntity::find();
        let mut count_query = CategoryEntity::find();
        // 分类名模糊搜索（空串不过滤）
        if let Some(category) = filter.category.filter(|value| !value.is_empty()) {
            let like = format!("%{}%", category);
            query = query.filter(Column::Category.like(&like));
            count_query = count_query.filter(Column::Category.like(&like));
        }
        // 是否显示：只接受 0/1，转换成 bool 参与查询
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

    /// 按 ID 查找单个分类（编辑页回填）
    pub async fn find_by_id(
        db: &sea_orm::DatabaseConnection,
        id: i32,
    ) -> AppResult<Option<CategoryModel>> {
        Ok(CategoryEntity::find_by_id(id).one(db).await?)
    }

    /// 新增分类
    ///
    /// `admin_id` 写入审计字段 `create_id`。
    pub async fn create(
        db: &sea_orm::DatabaseConnection,
        input: BookCategoryInput,
        admin_id: i32,
    ) -> AppResult<CategoryModel> {
        let model = CategoryModel {
            id: 0, // 占位，稍后改成 NotSet 让数据库自增
            category: input.category,
            seo_title: Some(input.seo_title),
            seo_keywords: Some(input.seo_keywords),
            seo_description: Some(input.seo_description),
            // 前端 0/1 → 数据库 bool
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

    /// 更新分类（刷新修改人与修改时间）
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

    /// 删除分类（书籍表里冗余的分类名不会随之清理）
    pub async fn delete(db: &sea_orm::DatabaseConnection, id: i32) -> AppResult<u64> {
        Ok(CategoryEntity::delete_by_id(id)
            .exec(db)
            .await?
            .rows_affected)
    }
}

/// 书籍分类列表的过滤条件
pub struct BookCategoryListFilter {
    /// 分类名关键字
    pub category: Option<String>,
    /// 是否显示（0/1）
    pub show: Option<i16>,
}

/// 新增 / 更新分类共用的输入参数
pub struct BookCategoryInput {
    /// 分类名
    pub category: String,
    /// 排序值（越小越靠前）
    pub order_by: i16,
    /// 是否显示: 0=隐藏, 1=显示
    pub show: i16,
    /// SEO 标题
    pub seo_title: String,
    /// SEO 关键词
    pub seo_keywords: String,
    /// SEO 描述
    pub seo_description: String,
}
