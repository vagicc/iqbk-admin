//! 文章管理页面
//!
//! 后台的文章增删改查。文章数据拆成两张表，本文件要同时处理：
//!
//! - `article`        : 标题、分类、SEO 等元信息
//! - `article_content`: 正文内容（主键就是 `article_id`）
//!
//! 具体的两表写入由 `services::articles::ArticleService` 负责，
//! 页面层只把表单字段拼成 service 的输入结构。
//!
//! # 路径对照
//!
//! | 功能       | 旧项目路径              | 新项目路径               |
//! |------------|-------------------------|--------------------------|
//! | 列表       | GET /article/index      | GET /article/index       |
//! | 分页       | GET /article/index/{n}  | GET /article/index/{n}   |
//! | 新增表单   | GET /article/create     | GET /article/create      |
//! | 提交新增   | POST /article/create    | POST /article/create     |
//! | 修改表单   | GET /article/edit/{id}  | GET /article/edit/{id}   |
//! | 提交修改   | POST /article/edit/{id} | POST /article/edit/{id}  |
//!
//! # 本文件用到的 Rust 概念
//!
//! - **`Option<T>` 表单字段**：`summary` / `content` / SEO 三项都允许不传，
//!   用 `Option<String>` 接收；`#[serde(default)]` 让「字段完全缺失」也不报错。
//! - **`unwrap_or_default()`**：`Option<String>` → `String`（`None` 变空串），
//!   正文为空时也能正常写库。
//! - **元组解构**：`let (article, content) = match ...` 从 service 返回的
//!   `Option<(Model, Model)>` 里一次取出两张表的数据。
//! - **`match` 分支里 `return`**：`None => { return Ok(hint_page(...)) }`，
//!   配合块的最后一个表达式使用，让错误分支提前结束函数。
//! - **`json!` 嵌套对象**：详情页把文章与正文分别放进 `edit` 与 `article_content`
//!   两个变量，模板按需取用。
//! - **`filter_map(|s| s.trim().parse::<i32>().ok())`**：批量删除时宽松解析 ID。
//! - **`|(id, title)|` 元组解构的闭包参数**：下拉数据来自 `all_id_title`
//!   返回的 `Vec<(i32, String)>`。

use axum::extract::{Path, Query, State};
use axum::response::{Html, IntoResponse, Redirect, Response};
use axum::{Form, Router};
use serde::Deserialize;
use serde_json::{json, Map, Value};
use std::sync::Arc;

use crate::common::pager::PageParams;
use crate::error::AppResult;
use crate::middleware::session::OptionalSession;
use crate::pages::require_session;
use crate::services::article_category::ArticleCategoryService;
use crate::services::articles::{
    ArticleService, CreateArticleInput, ListFilter, UpdateArticleInput,
};
use crate::services::columns::ColumnService;
use crate::template::{render_page, render_single};
use crate::AppState;

/// 文章页面路由
pub fn routes() -> Router<Arc<AppState>> {
    use axum::routing::{get, post};

    Router::new()
        .route("/article/index", get(list_first))
        // 模板里的“新增/列表”链接带了尾斜杠，补上别名避免 404
        .route("/article/index/", get(list_first))
        .route("/article/index/{page}", get(list_page))
        .route("/article/create", get(create_page).post(do_create))
        .route("/article/create/", get(create_page).post(do_create))
        .route("/article/edit/{id}", get(edit_page).post(do_edit))
        .route("/article/delete/{id}", get(do_delete))
        .route("/article/expurgate", post(do_expurgate))
        .route("/article/expurgate/", post(do_expurgate))
}

// =============================================================================
// 列表
// =============================================================================

/// 列表查询参数 (与旧项目 GetQuery 对应)
#[derive(Debug, Deserialize)]
pub struct ArticleQuery {
    /// 标题关键字
    pub title: Option<String>,
    /// 分类 ID
    pub category_id: Option<i32>,
    /// 专栏 ID
    pub columns_id: Option<i32>,
    /// 是否发布（0/1）
    pub available: Option<i16>,
}

/// GET /article/index - 列表第 1 页
pub async fn list_first(
    State(state): State<Arc<AppState>>,
    session: OptionalSession,
    Query(query): Query<ArticleQuery>,
) -> AppResult<Response> {
    list_impl(state, session, 1, query).await
}

/// GET /article/index/{page} - 列表第 N 页
pub async fn list_page(
    State(state): State<Arc<AppState>>,
    session: OptionalSession,
    Path(page): Path<u32>,
    Query(query): Query<ArticleQuery>,
) -> AppResult<Response> {
    list_impl(state, session, page, query).await
}

