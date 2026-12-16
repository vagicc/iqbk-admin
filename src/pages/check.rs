//! 网站链接检查页面

use axum::extract::State;
use axum::response::{Html, IntoResponse, Response};
use axum::{Form, Router};
use select::document::Document;
use select::predicate::Name;
use serde::Deserialize;
use serde_json::Map;
use std::collections::{HashSet, VecDeque};
use std::sync::Arc;
use std::time::Duration;
use url::Url;

use crate::error::{AppError, AppResult};
use crate::middleware::session::OptionalSession;
use crate::pages::require_session;
use crate::template::render_page;
use crate::AppState;

const MAX_DEPTH: usize = 58;
const MAX_URLS: usize = 500;

pub fn routes() -> Router<Arc<AppState>> {
    use axum::routing::get;

    Router::new().route("/check/link", get(check_page).post(check_links))
}

pub async fn check_page(
    State(state): State<Arc<AppState>>,
    session: OptionalSession,
) -> AppResult<Response> {
    let session = require_session(session)?;
    let html = render_page(
        &state.db,
        "check/link.html",
        Map::new(),
        &session,
        &state.config.base_url,
    )
    .await?;
    Ok(Html(html).into_response())
}

#[derive(Debug, Deserialize)]
pub struct CheckForm {
    pub url: String,
}

pub async fn check_links(
    session: OptionalSession,
    Form(form): Form<CheckForm>,
) -> AppResult<Response> {
    require_session(session)?;

    let start = Url::parse(form.url.trim())
        .map_err(|_| AppError::Validation("请输入完整的 http/https URL".to_string()))?;
    if !matches!(start.scheme(), "http" | "https") || start.host_str().is_none() {
        return Err(AppError::Validation(
            "请输入完整的 http/https URL".to_string(),
        ));
    }

    let host = start.host_str().unwrap_or_default().to_string();
    let client = reqwest::Client::builder()
        .user_agent("admin-iqbk-link-checker/1.0")
        .timeout(Duration::from_secs(15))
        .build()
        .map_err(|e| AppError::Internal(format!("创建 HTTP 客户端失败: {}", e)))?;

    let mut pending = VecDeque::from([(start, 0usize)]);
    let mut visited = HashSet::new();
    let mut failed = 0usize;

    while let Some((url, depth)) = pending.pop_front() {
        if visited.len() >= MAX_URLS || !visited.insert(url.clone()) {
            continue;
        }

        match get_all_urls(&client, &url).await {
            Ok(links) if depth < MAX_DEPTH => {
                for link in links {
                    if link.host_str() == Some(host.as_str())
                        && link.path().contains("/m/")
                        && !visited.contains(&link)
                    {
                        pending.push_back((link, depth + 1));
                    }
                }
            }
            Ok(_) => {}
            Err(error) => {
                failed += 1;
                tracing::warn!(url = %url, %error, "链接检查失败");
            }
        }
    }

    Ok(Html(format!(
        "检查完成：共检查 {} 个 URL，发现 {} 个无法访问的链接。",
        visited.len(),
        failed
    ))
    .into_response())
}

async fn get_all_urls(client: &reqwest::Client, url: &Url) -> Result<HashSet<Url>, reqwest::Error> {
    let html = client
        .get(url.clone())
        .send()
        .await?
        .error_for_status()?
        .text()
        .await?;
    let document = Document::from(html.as_str());
    let base = document
        .find(Name("base"))
        .filter_map(|node| node.attr("href"))
        .find_map(|href| url.join(href).ok())
        .unwrap_or_else(|| url.join("/").expect("URL origin must be valid"));

    Ok(document
        .find(Name("a"))
        .filter_map(|node| node.attr("href"))
        .filter_map(|href| base.join(href).ok())
        .collect())
}
