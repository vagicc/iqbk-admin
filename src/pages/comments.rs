//! 评论后台页面
//!
//! 评论是「多态」数据：`target_type = 1` 表示书籍评论、`2` 表示文章评论，
//! `target_id` 指向对应表的记录。列表页因此要额外查一次「目标标题」，
//! 否则页面上只能看到一个孤立的数字 ID。审核、置顶、编辑、删除都通过
//! POST 表单提交，处理完跳回列表。
//!
//! # 本文件用到的 Rust 概念
//!
//! - **`#[derive(Debug, Default, Deserialize)]`**：查询参数结构体的字段全为
//!   `Option`，`Default` 让它「什么都没传」时也能构造出来（axum 需要）。
//! - **`i32::try_from(i64).ok()`**：可能越界的窄化转换，用 `try_from` 而不是
//!   `as`，失败时得到 `None` 而不会静默截断。
//! - **`HashMap::get(&id).cloned()`**：先查再克隆，`Option<String>` 链上再
//!   `unwrap_or_else` 给出兜底文案（如「书籍已删除」）。
//! - **`match c.target_type { 1 => ..., _ => ... }`**：`_` 是通配分支，
//!   处理「除 1 以外」的所有情况（这里即文章）。
//! - **`is_some_and(|v| ...)`**：`Option` 上「存在且满足条件」的判定，
//!   比 `map(...).unwrap_or(false)` 更直观。
//! - **`eq_ignore_ascii_case("true")`**：大小写不敏感的字符串比较。
//! - **`as_deref()`**：`Option<String>` → `Option<&str>`，便于直接比较。
//! - **`Query<CommentQuery>`**：把 `?target_type=1&status=0` 之类反序列化成结构体。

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
use crate::services::comments::{CommentListFilter, CommentService};
use crate::template::render_page;
use crate::AppState;

/// 评论页面路由
pub fn routes() -> Router<Arc<AppState>> {
    use axum::routing::{get, post};

    Router::new()
        .route("/comments/index", get(list_first))
        // 带尾斜杠的写法也注册一份，避免旧模板里的链接 404
        .route("/comments/index/", get(list_first))
        .route("/comments/index/{page}", get(list_page))
        .route("/comments/status/{target_type}/{id}", post(do_status))
        .route("/comments/top/{target_type}/{id}", post(do_top))
        .route("/comments/edit/{target_type}/{id}", post(do_edit))
        .route(
            "/comments/delete/{target_type}/{id}",
            post(do_delete).get(do_delete_get),
        )
}

/// 列表页的查询参数（全部可选，未传则不过滤）
#[derive(Debug, Default, Deserialize)]
pub struct CommentQuery {
    /// 目标类型：1=书籍, 2=文章
    pub target_type: Option<i16>,
    /// 目标记录 ID
    pub target_id: Option<i64>,
    /// 审核状态
    pub status: Option<i16>,
    /// 内容关键字
    pub keyword: Option<String>,
}

/// GET /comments/index - 列表第 1 页
pub async fn list_first(
    State(state): State<Arc<AppState>>,
    session: OptionalSession,
    Query(query): Query<CommentQuery>,
) -> AppResult<Response> {
    list_impl(state, session, 1, query).await
}

/// GET /comments/index/{page} - 列表第 N 页
pub async fn list_page(
    State(state): State<Arc<AppState>>,
    session: OptionalSession,
    Path(page): Path<u32>,
    Query(query): Query<CommentQuery>,
) -> AppResult<Response> {
    list_impl(state, session, page, query).await
}

