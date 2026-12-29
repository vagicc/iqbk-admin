//! 书籍分类管理页面
//!
//! 维护 `book_category` 表（书籍分类 + SEO 信息）。结构与文章分类页几乎一致：
//! 列表带筛选、表单带 `validate()`、支持单删与批量删。差异只在实体与文案上，
//! 这也说明「同类页面可以照着抄一遍再改字段」。
//!
//! # 本文件用到的 Rust 概念
//!
//! - **`#[derive(Clone, Deserialize, Serialize)]`**：查询参数既要能从 URL 反序列化，
//!   又要序列化回模板做条件回填。
//! - **`#[serde(default = "default_show")]`**：字段缺失时调用函数取默认值。
//! - **`impl CategoryForm` 上的两个方法**：`validate(&self)` 只读校验，
//!   `into_input(self)` 取走所有权做转换，互不干扰。
//! - **`(0..=1).contains(&self.show)`**：区间范围校验。
//! - **`AppResult<()>`**：只表示成功/失败，不携带数据。
//! - **`serde_json::to_value(...)?`**：Model 实现 `Serialize`，可直接转模板变量。
//! - **`if let Ok(id) = ...`**：批量删除时跳过非法片段。
//! - **`hint()` 返回 `AppResult<Response>`**：成功与失败都用同一个提示页，
//!   所以直接返回结果，由 `?` 或调用方处理。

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
use crate::services::book_category::{
    BookCategoryInput, BookCategoryListFilter, BookCategoryService,
};
use crate::template::{render_page, render_single};
use crate::AppState;

/// 书籍分类页面路由
pub fn routes() -> Router<Arc<AppState>> {
    use axum::routing::{get, post};
    Router::new()
        .route("/book-category/index", get(list_first))
        .route("/book-category/index/{page}", get(list_page))
        .route("/book-category/create", get(create_page).post(do_create))
        .route("/book-category/create/", get(create_page).post(do_create))
        .route("/book-category/edit/{id}", get(edit_page).post(do_edit))
        .route("/book-category/delete/{id}", get(delete))
        .route("/book-category/expurgate", post(do_expurgate))
        .route("/book-category/expurgate/", post(do_expurgate))
}

/// 列表查询参数
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct CategoryQuery {
    /// 分类名关键字
    pub category: Option<String>,
    /// 是否显示（0/1）
    pub show: Option<i16>,
}

/// GET /book-category/index - 列表第 1 页
async fn list_first(
    State(state): State<Arc<AppState>>,
    session: OptionalSession,
    Query(query): Query<CategoryQuery>,
) -> AppResult<Response> {
    list_impl(state, session, 1, query).await
}

/// GET /book-category/index/{page} - 列表第 N 页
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
    let paged = BookCategoryService::list(
        &state.db,
        &params,
        BookCategoryListFilter {
            category: query.category.clone(),
            show: query.show,
        },
    )
    .await?;
    let mut data = Map::new();
    data.insert("list_len".into(), json!(paged.total));
    // `into()` 把 `&str` 转成 `String`（模板上下文的键必须是 `String`）
    data.insert("list".into(), serde_json::to_value(paged.items)?);
    data.insert(
        "pages".into(),
        json!(params.page_links(&state.config.base_url, "book-category/index", paged.total)),
    );
    // 查询参数本身实现 Serialize，可整体回填
    data.insert("get".into(), serde_json::to_value(&query)?);
    let html = render_page(
        &state.db,
        "book-category/list.html",
        data,
        &session,
        &state.config.base_url,
    )
    .await?;
    Ok(Html(html).into_response())
}