/// 列表的公共实现
async fn list_impl(
    state: Arc<AppState>,
    session: OptionalSession,
    page: u32,
    query: ArticleQuery,
) -> AppResult<Response> {
    let session = require_session(session)?;

    let params = PageParams {
        page,
        per_page: state.config.per_page,
    };
    // 查询参数 → 服务层筛选结构（`title` 需要 clone，后面回填时还要用）
    let filter = ListFilter {
        title: query.title.clone(),
        category_id: query.category_id,
        columns_id: query.columns_id,
        available: query.available,
    };
    let paged = ArticleService::list(&state.db, &params, Some(filter)).await?;

    let list: Vec<Value> = paged
        .items
        .iter()
        .map(|a| {
            json!({
                "id": a.id,
                "title": a.title,
                "category_id": a.category_id,
                "category": a.category,
                "columns_id": a.columns_id,
                "available": a.available,
                "visit": a.visit,
                "create": a.create,
                "last_time": a.last_time,
            })
        })
        .collect();

    let mut data = Map::new();
    data.insert("list_len".to_string(), json!(paged.total));
    data.insert("list".to_string(), json!(list));
    data.insert(
        "pages".to_string(),
        json!(params.page_links(&state.config.base_url, "article/index", paged.total)),
    );
    // 回填筛选条件，翻页时不丢失
    data.insert(
        "get".to_string(),
        json!({
            "title": query.title,
            "category_id": query.category_id,
            "columns_id": query.columns_id,
            "available": query.available,
        }),
    );

    let html = render_page(
        &state.db,
        "article/list.html",
        data,
        &session,
        &state.config.base_url,
    )
    .await?;
    Ok(Html(html).into_response())
}

// =============================================================================
// 新增
// =============================================================================

/// GET /article/create - 新增表单（带分类、专栏下拉数据）
pub async fn create_page(
    State(state): State<Arc<AppState>>,
    session: OptionalSession,
) -> AppResult<Response> {
    let session = require_session(session)?;

    let mut data = Map::new();
    data.insert("category".to_string(), category_json(&state).await?);
    data.insert("column".to_string(), column_json(&state).await?);

    let html = render_page(
        &state.db,
        "article/create.html",
        data,
        &session,
        &state.config.base_url,
    )
    .await?;
    Ok(Html(html).into_response())
}

/// 文章表单（新增与修改共用）
#[derive(Debug, Deserialize)]
pub struct ArticleForm {
    /// 标题（必填）
    pub title: String,
    /// 作者名（可空，实际以登录用户为准）
    #[serde(default)]
    pub username: String,
    /// 导航 ID
    pub nav_id: Option<i32>,
    /// 分类 ID
    pub category_id: Option<i32>,
    /// 分类名（冗余字段）
    #[serde(default)]
    pub category: Option<String>,
    /// 专栏 ID（缺失时默认 0，表示不归属任何专栏）
    #[serde(default)]
    pub columns_id: i32,
    /// 是否发布（0/1，缺失时默认 0）
    #[serde(default)]
    pub available: i16,
    /// 摘要
    pub summary: Option<String>,
    /// 正文
    pub content: Option<String>,
    /// SEO 标题
    pub seo_title: Option<String>,
    /// SEO 关键词
    pub seo_keywords: Option<String>,
    /// SEO 描述
    pub seo_description: Option<String>,
}

/// POST /article/create - 提交新增
pub async fn do_create(
    State(state): State<Arc<AppState>>,
    session: OptionalSession,
    Form(form): Form<ArticleForm>,
) -> AppResult<Response> {
    let session = require_session(session)?;

    ArticleService::create(
        &state.db,
        CreateArticleInput {
            title: form.title,
            cover: None,
            summary: form.summary,
            seo_title: form.seo_title,
            seo_keywords: form.seo_keywords,
            seo_description: form.seo_description,
            category_id: form.category_id,
            category: form.category,
            columns_id: Some(form.columns_id),
            available: Some(form.available),
            nav_id: form.nav_id,
            // 作者信息以「当前登录用户」为准，忽略表单里的 username
            user_id: Some(session.admin.id),
            username: Some(session.admin.username.clone()),
            content: form.content.unwrap_or_default(),
        },
    )
    .await?;

    Ok(Redirect::to("/article/index").into_response())
}

// =============================================================================
// 修改
// =============================================================================