/// 列表的公共实现
async fn list_impl(
    state: Arc<AppState>,
    session: OptionalSession,
    page: u32,
    query: CommentQuery,
) -> AppResult<Response> {
    let session = require_session(session)?;
    let params = PageParams {
        page,
        per_page: state.config.per_page,
    };
    // `clone()` 是因为后面组装「回填查询条件」时还要再用一次 keyword
    let filter = CommentListFilter {
        target_type: query.target_type,
        target_id: query.target_id,
        status: query.status,
        keyword: query.keyword.clone(),
    };
    let paged = CommentService::list(&state.db, &params, Some(filter)).await?;

    // 批量读取目标标题，避免在模板里只显示一个孤立的目标 ID。
    // 先按类型把本页涉及的目标 ID 收集成两个 Vec（越界的 ID 直接丢弃）
    let book_ids: Vec<i32> = paged
        .items
        .iter()
        .filter(|c| c.target_type == 1)
        .filter_map(|c| i32::try_from(c.target_id).ok())
        .collect();
    let article_ids: Vec<i32> = paged
        .items
        .iter()
        .filter(|c| c.target_type == 2)
        .filter_map(|c| i32::try_from(c.target_id).ok())
        .collect();
    // 每种类型只查一次数据库（返回 id -> 标题 的映射）
    let book_titles = CommentService::target_titles(&state.db, 1, &book_ids).await?;
    let article_titles = CommentService::target_titles(&state.db, 2, &article_ids).await?;

    let list: Vec<Value> = paged
        .items
        .iter()
        .map(|c| {
            let target_id = i32::try_from(c.target_id).ok();
            // 目标标题：书籍与文章各自查表，查不到说明原记录已删除
            let target_title = match c.target_type {
                1 => target_id
                    .and_then(|id| book_titles.get(&id).cloned())
                    .unwrap_or_else(|| "书籍已删除".to_string()),
                _ => target_id
                    .and_then(|id| article_titles.get(&id).cloned())
                    .unwrap_or_else(|| "文章已删除".to_string()),
            };
            // 后台对应的编辑页链接
            let target_url = match c.target_type {
                1 => format!("/book/edit/{}", c.target_id),
                _ => format!("/article/edit/{}", c.target_id),
            };
            json!({
                "id": c.id,
                "target_type": c.target_type,
                "target_type_name": if c.target_type == 1 { "书籍" } else { "文章" },
                "target_id": c.target_id,
                "target_title": target_title,
                "target_url": target_url,
                "root_id": c.root_id,
                "parent_id": c.parent_id,
                "username": c.username,
                "reply_username": c.reply_username,
                "content": c.content,
                "rating": c.rating,
                "like_count": c.like_count,
                "reply_count": c.reply_count,
                "status": c.status,
                "is_top": c.is_top,
                "ip_location": c.ip_location,
                "create_time": c.create_time,
            })
        })
        .collect();

    let mut data = Map::new();
    data.insert("list_len".to_string(), json!(paged.total));
    data.insert("list".to_string(), json!(list));
    data.insert(
        "pages".to_string(),
        json!(params.page_links(&state.config.base_url, "comments/index", paged.total)),
    );
    // 把筛选条件回填到表单，翻页时不会丢失条件
    data.insert(
        "get".to_string(),
        json!({
            "target_type": query.target_type,
            "target_id": query.target_id,
            "status": query.status,
            "keyword": query.keyword,
        }),
    );

    let html = render_page(
        &state.db,
        "comments/list.html",
        data,
        &session,
        &state.config.base_url,
    )
    .await?;
    Ok(Html(html).into_response())
}

/// 审核状态表单
#[derive(Debug, Deserialize)]
pub struct StatusForm {
    /// 新的审核状态
    pub status: i16,
}

/// POST /comments/status/{target_type}/{id} - 修改审核状态
pub async fn do_status(
    State(state): State<Arc<AppState>>,
    session: OptionalSession,
    Path((target_type, id)): Path<(i16, i64)>,
    Form(form): Form<StatusForm>,
) -> AppResult<Response> {
    require_session(session)?;
    CommentService::set_status(&state.db, target_type, id, form.status).await?;
    Ok(Redirect::to("/comments/index").into_response())
}

/// 置顶表单
#[derive(Debug, Deserialize)]
pub struct TopForm {
    /// 原始字符串形式的值（"1" / "true" 视为置顶）
    #[serde(default)]
    pub is_top: Option<String>,
}

/// POST /comments/top/{target_type}/{id} - 设置/取消置顶
pub async fn do_top(
    State(state): State<Arc<AppState>>,
    session: OptionalSession,
    Path((target_type, id)): Path<(i16, i64)>,
    Form(form): Form<TopForm>,
) -> AppResult<Response> {
    require_session(session)?;
    // `as_deref` 转成 Option<&str>；`is_some_and` 判断「有值且等于真值」
    let is_top = form
        .is_top
        .as_deref()
        .is_some_and(|v| v == "1" || v.eq_ignore_ascii_case("true"));
    CommentService::set_top(&state.db, target_type, id, is_top).await?;
    Ok(Redirect::to("/comments/index").into_response())
}

/// 编辑评论内容表单
#[derive(Debug, Deserialize)]
pub struct EditForm {
    /// 新的评论正文
    pub content: String,
}

/// POST /comments/edit/{target_type}/{id} - 修改评论内容
pub async fn do_edit(
    State(state): State<Arc<AppState>>,
    session: OptionalSession,
    Path((target_type, id)): Path<(i16, i64)>,
    Form(form): Form<EditForm>,
) -> AppResult<Response> {
    require_session(session)?;
    CommentService::update_content(&state.db, target_type, id, &form.content).await?;
    Ok(Redirect::to("/comments/index").into_response())
}

/// POST /comments/delete/{target_type}/{id} - 删除评论
pub async fn do_delete(
    State(state): State<Arc<AppState>>,
    session: OptionalSession,
    Path((target_type, id)): Path<(i16, i64)>,
) -> AppResult<Response> {
    require_session(session)?;
    CommentService::delete(&state.db, target_type, id).await?;
    Ok(Redirect::to("/comments/index").into_response())
}

/// GET /comments/delete/{target_type}/{id} - 兼容旧模板的 GET 删除链接
///
/// 直接复用 [`do_delete`]：提取器参数都是「按值」传的，所以可以手工构造
/// `State` / `Path` 再调用一次（`Path((a, b))` 是元组的构造写法）。
pub async fn do_delete_get(
    State(state): State<Arc<AppState>>,
    session: OptionalSession,
    Path((target_type, id)): Path<(i16, i64)>,
) -> AppResult<Response> {
    do_delete(State(state), session, Path((target_type, id))).await
}
