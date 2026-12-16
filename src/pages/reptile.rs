//! 中华典藏爬虫页面

use axum::extract::{Path, Query, State};
use axum::response::{Html, IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Form, Router};
use serde::Deserialize;
use serde_json::{json, Map, Value};
use std::collections::HashSet;
use std::sync::Arc;

use crate::common::pager::PageParams;
use crate::error::AppResult;
use crate::middleware::session::OptionalSession;
use crate::pages::require_session;
use crate::services::reptile_zhdc::{ReptileZhdcService, ZhdcListFilter};
use crate::template::{render_page, render_single};
use crate::AppState;

pub fn routes() -> Router<Arc<AppState>> {
    Router::new()
        .route("/reptile/test", get(test_html))
        .route("/reptile/test/zhonghuadiancang", get(test_zhdc))
        .route("/reptile/zhonghuadiancang", get(list_first))
        .route("/reptile/zhonghuadiancang/{page}", get(list_page))
        .route("/reptile/zhonghuadiancang/new", get(new_page).post(create))
        .route("/reptile/zhonghuadiancang/book/{id}", get(book))
        .route("/reptile/zhonghuadiancang/publish/{id}", get(publish_book))
        .route(
            "/reptile/zhonghuadiancang/chapter/publish/{id}",
            get(publish_chapter),
        )
        .route("/reptile/zhonghuadiancang/publish", post(publish_books))
        .route("/reptile/zhonghuadiancang/del/{id}", get(delete))
        .route("/reptile/zhonghuadiancang/del", post(delete_books))
}

async fn test_html(session: OptionalSession) -> AppResult<Response> {
    require_session(session)?;
    Ok(Html("这里用来测试HTML").into_response())
}

async fn test_zhdc(session: OptionalSession) -> AppResult<Response> {
    require_session(session)?;
    ReptileZhdcService::test_chapter().await?;
    Ok(Html("这里用来测试HTML").into_response())
}

#[derive(Debug, Deserialize)]
pub struct ZhdcQuery {
    pub book_name: Option<String>,
    pub is_published: Option<String>,
}

async fn list_first(
    State(state): State<Arc<AppState>>,
    session: OptionalSession,
    Query(query): Query<ZhdcQuery>,
) -> AppResult<Response> {
    list_impl(state, session, 1, query).await
}

async fn list_page(
    State(state): State<Arc<AppState>>,
    session: OptionalSession,
    Path(page): Path<u32>,
    Query(query): Query<ZhdcQuery>,
) -> AppResult<Response> {
    list_impl(state, session, page, query).await
}

async fn list_impl(
    state: Arc<AppState>,
    session: OptionalSession,
    page: u32,
    query: ZhdcQuery,
) -> AppResult<Response> {
    let session = require_session(session)?;
    let is_published = match query.is_published.as_deref() {
        Some("true") => Some(true),
        Some("false") => Some(false),
        _ => None,
    };
    let params = PageParams::new(page, state.config.per_page);
    let paged = ReptileZhdcService::list(
        &state.db,
        &params,
        ZhdcListFilter {
            book_name: query.book_name.clone(),
            is_published,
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
            "reptile/zhonghuadiancang",
            paged.total
        )),
    );
    data.insert(
        "get".into(),
        json!({
            "book_name": query.book_name,
            "is_published": is_published,
        }),
    );
    let html = render_page(
        &state.db,
        "zhdc/list.html",
        data,
        &session,
        &state.config.base_url,
    )
    .await?;
    Ok(Html(html).into_response())
}

async fn new_page(
    State(state): State<Arc<AppState>>,
    session: OptionalSession,
) -> AppResult<Response> {
    let session = require_session(session)?;
    let html = render_page(
        &state.db,
        "zhdc/new.html",
        Map::new(),
        &session,
        &state.config.base_url,
    )
    .await?;
    Ok(Html(html).into_response())
}

#[derive(Debug, Deserialize)]
pub struct NewForm {
    pub url: String,
}

async fn create(
    State(state): State<Arc<AppState>>,
    session: OptionalSession,
    Form(form): Form<NewForm>,
) -> AppResult<Response> {
    require_session(session)?;
    if form.url.trim().is_empty() {
        return hint(&state, "/reptile/zhonghuadiancang/new", "url不能为空");
    }
    let message = match ReptileZhdcService::crawl(&state.db, form.url.trim()).await? {
        Some(id) => format!("书籍抓取成功，插入ID{}", id),
        None => "该目录 URL 已抓取过，请勿重复抓取".to_string(),
    };
    hint(&state, "/reptile/zhonghuadiancang/new", &message)
}

