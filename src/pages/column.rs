//! 专栏管理页面
//!
//! # 路径对照
//!
//! | 功能       | 旧项目路径              | 新项目路径               |
//! |------------|-------------------------|--------------------------|
//! | 列表       | GET /column/index       | GET /column/index        |
//! | 分页       | GET /column/index/{n}   | GET /column/index/{n}    |
//! | 新增表单   | GET /column/create      | GET /column/create       |
//! | 提交新增   | POST /column/create     | POST /column/create      |
//! | 修改表单   | GET /column/edit/{id}   | GET /column/edit/{id}    |
//! | 提交修改   | POST /column/edit/{id}  | POST /column/edit/{id}   |
//! | 删除       | GET /column/delete/{id} | GET /column/delete/{id}  |
//!
//! # 关于 price 字段
//!
//! 数据库是 PostgreSQL `money` 类型，SeaORM 实体用 `BigDecimal`。
//! 表单提交的是字符串（如 "9.99"），这里直接转成 `BigDecimal`。

use axum::extract::{Path, Query, State};
use axum::response::{Html, IntoResponse, Redirect, Response};
use axum::{Form, Router};
use serde::Deserialize;
use serde_json::{json, Map, Value};
use std::str::FromStr;
use std::sync::Arc;

use crate::common::pager::PageParams;
use crate::error::AppResult;
use crate::middleware::session::OptionalSession;
use crate::pages::require_session;
use crate::services::columns::{ColumnService, CreateColumnInput, ListFilter};
use crate::template::{render_page, render_single};
use crate::AppState;

/// 专栏页面路由
pub fn routes() -> Router<Arc<AppState>> {
    use axum::routing::{get, post};

    Router::new()
        .route("/column/index", get(list_first))
        // 模板里的“新增/列表”链接带了尾斜杠，补上别名避免 404
        .route("/column/index/", get(list_first))
        .route("/column/index/{page}", get(list_page))
        .route("/column/create", get(create_page).post(do_create))
        .route("/column/create/", get(create_page).post(do_create))
        .route("/column/edit/{id}", get(edit_page).post(do_edit))
        .route("/column/delete/{id}", get(do_delete))
        .route("/column/expurgate", post(do_expurgate))
        .route("/column/expurgate/", post(do_expurgate))
}

// =============================================================================
// 列表
// =============================================================================

#[derive(Debug, Deserialize)]
pub struct ColumnQuery {
    pub title: Option<String>,
    pub subhead: Option<String>,
    pub author: Option<String>,
}

pub async fn list_first(
    State(state): State<Arc<AppState>>,
    session: OptionalSession,
    Query(query): Query<ColumnQuery>,
) -> AppResult<Response> {
    list_impl(state, session, 1, query).await
}

pub async fn list_page(
    State(state): State<Arc<AppState>>,
    session: OptionalSession,
    Path(page): Path<u32>,
    Query(query): Query<ColumnQuery>,
) -> AppResult<Response> {
    list_impl(state, session, page, query).await
}

