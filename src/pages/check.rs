//! 网站链接检查页面
//!
//! 一个运维小工具：给定站点首页，用广度优先（BFS）遍历站内的 `/m/` 路径，
//! 逐个请求并统计无法访问的链接数。它同时演示了「表单页面」与
//! 「异步爬取」两种典型写法。
//!
//! # 本文件用到的 Rust 概念
//!
//! - **`const MAX_DEPTH / MAX_URLS`**：`const` 在编译期求值，类型必须写明；
//!   这两个上限用来防止遍历把整个站点爬穿。
//! - **`VecDeque` 当队列**：`push_back` / `pop_front` 实现 BFS；
//!   用切片或 `Vec` 做队首删除是 O(n)，`VecDeque` 是 O(1)。
//! - **`HashSet` 去重**：`visited.insert(url)` 返回 `bool`（是否为新元素），
//!   顺便完成「已访问则跳过」的判断，一行两用。
//! - **`while let Some(x) = queue.pop_front()`**：队列空时自动结束循环。
//! - **`match` 带守卫（guard）**：`Ok(links) if depth < MAX_DEPTH` 表示
//!   「成功且还没到最大深度」，否则落到 `Ok(_)` 分支什么都不做。
//! - **`filter_map`**：`Iterator` 上「过滤 + 转换」二合一，常用于把
//!   `Option<&str>` 的可迭代结果里 `None` 丢掉。
//! - **`unwrap_or_else` / `expect`**：前者给默认值，后者断言「不可能失败」。
//! - **`&'static str` 与 `String`**：`AppError::Validation("...".to_string())`
//!   把字符串字面量转成拥有所有权的 `String`，才能放进错误枚举。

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

/// 最大遍历深度（首页为 0，逐层加一）
const MAX_DEPTH: usize = 58;
/// 单次检查最多访问的 URL 数，防止耗时过长
const MAX_URLS: usize = 500;

/// 链接检查页路由：同一路径同时支持 GET（显示表单）与 POST（执行检查）
pub fn routes() -> Router<Arc<AppState>> {
    use axum::routing::get;

    Router::new().route("/check/link", get(check_page).post(check_links))
}

/// GET /check/link - 显示检查表单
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

/// 检查表单的请求体
#[derive(Debug, Deserialize)]
pub struct CheckForm {
    /// 起始站点 URL（应当是完整的 http/https 地址）
    pub url: String,
}

/// POST /check/link - 执行链接检查并返回纯文本结果
///
/// 用 BFS 按层遍历：只跟进「同域名 + 路径含 `/m/`」的链接，
/// 每成功抓取一页就把其中的 `<a href>` 全部入队（相对路径按 `<base>` 补全）。
pub async fn check_links(
    session: OptionalSession,
    Form(form): Form<CheckForm>,
) -> AppResult<Response> {
    // 先验登录（这里不需要 db，所以没有 State 提取器）
    require_session(session)?;

    // 解析并校验起始 URL
    let start = Url::parse(form.url.trim())
        .map_err(|_| AppError::Validation("请输入完整的 http/https URL".to_string()))?;
    if !matches!(start.scheme(), "http" | "https") || start.host_str().is_none() {
        return Err(AppError::Validation(
            "请输入完整的 http/https URL".to_string(),
        ));
    }

    // 记录起始域名，后续只在这个域名内爬
    let host = start.host_str().unwrap_or_default().to_string();
    let client = reqwest::Client::builder()
        .user_agent("admin-iqbk-link-checker/1.0")
        .timeout(Duration::from_secs(15))
        .build()
        .map_err(|e| AppError::Internal(format!("创建 HTTP 客户端失败: {}", e)))?;

    // BFS 队列元素是「(URL, 深度)」，HashSet 记录已访问的 URL
    let mut pending = VecDeque::from([(start, 0usize)]);
    let mut visited = HashSet::new();
    let mut failed = 0usize;

    while let Some((url, depth)) = pending.pop_front() {
        // 超过总数上限，或这条 URL 已经访问过 → 跳过
        if visited.len() >= MAX_URLS || !visited.insert(url.clone()) {
            continue;
        }

        match get_all_urls(&client, &url).await {
            // 抓取成功且未到深度上限：把同域的 `/m/` 链接入队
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
            // 抓到但已达深度上限：不再深入
            Ok(_) => {}
            // 抓取失败：计数并记日志，不中断整体检查
            Err(error) => {
                failed += 1;
                tracing::warn!(url = %url, %error, "链接检查失败");
            }
        }
    }

    // 结果直接以纯文本 HTML 返回，简单直观
    Ok(Html(format!(
        "检查完成：共检查 {} 个 URL，发现 {} 个无法访问的链接。",
        visited.len(),
        failed
    ))
    .into_response())
}

/// 抓取一个页面并解析出其中的全部链接
///
/// 返回值是 `Result<_, reqwest::Error>`（而不是 `AppResult`），
/// 这样调用方可以用 `Err` 分支单独统计「抓取失败」的数量。
async fn get_all_urls(client: &reqwest::Client, url: &Url) -> Result<HashSet<Url>, reqwest::Error> {
    let html = client
        .get(url.clone())
        .send()
        .await?
        .error_for_status()? // 4xx/5xx 也视为失败
        .text()
        .await?;
    let document = Document::from(html.as_str());
    // 若页面声明了 <base href>，相对链接要基于它解析；否则基于站点根
    let base = document
        .find(Name("base"))
        .filter_map(|node| node.attr("href"))
        .find_map(|href| url.join(href).ok())
        .unwrap_or_else(|| url.join("/").expect("URL origin must be valid"));

    // 把所有 <a href> 解析成绝对 URL，解析失败的直接丢弃（filter_map 会跳过 None）
    Ok(document
        .find(Name("a"))
        .filter_map(|node| node.attr("href"))
        .filter_map(|href| base.join(href).ok())
        .collect())
}
