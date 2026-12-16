//! 操作日志页面 (菜单"操作日志"，路径 /record/index)

use axum::extract::{Path, State};
use axum::response::{Html, IntoResponse, Response};
use axum::Router;
use serde_json::{json, Map, Value};
use std::sync::Arc;

use crate::common::pager::PageParams;
use crate::error::AppResult;
use crate::middleware::session::OptionalSession;
use crate::pages::require_session;
use crate::services::record::RecordService;
use crate::template::render_page;
use crate::AppState;

/// 操作日志页面路由
pub fn routes() -> Router<Arc<AppState>> {
    use axum::routing::get;

    Router::new()
        .route("/record/index", get(list_first))
        .route("/record/index/{page}", get(list_page))
}

pub async fn list_first(
    State(state): State<Arc<AppState>>,
    session: OptionalSession,
) -> AppResult<Response> {
    list_impl(state, session, 1).await
}

pub async fn list_page(
    State(state): State<Arc<AppState>>,
    session: OptionalSession,
    Path(page): Path<u32>,
) -> AppResult<Response> {
    list_impl(state, session, page).await
}

async fn list_impl(
    state: Arc<AppState>,
    session: OptionalSession,
    page: u32,
) -> AppResult<Response> {
    let session = require_session(session)?;

    let params = PageParams {
        page,
        per_page: state.config.per_page,
    };
    let paged = RecordService::list(&state.db, &params).await?;

    let list: Vec<Value> = paged
        .items
        .iter()
        .map(|r| {
            json!({
                "id": r.id,
                "table_name": r.table_name,
                "table_id": r.table_id,
                "username": r.username,
                "action": r.action,
                "record_time": r.record_time,
                "ip": r.ip,
            })
        })
        .collect();

    let mut data = Map::new();
    data.insert("list_len".to_string(), json!(paged.total));
    data.insert("list".to_string(), json!(list));
    data.insert(
        "pages".to_string(),
        json!(params.page_links(&state.config.base_url, "record/index", paged.total)),
    );

    let html = render_page(
        &state.db,
        "record/list.html",
        data,
        &session,
        &state.config.base_url,
    )
    .await?;
    Ok(Html(html).into_response())
}
