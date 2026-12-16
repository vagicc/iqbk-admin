//! 角色管理页面
//!
//! # 路径对照
//!
//! | 功能       | 旧项目路径            | 新项目路径             |
//! |------------|-----------------------|------------------------|
//! | 列表       | GET /role/index       | GET /role/index        |
//! | 分页       | GET /role/index/{n}   | GET /role/index/{n}    |
//! | 新增表单   | GET /role/create      | GET /role/create       |
//! | 提交新增   | POST /role/create     | POST /role/create      |
//! | 修改表单   | GET /role/edit/{id}   | GET /role/edit/{id}    |
//! | 提交修改   | POST /role/edit/{id}  | POST /role/edit/{id}   |
//! | 删除       | GET /role/delete/{id} | GET /role/delete/{id}  |
//! | 批量删除   | POST /role/delete     | POST /role/delete      |
//!
//! # 表单字段说明
//!
//! 模板里权限复选框的 `name="right"`，JS 把选中的值拼成逗号字符串
//! 放进 `name="rights"` 的 hidden input 再提交，所以后端只接收 `rights` 字符串。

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
use crate::services::rights::RightsService;
use crate::services::roles::{CreateRoleInput, RoleService, UpdateRoleInput};
use crate::template::{render_page, render_single};
use crate::AppState;

/// 角色页面路由
pub fn routes() -> Router<Arc<AppState>> {
    use axum::routing::{get, post};

    Router::new()
        .route("/role/index", get(list_first))
        .route("/role/index/{page}", get(list_page))
        .route("/role/create", get(create_page).post(do_create))
        .route("/role/edit/{id}", get(edit_page).post(do_edit))
        .route("/role/delete/{id}", get(do_delete))
        .route("/role/delete", post(do_batch_delete))
}

// =============================================================================
// 列表
// =============================================================================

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
    let paged = RoleService::list(&state.db, &params).await?;

    let list: Vec<Value> = paged
        .items
        .iter()
        .map(|r| {
            json!({
                "id": r.id,
                "name": r.name,
                "default": r.default,
                "rights": r.rights,
            })
        })
        .collect();

    let mut data = Map::new();
    data.insert("list_len".to_string(), json!(paged.total));
    data.insert("list".to_string(), json!(list));
    data.insert(
        "pages".to_string(),
        json!(params.page_links(&state.config.base_url, "role/index", paged.total)),
    );

    let html = render_page(
        &state.db,
        "roles/role_list.html",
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

    let mut data = Map::new();
    data.insert("all_right".to_string(), all_rights_json(&state, &[]).await?);

    let html = render_page(
        &state.db,
        "roles/role_create.html",
        data,
        &session,
        &state.config.base_url,
    )
    .await?;
    Ok(Html(html).into_response())
}

/// 角色表单
#[derive(Debug, Deserialize)]
pub struct RoleForm {
    pub name: String,
    #[serde(default)]
    pub default: String,
    /// 逗号分隔的权限 ID，如 "1,2,3"
    #[serde(default)]
    pub rights: String,
}

impl RoleForm {
    /// 把逗号字符串转成 Vec<i32>
    fn rights_vec(&self) -> Vec<i32> {
        self.rights
            .split(',')
            .filter_map(|s| s.trim().parse::<i32>().ok())
            .collect()
    }
}

pub async fn do_create(
    State(state): State<Arc<AppState>>,
    session: OptionalSession,
    Form(form): Form<RoleForm>,
) -> AppResult<Response> {
    let _session = require_session(session)?;

    let rights = form.rights_vec();
    RoleService::create(
        &state.db,
        CreateRoleInput {
            name: form.name,
            rights,
            default: Some(form.default),
        },
    )
    .await?;

    Ok(Redirect::to("/role/index").into_response())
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

    let role = match RoleService::find_by_id(&state.db, id).await? {
        Some(r) => r,
        None => return Ok(hint_page(&state, "/role/index", "查无此数据: roles 表")),
    };

    let checked = role.rights.clone().unwrap_or_default();

    let mut data = Map::new();
    data.insert(
        "all_right".to_string(),
        all_rights_json(&state, &checked).await?,
    );
    data.insert(
        "edit".to_string(),
        json!({
            "id": role.id,
            "name": role.name,
            "default": role.default,
            "rights": role.rights,
        }),
    );

    let html = render_page(
        &state.db,
        "roles/role_edit.html",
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
    Form(form): Form<RoleForm>,
) -> AppResult<Response> {
    let _session = require_session(session)?;

    let rights = form.rights_vec();
    RoleService::update(
        &state.db,
        id,
        UpdateRoleInput {
            name: form.name,
            rights,
            default: Some(form.default),
        },
    )
    .await?;

    Ok(Redirect::to("/role/index").into_response())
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

    let _ = RoleService::delete(&state.db, id).await;
    Ok(Redirect::to("/role/index").into_response())
}

/// 批量删除表单
#[derive(Debug, Deserialize)]
pub struct BatchDeleteForm {
    /// 逗号分隔的 ID 列表，如 "1,2,3"
    #[serde(default)]
    pub del_ids: String,
}

pub async fn do_batch_delete(
    State(state): State<Arc<AppState>>,
    session: OptionalSession,
    Form(form): Form<BatchDeleteForm>,
) -> AppResult<Response> {
    let _session = require_session(session)?;

    let ids: Vec<i32> = form
        .del_ids
        .split(',')
        .filter_map(|s| s.trim().parse::<i32>().ok())
        .collect();

    for id in ids {
        let _ = RoleService::delete(&state.db, id).await;
    }

    Ok(Redirect::to("/role/index").into_response())
}

// =============================================================================
// 内部辅助
// =============================================================================

/// 查询所有权限，并标记哪些已被选中
async fn all_rights_json(state: &AppState, checked: &[i32]) -> AppResult<Value> {
    let rights = RightsService::all(&state.db).await?;
    let list: Vec<Value> = rights
        .iter()
        .map(|r| {
            json!({
                "right_id": r.right_id,
                "right_name": r.right_name,
                "path_full": r.path_full,
                "right_detail": r.right_detail,
                "is_checked": checked.contains(&r.right_id),
            })
        })
        .collect();
    Ok(json!(list))
}

/// 渲染提示页
fn hint_page(state: &AppState, jump_url: &str, message: &str) -> Response {
    let mut data = Map::new();
    data.insert("jump_url".to_string(), Value::String(jump_url.to_string()));
    data.insert("message".to_string(), Value::String(message.to_string()));

    match render_single("hint.html", data, &state.config.base_url) {
        Ok(html) => Html(html).into_response(),
        Err(e) => e.into_response(),
    }
}