async fn book(
    State(state): State<Arc<AppState>>,
    session: OptionalSession,
    Path(id): Path<i32>,
) -> AppResult<Response> {
    let session = require_session(session)?;
    let book = match ReptileZhdcService::find_book(&state.db, id).await? {
        Some(book) => book,
        None => return hint(&state, "/reptile/zhonghuadiancang", "查无此书籍"),
    };
    let chapters = ReptileZhdcService::chapters(&state.db, id).await?;
    let mut data = Map::new();
    data.insert("book".into(), serde_json::to_value(book)?);
    data.insert("chapters".into(), serde_json::to_value(chapters)?);
    let html = render_page(
        &state.db,
        "zhdc/book.html",
        data,
        &session,
        &state.config.base_url,
    )
    .await?;
    Ok(Html(html).into_response())
}

async fn publish_book(
    State(state): State<Arc<AppState>>,
    session: OptionalSession,
    Path(id): Path<i32>,
) -> AppResult<Response> {
    let session = require_session(session)?;
    ReptileZhdcService::publish_book(&state.db, id, session.admin.id).await?;
    hint(
        &state,
        "/reptile/zhonghuadiancang",
        &format!("书籍ID：{} 发布成功!", id),
    )
}

#[derive(Debug, Deserialize)]
struct SelectedBooksForm {
    #[serde(default)]
    del_ids: String,
}

async fn publish_books(
    State(state): State<Arc<AppState>>,
    session: OptionalSession,
    Form(form): Form<SelectedBooksForm>,
) -> AppResult<Response> {
    let session = require_session(session)?;
    let ids = parse_selected_book_ids(&form.del_ids)?;
    if ids.is_empty() {
        return hint(&state, "/reptile/zhonghuadiancang", "请先勾选要发布的书籍");
    }

    let mut published = 0;
    let mut failures = Vec::new();
    for id in ids {
        match ReptileZhdcService::publish_book(&state.db, id, session.admin.id).await {
            Ok(()) => published += 1,
            Err(error) => failures.push(format!("ID {}：{}", id, error)),
        }
    }

    let message = if failures.is_empty() {
        format!("整本发布完成，成功发布{}本书籍", published)
    } else {
        format!(
            "批量发布完成：成功{}本，失败{}本。{}",
            published,
            failures.len(),
            failures.join("；")
        )
    };
    hint(&state, "/reptile/zhonghuadiancang", &message)
}

async fn delete_books(
    State(state): State<Arc<AppState>>,
    session: OptionalSession,
    Form(form): Form<SelectedBooksForm>,
) -> AppResult<Response> {
    require_session(session)?;
    let ids = parse_selected_book_ids(&form.del_ids)?;
    if ids.is_empty() {
        return hint(&state, "/reptile/zhonghuadiancang", "请先勾选要删除的书籍");
    }

    let mut deleted = 0;
    for id in ids {
        deleted += ReptileZhdcService::delete(&state.db, id).await?;
    }
    hint(
        &state,
        "/reptile/zhonghuadiancang",
        &format!("批量删除完成，共删除{}条数据", deleted),
    )
}

fn parse_selected_book_ids(raw_ids: &str) -> AppResult<Vec<i32>> {
    let mut seen = HashSet::new();
    raw_ids
        .split(',')
        .filter(|raw| !raw.trim().is_empty())
        .map(|raw| {
            raw.trim()
                .parse::<i32>()
                .map_err(|_| crate::error::AppError::Validation("书籍 ID 格式无效".into()))
        })
        .collect::<AppResult<Vec<_>>>()
        .map(|ids| ids.into_iter().filter(|id| seen.insert(*id)).collect())
}

async fn publish_chapter(
    State(state): State<Arc<AppState>>,
    session: OptionalSession,
    Path(id): Path<i32>,
) -> AppResult<Response> {
    let session = require_session(session)?;
    let book_id = ReptileZhdcService::publish_chapter(&state.db, id, session.admin.id).await?;
    hint(
        &state,
        &format!("/reptile/zhonghuadiancang/book/{}", book_id),
        &format!("章节ID：{} 发布成功!", id),
    )
}

async fn delete(
    State(state): State<Arc<AppState>>,
    session: OptionalSession,
    Path(id): Path<i32>,
) -> AppResult<Response> {
    require_session(session)?;
    let deleted = ReptileZhdcService::delete(&state.db, id).await?;
    hint(
        &state,
        "/reptile/zhonghuadiancang",
        &format!("ID{},删除了{}条数据", id, deleted),
    )
}

fn hint(state: &AppState, jump_url: &str, message: &str) -> AppResult<Response> {
    let mut data = Map::new();
    data.insert("jump_url".into(), Value::String(jump_url.into()));
    data.insert("message".into(), Value::String(message.into()));
    let html = render_single("hint.html", data, &state.config.base_url)?;
    Ok(Html(html).into_response())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selected_books_form_accepts_multiple_ids() {
        assert_eq!(parse_selected_book_ids("12,34").unwrap(), vec![12, 34]);
    }
}
