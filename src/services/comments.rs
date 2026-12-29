//! 评论业务服务
//!
//! `comments` 表按 `target_type` 分区（1=书籍，2=文章），**所有写操作都必须携带
//! `target_type`**，否则同一个 `id` 在两种业务里会产生歧义（复合主键）。
//!
//! 除常规 CRUD 外，本文件还有两个值得注意的点：
//!
//! 1. **状态机**：评论状态 0=待审 / 1=通过 / 2=拒绝 / 3=已删除（软删除）；
//!    状态在「已发布 ↔ 未发布」之间切换时，要同步维护目标对象与用户的冗余计数。
//! 2. **批量取标题**：后台列表要显示「这条评论评的是哪本书/哪篇文章」，
//!    这里用一次 `IN` 查询 + `HashMap` 回填，避免每条评论各查一次（N+1 问题）。
//!
//! # 本文件用到的 Rust 概念
//!
//! - **`Condition::any()`**：把多个条件用 OR 组合（内容含关键词 **或** 用户名含关键词），
//!   再整体作为 `WHERE` 的一部分 —— 比手拼 SQL 安全得多。
//! - **`(0..=3).contains(&status)`**：`status` 是 `i16`，这里要传引用 `&status`
//!   给 `contains`（与闭包里 `|v| ...` 收到 `&i16` 是同一原因）。
//! - **`HashMap<i32, String>`**：用「目标 ID → 标题」的映射给列表补标题，
//!   查表 O(1)，比遍历 Vec 快得多。
//! - **`Option::filter` + `if let`**：过滤条件的统一写法，`None` 即「不筛选」。
//! - **`Statement::from_sql_and_values`**：原生 SQL 加参数占位符（`$1`/`$2`），
//!   参数通过 `.into()` 转成 `Value`，既灵活又能防注入。
//! - **`FromQueryResult`**：把「自定义 SELECT 出来的列」映射到一个小结构体
//!   （[`TargetTitle`]），只声明需要的字段即可。
//! - **`#[derive(Default)]`**：让 `CommentListFilter` 可以 `default()` 构造空过滤条件。
//! - **两个 `order_by_desc`**：时间相同时再按 ID 倒序，保证排序稳定。

use crate::common::pager::PageParams;
use crate::common::response::PagedData;
use crate::entities::comments::{Column, Entity, Model};
use crate::entities::{article, books};
use crate::error::{AppError, AppResult};

use sea_orm::{
    sea_query::Condition, ActiveModelTrait, ColumnTrait, ConnectionTrait, DbBackend, EntityTrait,
    FromQueryResult, IntoActiveModel, PaginatorTrait, QueryFilter, QueryOrder, QuerySelect, Set,
    Statement,
};
use serde::Deserialize;
use std::collections::HashMap;

/// 评论业务服务（无状态，方法均为关联函数）
pub struct CommentService;

/// 评论列表的过滤条件（所有字段为 `None` 时表示「全部」）
#[derive(Debug, Default, Deserialize)]
pub struct CommentListFilter {
    /// 目标类型: 1=书籍, 2=文章
    pub target_type: Option<i16>,
    /// 目标对象 ID（书籍 ID 或文章 ID）
    pub target_id: Option<i64>,
    /// 状态: 0=待审核, 1=已通过, 2=已拒绝, 3=已删除
    pub status: Option<i16>,
    /// 关键字（同时匹配评论内容与评论者用户名）
    pub keyword: Option<String>,
}

impl CommentService {
    /// 分页列表（后台评论管理页）
    ///
    /// 排序规则：按创建时间倒序，同一时间的再按 ID 倒序 ——
    /// 这样分页翻页时顺序稳定，不会出现「同一条记录在两页都出现」。
    pub async fn list(
        db: &sea_orm::DatabaseConnection,
        params: &PageParams,
        filter: Option<CommentListFilter>,
    ) -> AppResult<PagedData<Model>> {
        let mut query = Entity::find();
        let mut count_query = Entity::find();

        if let Some(filter) = filter {
            // 只看合法的 target_type（1 或 2），其它值视为不过滤
            if let Some(target_type) = filter.target_type.filter(|v| *v == 1 || *v == 2) {
                query = query.filter(Column::TargetType.eq(target_type));
                count_query = count_query.filter(Column::TargetType.eq(target_type));
            }
            // 目标对象 ID（0 表示全部）
            if let Some(target_id) = filter.target_id.filter(|v| *v > 0) {
                query = query.filter(Column::TargetId.eq(target_id));
                count_query = count_query.filter(Column::TargetId.eq(target_id));
            }
            // 状态筛选（0..=3 之外的值忽略）
            if let Some(status) = filter.status.filter(|v| (0..=3).contains(v)) {
                query = query.filter(Column::Status.eq(status));
                count_query = count_query.filter(Column::Status.eq(status));
            }
            // 关键字：内容 OR 用户名 模糊匹配
            if let Some(keyword) = filter.keyword.filter(|v| !v.trim().is_empty()) {
                let pattern = format!("%{}%", keyword.trim());
                let condition = Condition::any()
                    .add(Column::Content.like(&pattern))
                    .add(Column::Username.like(&pattern));
                query = query.filter(condition);
                // 计数查询要单独再建一份条件（Condition 不能复用同一个值）
                count_query = count_query.filter(
                    Condition::any()
                        .add(Column::Content.like(&pattern))
                        .add(Column::Username.like(&pattern)),
                );
            }
        }

        let total = count_query.count(db).await? as i64;
        let items = query
            .order_by_desc(Column::CreateTime)
            .order_by_desc(Column::Id)
            .limit(params.limit())
            .offset(params.offset())
            .all(db)
            .await?;

        Ok(PagedData::new(items, total, params.page, params.per_page))
    }

