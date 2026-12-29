//! 文章分类服务 —— 分类字典的查询与维护
//!
//! 提供「全量列表」（给下拉框用）和「分页列表」（给管理页用）两种读法，
//! 因为这两种场景对数据量和排序的要求完全不同。
//!
//! # 本文件用到的 Rust 概念
//!
//! - **`(0..=1).contains(value)`**：用区间判断代替 `value == 0 || value == 1`，
//!   闭包参数是 `&i16`，`contains` 接受引用，所以不用解引用。
//! - **`filter` vs `show` 字段名**：`filter.show` 是结构体字段，
//!   `Column::Show` 是数据库列枚举；两者同名但不是一回事，读代码时别混。
//! - **两个查询对象同步过滤**：同 `articles.rs`，`query` 与 `count_query`
//!   必须加相同条件，否则总数与数据不一致。
//! - **`exec_with_returning`**：插入后返回数据库里的完整行（含自增 ID 与默认值）。

use crate::common::pager::PageParams;
use crate::common::response::PagedData;
use crate::common::utils::now;
use crate::entities::article_category::{Column, Entity as CategoryEntity, Model as CategoryModel};
use crate::error::{AppError, AppResult};
use sea_orm::{
    ActiveModelTrait, ColumnTrait, EntityTrait, IntoActiveModel, PaginatorTrait, QueryFilter,
    QueryOrder, QuerySelect, Set,
};

/// 文章分类业务服务
pub struct ArticleCategoryService;

impl ArticleCategoryService {
    /// 取出全部分类（按 ID 升序）
    ///
    /// 用于「新增/编辑文章」页面的分类下拉框 —— 数据量小，不需要分页。
    pub async fn all(db: &sea_orm::DatabaseConnection) -> AppResult<Vec<CategoryModel>> {
        Ok(CategoryEntity::find()
            .order_by_asc(Column::Id)
            .all(db)
            .await?)
    }

    /// 分页列表（支持按分类名模糊搜索、按是否显示筛选）
    ///
    /// 注意分页列表按 ID **倒序**（新分类在前），而 [`Self::all`] 是正序，
    /// 这是为了让管理页看到最新的数据、下拉框保持稳定顺序。
    pub async fn list(
        db: &sea_orm::DatabaseConnection,
        params: &PageParams,
        filter: CategoryListFilter,
    ) -> AppResult<PagedData<CategoryModel>> {
        let mut query = CategoryEntity::find();
        let mut count_query = CategoryEntity::find();
        // 分类名模糊匹配（空串视为不过滤）
        if let Some(category) = filter.category.filter(|value| !value.is_empty()) {
            let like = format!("%{}%", category);
            query = query.filter(Column::Category.like(&like));
            count_query = count_query.filter(Column::Category.like(&like));
        }
        // 是否显示：只接受 0 / 1，其它值（含「全部」）不过滤
        if let Some(show) = filter.show.filter(|value| (0..=1).contains(value)) {
            query = query.filter(Column::Show.eq(show));
            count_query = count_query.filter(Column::Show.eq(show));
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

    /// 按 ID 查找单个分类（编辑页回填表单用）
    pub async fn find_by_id(
        db: &sea_orm::DatabaseConnection,
        id: i32,
    ) -> AppResult<Option<CategoryModel>> {
        Ok(CategoryEntity::find_by_id(id).one(db).await?)
    }

    /// 新增分类
    ///
    /// `admin_id` 用于填充审计字段 `create_id`（谁创建的）。
    pub async fn create(
        db: &sea_orm::DatabaseConnection,
        input: CategoryInput,
        admin_id: i32,
    ) -> AppResult<CategoryModel> {
        let model = CategoryModel {
            id: 0, // 占位，下面改成 NotSet 交给自增
            category: input.category,
            // 表单里的字符串字段统一包成 Some（数据库列可空，但表单总是有值）
            seo_title: Some(input.seo_title),
            seo_keywords: Some(input.seo_keywords),
            seo_description: Some(input.seo_description),
            show: input.show,
            order_by: Some(input.order_by),
            // 新增时还没有「修改人」
            modify_id: None,
            modify_time: None,
            create_id: Some(admin_id),
            create_time: Some(now()),
        };
        let mut active = model.into_active_model();
        // 关键：主键置为 NotSet，否则会显式插入 id=0
        active.id = sea_orm::ActiveValue::NotSet;
        Ok(CategoryEntity::insert(active)
            .exec_with_returning(db)
            .await?)
    }

    /// 更新分类（同时刷新 `modify_id` / `modify_time` 审计字段）
    pub async fn update(
        db: &sea_orm::DatabaseConnection,
        id: i32,
        input: CategoryInput,
        admin_id: i32,
    ) -> AppResult<CategoryModel> {
        let category = CategoryEntity::find_by_id(id)
            .one(db)
            .await?
            .ok_or_else(|| AppError::NotFound(format!("文章分类 ID={} 不存在", id)))?;
        let mut active = category.into_active_model();
        active.category = Set(input.category);
        active.seo_title = Set(Some(input.seo_title));
        active.seo_keywords = Set(Some(input.seo_keywords));
        active.seo_description = Set(Some(input.seo_description));
        active.show = Set(input.show);
        active.order_by = Set(Some(input.order_by));
        // 记录「谁在什么时候改的」
        active.modify_id = Set(Some(admin_id));
        active.modify_time = Set(Some(now()));
        Ok(active.update(db).await?)
    }

    /// 删除分类
    ///
    /// 直接按主键删，不先查是否存在（删不存在的 ID 返回 0 行，也算正常结果）。
    /// 注意：文章表里冗余存了分类名，删分类**不会**清理文章数据。
    pub async fn delete(db: &sea_orm::DatabaseConnection, id: i32) -> AppResult<u64> {
        Ok(CategoryEntity::delete_by_id(id)
            .exec(db)
            .await?
            .rows_affected)
    }
}

/// 分类列表的过滤条件
pub struct CategoryListFilter {
    /// 分类名关键字
    pub category: Option<String>,
    /// 是否显示（0/1）
    pub show: Option<i16>,
}

/// 新增 / 更新分类共用的输入参数
pub struct CategoryInput {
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
