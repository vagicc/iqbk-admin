//! 权限管理页面
//!
//! 维护 `rights` 表（权限点 = 可访问路径）。页面结构与角色页类似，
//! 但权限点没有「多选」控件，所以表单更简单，只有名称、路径、说明三个字段。
//!
//! # 路径对照
//!
//! | 功能       | 旧项目路径              | 新项目路径               |
//! |------------|-------------------------|--------------------------|
//! | 列表       | GET /rights/index       | GET /rights/index        |
//! | 分页       | GET /rights/index/{n}   | GET /rights/index/{n}    |
//! | 新增表单   | GET /rights/create      | GET /rights/create       |
//! | 提交新增   | POST /rights/create     | POST /rights/create      |
//! | 修改表单   | GET /rights/edit/{id}   | GET /rights/edit/{id}    |
//! | 提交修改   | POST /rights/edit/{id}  | POST /rights/edit/{id}   |
//! | 删除       | GET /rights/delete/{id} | GET /rights/delete/{id}  |
//!
//! # 本文件用到的 Rust 概念
//!
//! - **`#[serde(default)]`**：可选字段缺失时补默认值（`String` 的默认值是空串）。
//! - **`non_empty(String) -> Option<String>`**：把空串归一成 `None`，
//!   这样数据库里存的是 `NULL` 而不是空字符串。
//! - **`match Option` 提前返回**：编辑页查不到记录时直接渲染提示页。
//! - **`_session`**：只用于触发登录校验，值本身不使用。
//! - **`json!` 宏**：把 Model 的字段逐个搬进模板上下文。
//! - **`Result<impl IntoResponse, AppError>`**：成功返回 HTML 或重定向，
//!   失败由 `AppError` 转成错误响应。

use axum::extract::{Path, State};
use axum::response::{Html, IntoResponse, Redirect, Response};
use axum::{Form, Router};
use serde::Deserialize;
use serde_json::{json, Map, Value};
use std::sync::Arc;

use crate::common::pager::PageParams;
use crate::error::AppResult;
use crate::middleware::session::OptionalSession;
use crate::pages::require_session;
use crate::services::rights::{CreateRightsInput, RightsService};
use crate::template::{render_page, render_single};
use crate::AppState;

/// 权限页面路由
pub fn routes() -> Router<Arc<AppState>> {
    use axum::routing::get;

    Router::new()
        .route("/rights/index", get(list_first))
        .route("/rights/index/{page}", get(list_page))
        .route("/rights/create", get(create_page).post(do_create))
        .route("/rights/edit/{id}", get(edit_page).post(do_edit))
        .route("/rights/delete/{id}", get(do_delete))
}

// =============================================================================
// 列表
// =============================================================================

/// GET /rights/index - 列表第 1 页
pub async fn list_first(
    State(state): State<Arc<AppState>>,
    session: OptionalSession,
) -> AppResult<Response> {
    list_impl(state, session, 1).await
}

/// GET /rights/index/{page} - 列表第 N 页
pub async fn list_page(
    State(state): State<Arc<AppState>>,
    session: OptionalSession,
    Path(page): Path<u32>,
) -> AppResult<Response> {
    list_impl(state, session, page).await
}

/// 列表的公共实现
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
    let paged = RightsService::list(&state.db, &params).await?;

    let list: Vec<Value> = paged
        .items
        .iter()
        .map(|r| {
            json!({
                "right_id": r.right_id,
                "right_name": r.right_name,
                "path_full": r.path_full,
                "right_detail": r.right_detail,
            })
        })
        .collect();

    let mut data = Map::new();
    data.insert("list_len".to_string(), json!(paged.total));
    data.insert("list".to_string(), json!(list));
    data.insert(
        "pages".to_string(),
        json!(params.page_links(&state.config.base_url, "rights/index", paged.total)),
    );

    let html = render_page(
        &state.db,
        "rights/rights_list.html",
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

/// GET /rights/create - 新增表单
pub async fn create_page(
    State(state): State<Arc<AppState>>,
    session: OptionalSession,
) -> AppResult<Response> {
    let session = require_session(session)?;

    let html = render_page(
        &state.db,
        "rights/rights_create.html",
        Map::new(),
        &session,
        &state.config.base_url,
    )
    .await?;
    Ok(Html(html).into_response())
}

/// 权限表单（新增与修改共用）
#[derive(Debug, Deserialize)]
pub struct RightForm {
    /// 权限名称（可空）
    #[serde(default)]
    pub right_name: String,
    /// 完整路径（必填，权限的唯一标识）
    pub path_full: String,
    /// 权限说明（可空）
    #[serde(default)]
    pub right_detail: String,
}

/// POST /rights/create - 提交新增
pub async fn do_create(
    State(state): State<Arc<AppState>>,
    session: OptionalSession,
    Form(form): Form<RightForm>,
) -> AppResult<Response> {
    let _session = require_session(session)?;

    RightsService::create(
        &state.db,
        CreateRightsInput {
            right_name: non_empty(form.right_name),
            path_full: form.path_full,
            right_detail: non_empty(form.right_detail),
        },
    )
    .await?;

    Ok(Redirect::to("/rights/index").into_response())
}

// =============================================================================
// 修改
// =============================================================================

/// GET /rights/edit/{id} - 修改表单
pub async fn edit_page(
    State(state): State<Arc<AppState>>,
    session: OptionalSession,
    Path(id): Path<i32>,
) -> AppResult<Response> {
    let session = require_session(session)?;

    // 查不到 → 提示页并跳回列表
    let right = match RightsService::find_by_id(&state.db, id).await? {
        Some(r) => r,
        None => return Ok(hint_page(&state, "/rights/index", "查无此数据: rights 表")),
    };

    let mut data = Map::new();
    data.insert(
        "edit".to_string(),
        json!({
            "right_id": right.right_id,
            "right_name": right.right_name,
            "path_full": right.path_full,
            "right_detail": right.right_detail,
        }),
    );

    let html = render_page(
        &state.db,
        "rights/rights_edit.html",
        data,
        &session,
        &state.config.base_url,
    )
    .await?;
    Ok(Html(html).into_response())
}

/// POST /rights/edit/{id} - 提交修改
///
/// 复用 `CreateRightsInput`：新增和修改需要的字段完全一样。
pub async fn do_edit(
    State(state): State<Arc<AppState>>,
    session: OptionalSession,
    Path(id): Path<i32>,
    Form(form): Form<RightForm>,
) -> AppResult<Response> {
    let _session = require_session(session)?;

    RightsService::update(
        &state.db,
        id,
        CreateRightsInput {
            right_name: non_empty(form.right_name),
            path_full: form.path_full,
            right_detail: non_empty(form.right_detail),
        },
    )
    .await?;

    Ok(Redirect::to("/rights/index").into_response())
}

// =============================================================================
// 删除
// =============================================================================

/// GET /rights/delete/{id} - 删除后跳回列表
pub async fn do_delete(
    State(state): State<Arc<AppState>>,
    session: OptionalSession,
    Path(id): Path<i32>,
) -> AppResult<Response> {
    let _session = require_session(session)?;

    // 忽略「不存在」的错误
    let _ = RightsService::delete(&state.db, id).await;
    Ok(Redirect::to("/rights/index").into_response())
}

// =============================================================================
// 内部辅助
// =============================================================================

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

/// 空字符串转 None
fn non_empty(s: String) -> Option<String> {
    if s.trim().is_empty() {
        None
    } else {
        Some(s)
    }
}