    /// 按「目标类型 + ID」查找单条评论
    ///
    /// 复合主键的关键：**两个条件都要带**，否则可能命中另一种业务的同 ID 评论。
    pub async fn find(
        db: &sea_orm::DatabaseConnection,
        target_type: i16,
        id: i64,
    ) -> AppResult<Option<Model>> {
        Ok(Entity::find()
            .filter(Column::TargetType.eq(target_type))
            .filter(Column::Id.eq(id))
            .one(db)
            .await?)
    }

    /// 修改评论审核状态（审核通过 / 拒绝 / 软删除）
    ///
    /// # 参数
    ///
    /// - `status`: 0=待审核, 1=已通过, 2=已拒绝, 3=已删除
    ///
    /// # 副作用
    ///
    /// 状态在「已发布(1)」与「其它」之间切换时，会调用 [`adjust_counts`]
    /// 同步目标对象与用户的评论数，并维护楼层回复数。
    pub async fn set_status(
        db: &sea_orm::DatabaseConnection,
        target_type: i16,
        id: i64,
        status: i16,
    ) -> AppResult<Model> {
        // 只允许 0..=3 四个合法状态
        if !(0..=3).contains(&status) {
            return Err(AppError::Validation(
                "评论状态只能是 0、1、2 或 3".to_string(),
            ));
        }
        let comment = Self::find(db, target_type, id)
            .await?
            .ok_or_else(|| AppError::NotFound(format!("评论 ID={} 不存在", id)))?;
        // 先记住旧状态，用于判断「计数是否需要调整」
        let was_published = comment.status == 1;
        let mut active = comment.into_active_model();
        active.status = Set(status);
        // 删除的评论不应保留置顶标记
        if status == 3 {
            active.is_top = Set(false);
        }
        let updated = active.update(db).await?;
        // 状态跨越「已发布」边界才调整计数：
        // 1 -> 其它：-1；其它 -> 1：+1；这里用三元表达式算出 delta
        if was_published != (status == 1) {
            adjust_counts(db, &updated, if status == 1 { 1 } else { -1 }).await?;
        }
        Ok(updated)
    }

    /// 设置 / 取消置顶
    ///
    /// 业务约束：
    /// - 只能置顶顶层评论（楼中楼的回复 `root_id` 非空，不允许置顶）；
    /// - 只有审核通过的评论才能置顶（否则前台看不到）。
    pub async fn set_top(
        db: &sea_orm::DatabaseConnection,
        target_type: i16,
        id: i64,
        is_top: bool,
    ) -> AppResult<Model> {
        let comment = Self::find(db, target_type, id)
            .await?
            .ok_or_else(|| AppError::NotFound(format!("评论 ID={} 不存在", id)))?;
        if is_top && comment.root_id.is_some() {
            return Err(AppError::Validation("只能置顶顶层评论".to_string()));
        }
        if is_top && comment.status != 1 {
            return Err(AppError::Validation("只有已发布评论才能置顶".to_string()));
        }
        let mut active = comment.into_active_model();
        active.is_top = Set(is_top);
        Ok(active.update(db).await?)
    }

    /// 修改评论内容（后台编辑，不改变作者与时间）
    ///
    /// 校验：
    /// - 去掉首尾空白后不能为空；
    /// - 长度按**字符数**限制 1000（`chars().count()`，避免中文被当成多字节算超长）。
    pub async fn update_content(
        db: &sea_orm::DatabaseConnection,
        target_type: i16,
        id: i64,
        content: &str,
    ) -> AppResult<Model> {
        let content = content.trim();
        if content.is_empty() {
            return Err(AppError::Validation("评论内容不能为空".to_string()));
        }
        if content.chars().count() > 1000 {
            return Err(AppError::Validation("评论内容不能超过 1000 字".to_string()));
        }
        let comment = Self::find(db, target_type, id)
            .await?
            .ok_or_else(|| AppError::NotFound(format!("评论 ID={} 不存在", id)))?;
        let mut active = comment.into_active_model();
        active.content = Set(content.to_string());
        Ok(active.update(db).await?)
    }

