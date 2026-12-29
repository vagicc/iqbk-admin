//! 文章分类管理页面
//!
//! 维护 `article_category` 表（文章分类及其 SEO 信息）。相比其他页面，
//! 这里的表单自带 `validate()`：分类名不能为空、`show` 只能是 0 或 1，
//! 校验通过后才转成 service 的输入结构。
//!
//! # 本文件用到的 Rust 概念
//!
//! - **`#[derive(Clone, Deserialize, Serialize)]`**：查询参数既要从 URL 反序列化，
//!   又要序列化回模板做「条件回填」（`serde_json::to_value(&query)`）。
//! - **`#[serde(default = "default_show")]`**：字段缺失时调用指定函数取默认值，
//!   这里默认「显示」。
//! - **`impl CategoryForm`**：同一结构体上定义 `validate(&self)` 与
//!   `into_input(self)` —— 前者借用、后者取走所有权，各自只用需要的部分。
//! - **`(0..=1).contains(&self.show)`**：用区间做范围校验，比 `x < 0 || x > 1` 清晰。
//! - **`AppResult<()>`**：只表示成败、不携带值的返回类型（`()` 是单元类型）。
//! - **`serde_json::to_value(...)?`**：Model 实现了 `Serialize`，可直接转模板变量。
//! - **`if let Ok(id) = raw.trim().parse::<i32>()`**：批量删除时只处理能解析的项，
//!   非法项静默跳过。

use axum::extract::{Path, Query, State};
use axum::response::{Html, IntoResponse, Redirect, Response};
use axum::{Form, Router};
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use std::sync::Arc;

use crate::common::pager::PageParams;
use crate::error::{AppError, AppResult};
use crate::middleware::session::OptionalSession;
use crate::pages::require_session;
use crate::services::article_category::{
    ArticleCategoryService, CategoryInput, CategoryListFilter,
};
use crate::template::{render_page, render_single};
use crate::AppState;

/// 文章分类页面路由
pub fn routes() -> Router<Arc<AppState>> {
    use axum::routing::{get, post};
    Router::new()
        .route("/article-category/index", get(list_first))
        .route("/article-category/index/{page}", get(list_page))
        .route("/article-category/create", get(create_page).post(do_create))
        .route(
            "/article-category/create/",
            get(create_page).post(do_create),
        )
        .route("/article-category/edit/{id}", get(edit_page).post(do_edit))
        .route("/article-category/delete/{id}", get(delete))
        .route("/article-category/expurgate", post(do_expurgate))
        .route("/article-category/expurgate/", post(do_expurgate))
}

/// 列表查询参数
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct CategoryQuery {
    /// 分类名关键字
    pub category: Option<String>,
    /// 是否显示（0/1）
    pub show: Option<i16>,
}

/// GET /article-category/index - 列表第 1 页
async fn list_first(
    State(state): State<Arc<AppState>>,
    session: OptionalSession,
    Query(query): Query<CategoryQuery>,
) -> AppResult<Response> {
    list_impl(state, session, 1, query).await
}

/// GET /article-category/index/{page} - 列表第 N 页
async fn list_page(
    State(state): State<Arc<AppState>>,
    session: OptionalSession,
    Path(page): Path<u32>,
    Query(query): Query<CategoryQuery>,
) -> AppResult<Response> {
    list_impl(state, session, page, query).await
}

/// 列表的公共实现
async fn list_impl(
    state: Arc<AppState>,
    session: OptionalSession,
    page: u32,
    query: CategoryQuery,
) -> AppResult<Response> {
    let session = require_session(session)?;
    let params = PageParams {
        page,
        per_page: state.config.per_page,
    };
    let paged = ArticleCategoryService::list(
        &state.db,
        &params,
        CategoryListFilter {
            category: query.category.clone(),
            show: query.show,
        },
    )
    .await?;
    let mut data = Map::new();
    data.insert("list_len".into(), json!(paged.total));
    // Model 实现了 Serialize，直接转换即可
    data.insert("list".into(), serde_json::to_value(paged.items)?);
    data.insert(
        "pages".into(),
        json!(params.page_links(
            &state.config.base_url,
            "article-category/index",
            paged.total
        )),
    );
    // 查询参数本身也实现了 Serialize，可直接回填到模板
    data.insert("get".into(), serde_json::to_value(&query)?);
    let html = render_page(
        &state.db,
        "article-category/list.html",
        data,
        &session,
        &state.config.base_url,
    )
    .await?;
    Ok(Html(html).into_response())
}

/// GET /article-category/create - 新增表单
async fn create_page(
    State(state): State<Arc<AppState>>,
    session: OptionalSession,
) -> AppResult<Response> {
    let session = require_session(session)?;
    let html = render_page(
        &state.db,
        "article-category/create.html",
        Map::new(),
        &session,
        &state.config.base_url,
    )
    .await?;
    Ok(Html(html).into_response())
}