/// GET /article/edit/{id} - 修改表单（文章信息 + 正文）
pub async fn edit_page(
    State(state): State<Arc<AppState>>,
    session: OptionalSession,
    Path(id): Path<i32>,
) -> AppResult<Response> {
    let session = require_session(session)?;

    // 元组解构：一次拿到元信息与正文
    let (article, content) = match ArticleService::find_with_content(&state.db, id).await? {
        Some(v) => v,
        None => {
            return Ok(hint_page(
                &state,
                "/article/index",
                "查无此数据: article 表",
            ))
        }
    };

    let mut data = Map::new();
    data.insert("category".to_string(), category_json(&state).await?);
    data.insert("column".to_string(), column_json(&state).await?);
    data.insert(
        "edit".to_string(),
        json!({
            "id": article.id,
            "title": article.title,
            "cover": article.cover,
            "summary": article.summary,
            "seo_title": article.seo_title,
            "seo_keywords": article.seo_keywords,
            "seo_description": article.seo_description,
            "category_id": article.category_id,
            "category": article.category,
            "columns_id": article.columns_id,
            "available": article.available,
            "nav_id": article.nav_id,
            "visit": article.visit,
            "create": article.create,
            "last_time": article.last_time,
        }),
    );
    data.insert(
        "article_content".to_string(),
        json!({ "article_id": content.article_id, "content": content.content }),
    );

    let html = render_page(
        &state.db,
        "article/edit.html",
        data,
        &session,
        &state.config.base_url,
    )
    .await?;
    Ok(Html(html).into_response())
}

/// POST /article/edit/{id} - 提交修改
pub async fn do_edit(
    State(state): State<Arc<AppState>>,
    session: OptionalSession,
    Path(id): Path<i32>,
    Form(form): Form<ArticleForm>,
) -> AppResult<Response> {
    let _session = require_session(session)?;

    ArticleService::update(
        &state.db,
        id,
        UpdateArticleInput {
            title: form.title,
            cover: None,
            summary: form.summary,
            seo_title: form.seo_title,
            seo_keywords: form.seo_keywords,
            seo_description: form.seo_description,
            category_id: form.category_id,
            category: form.category,
            columns_id: form.columns_id,
            available: Some(form.available),
            nav_id: form.nav_id,
            content: form.content.unwrap_or_default(),
        },
    )
    .await?;

    Ok(Redirect::to("/article/index").into_response())
}

// =============================================================================
// 删除 / 批量删除
// =============================================================================

/// GET /article/delete/{id} - 删除单篇文章后跳回列表
pub async fn do_delete(
    State(state): State<Arc<AppState>>,
    session: OptionalSession,
    Path(id): Path<i32>,
) -> AppResult<Response> {
    let _session = require_session(session)?;
    // 记录不存在时忽略错误直接回列表，与 admins 删除行为一致
    let _ = ArticleService::delete(&state.db, id).await;
    Ok(Redirect::to("/article/index").into_response())
}

/// 批量删除表单 (del_ids 为逗号分隔的 ID，由模板里的 checkboxDelete 填充)
#[derive(Debug, Deserialize)]
pub struct BatchDeleteForm {
    /// 逗号分隔的文章 ID
    #[serde(default)]
    pub del_ids: String,
}

/// POST /article/expurgate[/] - 批量删除文章
pub async fn do_expurgate(
    State(state): State<Arc<AppState>>,
    session: OptionalSession,
    Form(form): Form<BatchDeleteForm>,
) -> AppResult<Response> {
    let _session = require_session(session)?;
    for id in parse_ids(&form.del_ids) {
        let _ = ArticleService::delete(&state.db, id).await;
    }
    Ok(Redirect::to("/article/index").into_response())
}

/// 把逗号分隔的 ID 字符串解析成 Vec<i32>，忽略非法项
fn parse_ids(raw: &str) -> Vec<i32> {
    raw.split(',')
        .filter_map(|s| s.trim().parse::<i32>().ok())
        .collect()
}

// =============================================================================
// 内部辅助
// =============================================================================

/// 文章分类下拉数据
async fn category_json(state: &AppState) -> AppResult<Value> {
    let cats = ArticleCategoryService::all(&state.db).await?;
    let list: Vec<Value> = cats
        .iter()
        .map(|c| json!({ "id": c.id, "title": c.category }))
        .collect();
    Ok(json!(list))
}

/// 专栏下拉数据（`all_id_title` 直接返回 `(id, title)` 元组）
async fn column_json(state: &AppState) -> AppResult<Value> {
    let cols = ColumnService::all_id_title(&state.db).await?;
    let list: Vec<Value> = cols
        .iter()
        .map(|(id, title)| json!({ "id": id, "title": title }))
        .collect();
    Ok(json!(list))
}

/// 渲染提示页（3 秒后自动跳转）
fn hint_page(state: &AppState, jump_url: &str, message: &str) -> Response {
    let mut data = Map::new();
    data.insert("jump_url".to_string(), Value::String(jump_url.to_string()));
    data.insert("message".to_string(), Value::String(message.to_string()));

    match render_single("hint.html", data, &state.config.base_url) {
        Ok(html) => Html(html).into_response(),
        Err(e) => e.into_response(),
    }
}
