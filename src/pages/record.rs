//! 操作日志页面（菜单「操作日志」，路径 `/record/index`）
//!
//! 渲染后台的操作日志列表。与其他列表页的写法一致：分页取数据 →
//! 把 Model 转成模板需要的 JSON → 调 `render_page` 套框架页。
//! 区别是本页只有「查看」，没有增删改。
//!
//! # 本文件用到的 Rust 概念
//!
//! - **两个路由共用一份实现**：`/record/index` 与 `/record/index/{page}`
//!   分别由 `list_first` / `list_page` 接收，最终都调用 `list_impl`，
//!   差别只是页码从常量 1 还是从路径参数来。
//! - **`Path<u32>`**：路径里的页码按无符号整数解析。
//! - **`json!` 宏**：把 Rust 表达式直接构造成 `serde_json::Value`，
//!   比手写 `Value::Object(...)` 简短得多。
//! - **`iter().map(...).collect()`**：把 `Vec<Model>` 映射成 `Vec<Value>`；
//!   这里用 `iter()` 是因为后面的 `json!` 会借用字段，不需要移动所有权。
//! - **`PageParams { .. }` 结构体字面量**：直接给出字段值来构造分页参数。
//! - **`params.page_links(...)`**：根据总条数生成分页链接 HTML 片段。
//! - **`data.insert(key.to_string(), value)`**：模板上下文的键必须是 `String`。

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

/// GET /record/index - 第一页
pub async fn list_first(
    State(state): State<Arc<AppState>>,
    session: OptionalSession,
) -> AppResult<Response> {
    list_impl(state, session, 1).await
}

/// GET /record/index/{page} - 指定页码
pub async fn list_page(
    State(state): State<Arc<AppState>>,
    session: OptionalSession,
    Path(page): Path<u32>,
) -> AppResult<Response> {
    list_impl(state, session, page).await
}

/// 列表渲染的公共实现
///
/// 把 `Arc<AppState>` 按值传进来（而不是引用），是因为 `state` 在这里
/// 会被多次借用且生命周期跨越 `.await`，直接持有 `Arc` 最省事。
async fn list_impl(
    state: Arc<AppState>,
    session: OptionalSession,
    page: u32,
) -> AppResult<Response> {
    // 未登录 → 302 到 /login
    let session = require_session(session)?;

    // 分页参数：页码来自路径，每页条数取配置
    let params = PageParams {
        page,
        per_page: state.config.per_page,
    };
    let paged = RecordService::list(&state.db, &params).await?;

    // 数据库 Model → 模板用的 JSON 数组（字段名即模板变量名）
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

    // 组装模板上下文
    let mut data = Map::new();
    data.insert("list_len".to_string(), json!(paged.total));
    data.insert("list".to_string(), json!(list));
    data.insert(
        "pages".to_string(),
        json!(params.page_links(&state.config.base_url, "record/index", paged.total)),
    );

    // 渲染并套上后台框架页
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