/// 分类表单（新增与修改共用）
#[derive(Debug, Deserialize)]
pub struct CategoryForm {
    /// 分类名（必填）
    pub category: String,
    /// 排序值
    #[serde(default)]
    pub order_by: i16,
    /// 是否显示：0/1（缺失时默认 1）
    #[serde(default = "default_show")]
    pub show: i16,
    /// SEO 标题
    #[serde(default)]
    pub seo_title: String,
    /// SEO 关键词
    #[serde(default)]
    pub seo_keywords: String,
    /// SEO 描述
    #[serde(default)]
    pub seo_description: String,
}

/// `show` 的默认值提供者（默认显示）
fn default_show() -> i16 {
    1
}

impl CategoryForm {
    /// 表单校验：分类名非空、`show` 只能是 0 或 1
    ///
    /// 返回 `AppResult<()>`：成功时是 `Ok(())`，失败时带具体原因。
    fn validate(&self) -> AppResult<()> {
        if self.category.trim().is_empty() {
            return Err(AppError::Validation("分类名不能为空".into()));
        }
        if !(0..=1).contains(&self.show) {
            return Err(AppError::Validation("是否显示只能为 0 或 1".into()));
        }
        Ok(())
    }

    /// 把表单转成 service 层输入（消费 self，避免再复制一遍字符串）
    fn into_input(self) -> CategoryInput {
        CategoryInput {
            category: self.category,
            order_by: self.order_by,
            show: self.show,
            seo_title: self.seo_title,
            seo_keywords: self.seo_keywords,
            seo_description: self.seo_description,
        }
    }
}

/// POST /article-category/create - 提交新增
async fn do_create(
    State(state): State<Arc<AppState>>,
    session: OptionalSession,
    Form(form): Form<CategoryForm>,
) -> AppResult<Response> {
    let session = require_session(session)?;
    // 先校验再入库；`?` 会直接返回校验错误
    form.validate()?;
    // 第三个参数是操作人 ID，service 用它写「创建人」
    ArticleCategoryService::create(&state.db, form.into_input(), session.admin.id).await?;
    hint(&state, "/article-category/index", "新增文章分类成功！")
}

/// GET /article-category/edit/{id} - 修改表单
async fn edit_page(
    State(state): State<Arc<AppState>>,
    session: OptionalSession,
    Path(id): Path<i32>,
) -> AppResult<Response> {
    let session = require_session(session)?;
    // 查不到就提示并跳回列表
    let category = match ArticleCategoryService::find_by_id(&state.db, id).await? {
        Some(category) => category,
        None => {
            return hint(
                &state,
                "/article-category/index",
                "查无此数据: article_category 表",
            )
        }
    };
    let mut data = Map::new();
    data.insert("edit".into(), serde_json::to_value(category)?);
    let html = render_page(
        &state.db,
        "article-category/edit.html",
        data,
        &session,
        &state.config.base_url,
    )
    .await?;
    Ok(Html(html).into_response())
}

/// POST /article-category/edit/{id} - 提交修改
async fn do_edit(
    State(state): State<Arc<AppState>>,
    session: OptionalSession,
    Path(id): Path<i32>,
    Form(form): Form<CategoryForm>,
) -> AppResult<Response> {
    let session = require_session(session)?;
    form.validate()?;
    ArticleCategoryService::update(&state.db, id, form.into_input(), session.admin.id).await?;
    hint(&state, "/article-category/index", "文章分类修改成功")
}

/// GET /article-category/delete/{id} - 删除单个分类
async fn delete(
    State(state): State<Arc<AppState>>,
    session: OptionalSession,
    Path(id): Path<i32>,
) -> AppResult<Response> {
    require_session(session)?;
    ArticleCategoryService::delete(&state.db, id).await?;
    Ok(Redirect::to("/article-category/index").into_response())
}

/// 批量删除表单 (del_ids 逗号分隔)
#[derive(Debug, Deserialize)]
pub struct BatchDeleteForm {
    /// 逗号分隔的分类 ID
    #[serde(default)]
    pub del_ids: String,
}

/// POST /article-category/expurgate[/] - 批量删除分类
async fn do_expurgate(
    State(state): State<Arc<AppState>>,
    session: OptionalSession,
    Form(form): Form<BatchDeleteForm>,
) -> AppResult<Response> {
    let _session = require_session(session)?;
    // `if let Ok(id)`：解析失败的片段直接跳过，不影响其它 ID
    for raw in form.del_ids.split(',') {
        if let Ok(id) = raw.trim().parse::<i32>() {
            let _ = ArticleCategoryService::delete(&state.db, id).await;
        }
    }
    Ok(Redirect::to("/article-category/index").into_response())
}

/// 渲染提示页（3 秒后自动跳转）
fn hint(state: &AppState, jump_url: &str, message: &str) -> AppResult<Response> {
    let mut data = Map::new();
    data.insert("jump_url".into(), Value::String(jump_url.into()));
    data.insert("message".into(), Value::String(message.into()));
    let html = render_single("hint.html", data, &state.config.base_url)?;
    Ok(Html(html).into_response())
}