/// GET /book-category/create - 新增表单
async fn create_page(
    State(state): State<Arc<AppState>>,
    session: OptionalSession,
) -> AppResult<Response> {
    let session = require_session(session)?;
    let html = render_page(
        &state.db,
        "book-category/create.html",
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
    fn validate(&self) -> AppResult<()> {
        if self.category.trim().is_empty() {
            return Err(AppError::Validation("分类名不能为空".into()));
        }
        if !(0..=1).contains(&self.show) {
            return Err(AppError::Validation("是否显示只能为 0 或 1".into()));
        }
        Ok(())
    }

    /// 转成 service 层输入（消费 self）
    fn into_input(self) -> BookCategoryInput {
        BookCategoryInput {
            category: self.category,
            order_by: self.order_by,
            show: self.show,
            seo_title: self.seo_title,
            seo_keywords: self.seo_keywords,
            seo_description: self.seo_description,
        }
    }
}

/// POST /book-category/create - 提交新增
async fn do_create(
    State(state): State<Arc<AppState>>,
    session: OptionalSession,
    Form(form): Form<CategoryForm>,
) -> AppResult<Response> {
    let session = require_session(session)?;
    form.validate()?;
    // 第三个参数是操作人 ID（写创建人字段）
    BookCategoryService::create(&state.db, form.into_input(), session.admin.id).await?;
    hint(&state, "/book-category/index", "新增书籍分类成功！")
}

/// GET /book-category/edit/{id} - 修改表单
async fn edit_page(
    State(state): State<Arc<AppState>>,
    session: OptionalSession,
    Path(id): Path<i32>,
) -> AppResult<Response> {
    let session = require_session(session)?;
    // 查不到 → 提示页并跳回列表
    let category = match BookCategoryService::find_by_id(&state.db, id).await? {
        Some(category) => category,
        None => {
            return hint(
                &state,
                "/book-category/index",
                "查无此数据: book_category 表",
            )
        }
    };
    let mut data = Map::new();
    data.insert("edit".into(), serde_json::to_value(category)?);
    let html = render_page(
        &state.db,
        "book-category/edit.html",
        data,
        &session,
        &state.config.base_url,
    )
    .await?;
    Ok(Html(html).into_response())
}

/// POST /book-category/edit/{id} - 提交修改
async fn do_edit(
    State(state): State<Arc<AppState>>,
    session: OptionalSession,
    Path(id): Path<i32>,
    Form(form): Form<CategoryForm>,
) -> AppResult<Response> {
    let session = require_session(session)?;
    form.validate()?;
    BookCategoryService::update(&state.db, id, form.into_input(), session.admin.id).await?;
    hint(&state, "/book-category/index", "书籍分类修改成功")
}

/// GET /book-category/delete/{id} - 删除单个分类
async fn delete(
    State(state): State<Arc<AppState>>,
    session: OptionalSession,
    Path(id): Path<i32>,
) -> AppResult<Response> {
    require_session(session)?;
    BookCategoryService::delete(&state.db, id).await?;
    Ok(Redirect::to("/book-category/index").into_response())
}

/// 批量删除表单 (del_ids 逗号分隔)
#[derive(Debug, Deserialize)]
pub struct BatchDeleteForm {
    /// 逗号分隔的分类 ID
    #[serde(default)]
    pub del_ids: String,
}

/// POST /book-category/expurgate[/] - 批量删除分类
async fn do_expurgate(
    State(state): State<Arc<AppState>>,
    session: OptionalSession,
    Form(form): Form<BatchDeleteForm>,
) -> AppResult<Response> {
    let _session = require_session(session)?;
    // 解析失败的片段直接跳过
    for raw in form.del_ids.split(',') {
        if let Ok(id) = raw.trim().parse::<i32>() {
            let _ = BookCategoryService::delete(&state.db, id).await;
        }
    }
    Ok(Redirect::to("/book-category/index").into_response())
}

/// 渲染提示页（3 秒后自动跳转）
fn hint(state: &AppState, jump_url: &str, message: &str) -> AppResult<Response> {
    let mut data = Map::new();
    data.insert("jump_url".into(), Value::String(jump_url.into()));
    data.insert("message".into(), Value::String(message.into()));
    let html = render_single("hint.html", data, &state.config.base_url)?;
    Ok(Html(html).into_response())
}
