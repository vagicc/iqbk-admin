//! 文章分类管理页面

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

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct CategoryQuery {
    pub category: Option<String>,
    pub show: Option<i16>,
}

async fn list_first(
    State(state): State<Arc<AppState>>,
    session: OptionalSession,
    Query(query): Query<CategoryQuery>,
) -> AppResult<Response> {
    list_impl(state, session, 1, query).await
}

async fn list_page(
    State(state): State<Arc<AppState>>,
    session: OptionalSession,
    Path(page): Path<u32>,
    Query(query): Query<CategoryQuery>,
) -> AppResult<Response> {
    list_impl(state, session, page, query).await
}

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
    data.insert("list".into(), serde_json::to_value(paged.items)?);
    data.insert(
        "pages".into(),
        json!(params.page_links(
            &state.config.base_url,
            "article-category/index",
            paged.total
        )),
    );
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

#[derive(Debug, Deserialize)]
pub struct CategoryForm {
    pub category: String,
    #[serde(default)]
    pub order_by: i16,
    #[serde(default = "default_show")]
    pub show: i16,
    #[serde(default)]
    pub seo_title: String,
    #[serde(default)]
    pub seo_keywords: String,
    #[serde(default)]
    pub seo_description: String,
}

fn default_show() -> i16 {
    1
}

impl CategoryForm {
    fn validate(&self) -> AppResult<()> {
        if self.category.trim().is_empty() {
            return Err(AppError::Validation("分类名不能为空".into()));
        }
        if !(0..=1).contains(&self.show) {
            return Err(AppError::Validation("是否显示只能为 0 或 1".into()));
        }
        Ok(())
    }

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

async fn do_create(
    State(state): State<Arc<AppState>>,
    session: OptionalSession,
    Form(form): Form<CategoryForm>,
) -> AppResult<Response> {
    let session = require_session(session)?;
    form.validate()?;
    ArticleCategoryService::create(&state.db, form.into_input(), session.admin.id).await?;
    hint(&state, "/article-category/index", "新增文章分类成功！")
}

async fn edit_page(
    State(state): State<Arc<AppState>>,
    session: OptionalSession,
    Path(id): Path<i32>,
) -> AppResult<Response> {
    let session = require_session(session)?;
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
    for raw in form.del_ids.split(',') {
        if let Ok(id) = raw.trim().parse::<i32>() {
            let _ = ArticleCategoryService::delete(&state.db, id).await;
        }
    }
    Ok(Redirect::to("/article-category/index").into_response())
}

fn hint(state: &AppState, jump_url: &str, message: &str) -> AppResult<Response> {
    let mut data = Map::new();
    data.insert("jump_url".into(), Value::String(jump_url.into()));
    data.insert("message".into(), Value::String(message.into()));
    let html = render_single("hint.html", data, &state.config.base_url)?;
    Ok(Html(html).into_response())
}