async fn list_impl(
    state: Arc<AppState>,
    session: OptionalSession,
    page: u32,
    query: ColumnQuery,
) -> AppResult<Response> {
    let session = require_session(session)?;

    let params = PageParams {
        page,
        per_page: state.config.per_page,
    };
    let filter = ListFilter {
        title: query.title.clone(),
        subhead: query.subhead.clone(),
        author: query.author.clone(),
    };
    let paged = ColumnService::list(&state.db, &params, Some(filter)).await?;

    let list: Vec<Value> = paged
        .items
        .iter()
        .map(|c| {
            json!({
                "id": c.id,
                "title": c.title,
                "subhead": c.subhead,
                "author": c.author,
                "price": c.price,
                "visit": c.visit,
                "collect": c.collect,
                "amount": c.amount,
                "complete": c.complete,
                "create_time": c.create_time,
            })
        })
        .collect();

    let mut data = Map::new();
    data.insert("list_len".to_string(), json!(paged.total));
    data.insert("list".to_string(), json!(list));
    data.insert(
        "pages".to_string(),
        json!(params.page_links(&state.config.base_url, "column/index", paged.total)),
    );
    data.insert(
        "get".to_string(),
        json!({
            "title": query.title,
            "subhead": query.subhead,
            "author": query.author,
        }),
    );

    let html = render_page(
        &state.db,
        "column/list.html",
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

pub async fn create_page(
    State(state): State<Arc<AppState>>,
    session: OptionalSession,
) -> AppResult<Response> {
    let session = require_session(session)?;

    let html = render_page(
        &state.db,
        "column/create.html",
        Map::new(),
        &session,
        &state.config.base_url,
    )
    .await?;
    Ok(Html(html).into_response())
}

/// 专栏表单
#[derive(Debug, Deserialize)]
pub struct ColumnForm {
    pub title: String,
    pub subhead: String,
    pub surface_plot: Option<String>,
    pub author: Option<String>,
    pub excerpt: Option<String>,
    /// 价格，表单里是字符串，如 "9.99"
    pub price: Option<String>,
    pub visit: Option<i64>,
    pub collect: Option<i64>,
    pub amount: Option<i32>,
    pub complete: Option<i32>,
    pub seo_title: Option<String>,
    pub seo_keywords: Option<String>,
    pub seo_description: Option<String>,
}

impl ColumnForm {
    fn price_decimal(&self) -> Option<bigdecimal::BigDecimal> {
        self.price
            .as_ref()
            .and_then(|s| bigdecimal::BigDecimal::from_str(s.trim()).ok())
    }
}

pub async fn do_create(
    State(state): State<Arc<AppState>>,
    session: OptionalSession,
    Form(form): Form<ColumnForm>,
) -> AppResult<Response> {
    let session = require_session(session)?;

    let price = form.price_decimal();
    ColumnService::create(
        &state.db,
        CreateColumnInput {
            title: form.title,
            subhead: form.subhead,
            surface_plot: form.surface_plot,
            author: form.author,
            excerpt: form.excerpt,
            price,
            amount: form.amount,
            complete: form.complete,
            seo_title: form.seo_title,
            seo_keywords: form.seo_keywords,
            seo_description: form.seo_description,
            create_id: Some(session.admin.id),
        },
    )
    .await?;

    Ok(Redirect::to("/column/index").into_response())
}

// =============================================================================
// 修改
// =============================================================================

pub async fn edit_page(
    State(state): State<Arc<AppState>>,
    session: OptionalSession,
    Path(id): Path<i32>,
) -> AppResult<Response> {
    let session = require_session(session)?;

    let col = match ColumnService::find_by_id(&state.db, id).await? {
        Some(c) => c,
        None => return Ok(hint_page(&state, "/column/index", "查无此数据: column 表")),
    };

    let mut data = Map::new();
    data.insert(
        "edit".to_string(),
        json!({
            "id": col.id,
            "title": col.title,
            "subhead": col.subhead,
            "surface_plot": col.surface_plot,
            "author": col.author,
            "excerpt": col.excerpt,
            "price": col.price,
            "visit": col.visit,
            "collect": col.collect,
            "amount": col.amount,
            "complete": col.complete,
            "seo_title": col.seo_title,
            "seo_keywords": col.seo_keywords,
            "seo_description": col.seo_description,
            "create_id": col.create_id,
            "create_time": col.create_time,
        }),
    );

    let html = render_page(
        &state.db,
        "column/edit.html",
        data,
        &session,
        &state.config.base_url,
    )
    .await?;
    Ok(Html(html).into_response())
}

pub async fn do_edit(
    State(state): State<Arc<AppState>>,
    session: OptionalSession,
    Path(id): Path<i32>,
    Form(form): Form<ColumnForm>,
) -> AppResult<Response> {
    let _session = require_session(session)?;

    let price = form.price_decimal();
    ColumnService::update(
        &state.db,
        id,
        CreateColumnInput {
            title: form.title,
            subhead: form.subhead,
            surface_plot: form.surface_plot,
            author: form.author,
            excerpt: form.excerpt,
            price,
            amount: form.amount,
            complete: form.complete,
            seo_title: form.seo_title,
            seo_keywords: form.seo_keywords,
            seo_description: form.seo_description,
            create_id: None,
        },
    )
    .await?;

    Ok(Redirect::to("/column/index").into_response())
}

// =============================================================================
// 删除
// =============================================================================

pub async fn do_delete(
    State(state): State<Arc<AppState>>,
    session: OptionalSession,
    Path(id): Path<i32>,
) -> AppResult<Response> {
    let _session = require_session(session)?;

    let _ = ColumnService::delete(&state.db, id).await;
    Ok(Redirect::to("/column/index").into_response())
}

/// 批量删除表单 (del_ids 逗号分隔)
#[derive(Debug, Deserialize)]
pub struct BatchDeleteForm {
    #[serde(default)]
    pub del_ids: String,
}

/// POST /column/expurgate[/] - 批量删除专栏
pub async fn do_expurgate(
    State(state): State<Arc<AppState>>,
    session: OptionalSession,
    Form(form): Form<BatchDeleteForm>,
) -> AppResult<Response> {
    let _session = require_session(session)?;
    for raw in form.del_ids.split(',') {
        if let Ok(id) = raw.trim().parse::<i32>() {
            let _ = ColumnService::delete(&state.db, id).await;
        }
    }
    Ok(Redirect::to("/column/index").into_response())
}

// =============================================================================
// 内部辅助
// =============================================================================

fn hint_page(state: &AppState, jump_url: &str, message: &str) -> Response {
    let mut data = Map::new();
    data.insert("jump_url".to_string(), Value::String(jump_url.to_string()));
    data.insert("message".to_string(), Value::String(message.to_string()));

    match render_single("hint.html", data, &state.config.base_url) {
        Ok(html) => Html(html).into_response(),
        Err(e) => e.into_response(),
    }
}
