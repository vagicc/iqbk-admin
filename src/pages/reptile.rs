//! 中华典藏爬虫页面
//!
//! 后台的「爬虫管理」界面：录入目录 URL 抓书 → 查看抓到的章节 → 整本/单章发布
//! 到正式表 → 批量删除。真正的抓取与发布逻辑都在
//! `services::reptile_zhdc`，本文件只负责表单、跳转与提示。
//!
//! # 本文件用到的 Rust 概念
//!
//! - **`Option::as_deref` + `match`**：把查询串里的 `"true"/"false"` 字符串
//!   转成 `Option<bool>`（其它值一律视为「不过滤」）。
//! - **`PageParams::new(page, per_page)`**：关联函数式构造分页参数。
//! - **`serde_json::to_value(...)?`**：把实现了 `Serialize` 的 Model/Vec
//!   直接转成模板可用的 `Value`；`?` 会把序列化错误转成 `AppError`。
//! - **`String::from` 的简写 `"key".into()`**：`into()` 依赖目标类型的
//!   `From` 实现，这里目标类型是 `String`。
//! - **`collect::<AppResult<Vec<_>>>()`**：把「一组 `Result`」收集成
//!   「一个 `Result<Vec<_>>`」，任一项失败则整体失败（短路）。
//! - **`HashSet` 去重**：`filter(|id| seen.insert(*id))` 利用 `insert` 的返回值
//!   过滤重复 ID，保证批量操作不会重复执行。
//! - **`match Result` 汇总失败**：批量发布时把 `Err` 收集成字符串列表，
//!   最后统一展示「成功几本、失败几本及原因」。
//! - **`#[cfg(test)] mod tests` + `use super::*`**：测试模块可以访问父模块的
//!   私有函数，这里直接测 `parse_selected_book_ids`。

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

/// 爬虫页面路由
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

/// GET /reptile/test - 连通性测试页
async fn test_html(session: OptionalSession) -> AppResult<Response> {
    require_session(session)?;
    Ok(Html("这里用来测试HTML").into_response())
}

/// GET /reptile/test/zhonghuadiancang - 抓取一个固定章节做解析测试（不入库）
async fn test_zhdc(session: OptionalSession) -> AppResult<Response> {
    require_session(session)?;
    ReptileZhdcService::test_chapter().await?;
    Ok(Html("这里用来测试HTML").into_response())
}

/// 爬虫列表页的查询参数
#[derive(Debug, Deserialize)]
pub struct ZhdcQuery {
    /// 书名模糊搜索
    pub book_name: Option<String>,
    /// 发布状态（"true" / "false"）
    pub is_published: Option<String>,
}

/// GET /reptile/zhonghuadiancang - 列表第 1 页
async fn list_first(
    State(state): State<Arc<AppState>>,
    session: OptionalSession,
    Query(query): Query<ZhdcQuery>,
) -> AppResult<Response> {
    list_impl(state, session, 1, query).await
}

/// GET /reptile/zhonghuadiancang/{page} - 列表第 N 页
async fn list_page(
    State(state): State<Arc<AppState>>,
    session: OptionalSession,
    Path(page): Path<u32>,
    Query(query): Query<ZhdcQuery>,
) -> AppResult<Response> {
    list_impl(state, session, page, query).await
}

