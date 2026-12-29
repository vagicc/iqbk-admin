//! 角色管理页面
//!
//! 角色页比管理员页多一件事：编辑时要渲染「权限复选框列表」，
//! 并标出哪些权限已勾选（`is_checked`），所以需要额外查询 `rights` 表。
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
//!
//! # 本文件用到的 Rust 概念
//!
//! - **`impl RoleForm { fn rights_vec(&self) }`**：给「表单结构体」加一个方法，
//!   把「解析逗号串」的逻辑集中到一处，避免在两个 handler 里重复。
//! - **`split(',').filter_map(|s| s.trim().parse::<i32>().ok()).collect()`**：
//!   字符串 → 迭代器 → 过滤掉解析失败的项 → 收集成 `Vec<i32>`，
//!   这是 Rust 处理「宽松输入」的标准套路，非法值被静默跳过而不会 panic。
//! - **`#[serde(default)]`**：字段缺失时用 `Default` 值填充，表单可以少传字段。
//! - **`checked.contains(&r.right_id)`**：切片线性查找，用来生成复选框的选中状态。
//! - **`&[]` 作为空切片字面量**：新增页没有已选权限，直接传一个空切片。
//! - **`for id in ids { let _ = ... }`**：批量删除时逐个执行并忽略错误，
//!   保证「删不掉的 ID」不会中断整批操作。
//! - **`match Option` 提前返回**：查不到角色就渲染提示页并跳回列表。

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

/// GET /role/index - 列表第 1 页
pub async fn list_first(
    State(state): State<Arc<AppState>>,
    session: OptionalSession,
) -> AppResult<Response> {
    list_impl(state, session, 1).await
}

/// GET /role/index/{page} - 列表第 N 页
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
    let paged = RoleService::list(&state.db, &params).await?;

    // `rights` 是 Option<Vec<i32>>，json! 会序列化成数组或 null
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

/// GET /role/create - 新增表单
///
/// 新增时没有任何权限被勾选，所以给 `all_rights_json` 传空切片。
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

/// 角色表单（新增与修改共用）
#[derive(Debug, Deserialize)]
pub struct RoleForm {
    /// 角色名
    pub name: String,
    /// 角色默认配置
    #[serde(default)]
    pub default: String,
    /// 逗号分隔的权限 ID，如 "1,2,3"
    #[serde(default)]
    pub rights: String,
}

impl RoleForm {
    /// 把逗号字符串转成 Vec<i32>
    ///
    /// `parse::<i32>()` 返回 `Result`，`.ok()` 转成 `Option`，
    /// 再被 `filter_map` 丢掉 `None`——非法输入被静默忽略。
    fn rights_vec(&self) -> Vec<i32> {
        self.rights
            .split(',')
            .filter_map(|s| s.trim().parse::<i32>().ok())
            .collect()
    }
}

/// POST /role/create - 提交新增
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

/// GET /role/edit/{id} - 修改表单（权限列表带勾选状态）
pub async fn edit_page(
    State(state): State<Arc<AppState>>,
    session: OptionalSession,
    Path(id): Path<i32>,
) -> AppResult<Response> {
    let session = require_session(session)?;

    // 角色不存在时给提示页，而不是 500
    let role = match RoleService::find_by_id(&state.db, id).await? {
        Some(r) => r,
        None => return Ok(hint_page(&state, "/role/index", "查无此数据: roles 表")),
    };

    // `clone()` 是因为后面 `json!` 还要再用一次 `role.rights`（借用与所有权分离）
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

/// POST /role/edit/{id} - 提交修改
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

/// GET /role/delete/{id} - 删除单个角色后跳回列表
pub async fn do_delete(
    State(state): State<Arc<AppState>>,
    session: OptionalSession,
    Path(id): Path<i32>,
) -> AppResult<Response> {
    let _session = require_session(session)?;

    // 忽略「不存在」的错误，与旧项目行为一致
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

/// POST /role/delete - 批量删除（列表页的「全选删除」按钮）
pub async fn do_batch_delete(
    State(state): State<Arc<AppState>>,
    session: OptionalSession,
    Form(form): Form<BatchDeleteForm>,
) -> AppResult<Response> {
    let _session = require_session(session)?;

    // 同样是「宽松解析」：非法片段直接跳过
    let ids: Vec<i32> = form
        .del_ids
        .split(',')
        .filter_map(|s| s.trim().parse::<i32>().ok())
        .collect();

    // 逐个删除，某个失败不影响其余（`let _` 丢弃 Result）
    for id in ids {
        let _ = RoleService::delete(&state.db, id).await;
    }

    Ok(Redirect::to("/role/index").into_response())
}

// =============================================================================
// 内部辅助
// =============================================================================

/// 查询所有权限，并标记哪些已被选中
///
/// `checked` 是当前角色已拥有的权限 ID 列表，用来渲染复选框的 `checked` 属性。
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