    /// 删除评论 —— 实际是**软删除**（把状态置为 3）
    ///
    /// 保留行数据的好处：楼中楼里的其它回复不会因为父评论消失而失去上下文。
    pub async fn delete(
        db: &sea_orm::DatabaseConnection,
        target_type: i16,
        id: i64,
    ) -> AppResult<Model> {
        Self::set_status(db, target_type, id, 3).await
    }

    /// 批量读取评论目标的标题，用于后台列表展示。
    ///
    /// # 参数
    ///
    /// - `target_type`: 1=书籍, 2=文章
    /// - `ids`: 目标 ID 列表（来自当前页的评论）
    ///
    /// # 返回
    ///
    /// `HashMap<目标 ID, 标题>`；查不到的 ID 不在 Map 里，调用方用 `get()` 判断。
    ///
    /// 实现要点：用 `is_in(ids)` 一次取回所有标题（避免 N+1 查询），
    /// 书籍表的标题列叫 `name`，所以用 `column_as(..., "title")` 统一别名，
    /// 这样两种目标都能映射到同一个 [`TargetTitle`] 结构体。
    pub async fn target_titles(
        db: &sea_orm::DatabaseConnection,
        target_type: i16,
        ids: &[i32],
    ) -> AppResult<HashMap<i32, String>> {
        // 提前返回：没有 ID 就不必查库（也避免生成空的 IN ()）
        if ids.is_empty() {
            return Ok(HashMap::new());
        }
        let ids = ids.to_vec();
        let rows: Vec<TargetTitle> = match target_type {
            1 => {
                books::Entity::find()
                    .select_only()
                    .column(books::Column::Id)
                    // 书名在 books 表里叫 name，别名成 title 以复用同一个结构体
                    .column_as(books::Column::Name, "title")
                    .filter(books::Column::Id.is_in(ids))
                    .into_model::<TargetTitle>()
                    .all(db)
                    .await?
            }
            2 => {
                article::Entity::find()
                    .select_only()
                    .column(article::Column::Id)
                    .column(article::Column::Title)
                    .filter(article::Column::Id.is_in(ids))
                    .into_model::<TargetTitle>()
                    .all(db)
                    .await?
            }
            // 未知类型返回空列表（不报错，让页面照常渲染）
            _ => Vec::new(),
        };
        Ok(rows.into_iter().map(|row| (row.id, row.title)).collect())
    }
}

/// 「目标 ID + 标题」的查询结果行
///
/// `FromQueryResult` 让它能被 SeaORM 直接从任意 SELECT 结果映射出来，
/// 字段名必须与 SQL 的列名（或别名）一致。
#[derive(Debug, FromQueryResult)]
struct TargetTitle {
    id: i32,
    title: String,
}

/// 评论状态在「已发布」与「未发布」之间切换时，同步维护冗余计数。
///
/// 为什么要冗余计数：前台列表显示「评论数 / 回复数」时不希望每次都
/// `COUNT(*)` 扫全表，所以把数字存在目标表里，靠这里增减维护。
///
/// 三处计数（任一失败都会中断并返回错误）：
/// 1. 目标对象（`books` / `article`）的 `comment_count`；
/// 2. 评论作者的 `users.comment_count`（仅登录用户）；
/// 3. 楼层根评论的 `reply_count`（仅楼中楼回复）。
///
/// SQL 里用 `GREATEST(x, 0)` 兜底，防止减到负数（例如历史数据本来就不一致）。
async fn adjust_counts(
    db: &sea_orm::DatabaseConnection,
    comment: &Model,
    delta: i64,
) -> AppResult<()> {
    // 根据 target_type 决定更新哪张表；表名来自代码而非用户输入，拼接是安全的
    let table = if comment.target_type == 1 {
        "books"
    } else {
        "article"
    };
    let sql = format!(
        "UPDATE {} SET comment_count = GREATEST(comment_count + $2::INTEGER, 0) WHERE id = $1",
        table
    );
    // 参数按位置对应 $1 / $2；`.into()` 把 i64 转成 sea-query 的 Value
    db.execute_raw(Statement::from_sql_and_values(
        DbBackend::Postgres,
        &sql,
        [comment.target_id.into(), delta.into()],
    ))
    .await?;

    // 只有登录用户才有用户表记录可更新（游客评论 user_id 为 None）
    if let Some(user_id) = comment.user_id {
        db.execute_raw(Statement::from_sql_and_values(
            DbBackend::Postgres,
            "UPDATE users SET comment_count = GREATEST(comment_count + $2::INTEGER, 0) WHERE id = $1",
            [user_id.into(), delta.into()],
        ))
        .await?;
    }

    // 楼中楼：更新楼层根评论的回复数（这里 $1 是 target_type，$2 是 root_id）
    if let Some(root_id) = comment.root_id {
        db.execute_raw(Statement::from_sql_and_values(
            DbBackend::Postgres,
            "UPDATE comments SET reply_count = GREATEST(reply_count + $3::INTEGER, 0) \
             WHERE target_type = $1 AND id = $2",
            [comment.target_type.into(), root_id.into(), delta.into()],
        ))
        .await?;
    }
    Ok(())
}