/// 列表的公共实现
async fn list_impl(
    state: Arc<AppState>,
    session: OptionalSession,
    page: u32,
    query: ZhdcQuery,
) -> AppResult<Response> {
    let session = require_session(session)?;
    // 只有明确的 "true"/"false" 才过滤，其它值（含 None）都表示「不限」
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
    // Model 已经实现 Serialize，可以直接转成模板用的 Value
    data.insert("list".into(), serde_json::to_value(paged.items)?);
    data.insert(
        "pages".into(),
        json!(params.page_links(
            &state.config.base_url,
            "reptile/zhonghuadiancang",
            paged.total
        )),
    );
    // 回填筛选条件，翻页时不丢失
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

/// GET /reptile/zhonghuadiancang/new - 新增抓取任务的表单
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

/// 「新增抓取」表单
#[derive(Debug, Deserialize)]
pub struct NewForm {
    /// 目录页 URL
    pub url: String,
}

/// POST /reptile/zhonghuadiancang/new - 执行抓取
async fn create(
    State(state): State<Arc<AppState>>,
    session: OptionalSession,
    Form(form): Form<NewForm>,
) -> AppResult<Response> {
    require_session(session)?;
    if form.url.trim().is_empty() {
        return hint(&state, "/reptile/zhonghuadiancang/new", "url不能为空");
    }
    // Some(id) = 新抓的书；None = 该 URL 之前抓过，跳过
    let message = match ReptileZhdcService::crawl(&state.db, form.url.trim()).await? {
        Some(id) => format!("书籍抓取成功，插入ID{}", id),
        None => "该目录 URL 已抓取过，请勿重复抓取".to_string(),
    };
    hint(&state, "/reptile/zhonghuadiancang/new", &message)
}

/// GET /reptile/zhonghuadiancang/book/{id} - 书籍详情与章节列表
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

/// GET /reptile/zhonghuadiancang/publish/{id} - 整本发布
async fn publish_book(
    State(state): State<Arc<AppState>>,
    session: OptionalSession,
    Path(id): Path<i32>,
) -> AppResult<Response> {
    let session = require_session(session)?;
    // 用当前登录管理员的 ID 作为「创建人」
    ReptileZhdcService::publish_book(&state.db, id, session.admin.id).await?;
    hint(
        &state,
        "/reptile/zhonghuadiancang",
        &format!("书籍ID：{} 发布成功!", id),
    )
}

/// 批量操作（发布 / 删除）共用的表单：逗号分隔的书籍 ID
#[derive(Debug, Deserialize)]
struct SelectedBooksForm {
    /// 逗号分隔的 ID 列表（字段名沿用旧模板的 `del_ids`）
    #[serde(default)]
    del_ids: String,
}

/// POST /reptile/zhonghuadiancang/publish - 批量整本发布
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

    // 逐本发布：成功计数，失败记录原因，最后一并反馈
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

/// POST /reptile/zhonghuadiancang/del - 批量删除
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

/// 解析逗号分隔的书籍 ID 串：去空、校验数字、按顺序去重
///
/// 返回 `AppResult<Vec<i32>>`：只要有一个片段不是整数就整体报错，
/// 避免「静默跳过」导致用户以为全部操作成功。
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
        // 把迭代器里的 Result 收集成一个 Result<Vec<_>>（短路语义）
        .collect::<AppResult<Vec<_>>>()
        // `seen.insert` 返回 false 表示重复，于是被 filter 丢掉
        .map(|ids| ids.into_iter().filter(|id| seen.insert(*id)).collect())
}

/// GET /reptile/zhonghuadiancang/chapter/publish/{id} - 单章发布
async fn publish_chapter(
    State(state): State<Arc<AppState>>,
    session: OptionalSession,
    Path(id): Path<i32>,
) -> AppResult<Response> {
    let session = require_session(session)?;
    let book_id = ReptileZhdcService::publish_chapter(&state.db, id, session.admin.id).await?;
    // 发布完成后跳到该书详情页（而不是列表页），方便继续操作其他章节
    hint(
        &state,
        &format!("/reptile/zhonghuadiancang/book/{}", book_id),
        &format!("章节ID：{} 发布成功!", id),
    )
}

/// GET /reptile/zhonghuadiancang/del/{id} - 删除单本书（含章节）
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

/// 渲染提示页（3 秒后自动跳转），失败时把 `AppError` 转成响应
fn hint(state: &AppState, jump_url: &str, message: &str) -> AppResult<Response> {
    let mut data = Map::new();
    data.insert("jump_url".into(), Value::String(jump_url.into()));
    data.insert("message".into(), Value::String(message.into()));
    let html = render_single("hint.html", data, &state.config.base_url)?;
    Ok(Html(html).into_response())
}

/// 单元测试：验证 ID 串解析（不触网、不连库）
#[cfg(test)]
mod tests {
    use super::*;

    /// 多个 ID 应被正确拆分
    #[test]
    fn selected_books_form_accepts_multiple_ids() {
        assert_eq!(parse_selected_book_ids("12,34").unwrap(), vec![12, 34]);
    }
}
