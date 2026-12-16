//! 菜单管理页面
//!
//! # 路径对照
//!
//! | 功能         | 旧项目路径                 | 新项目路径                |
//! |--------------|----------------------------|---------------------------|
//! | 顶级菜单列表 | GET /menus/index           | GET /menus/index          |
//! | 子菜单列表   | GET /menus/index/{id}      | GET /menus/index/{id}     |
//! | 新增表单     | GET /menus/create/{pid}    | GET /menus/create/{pid}   |
//! | 提交新增     | POST /menus/create/{pid}   | POST /menus/create/{pid}  |
//! | 修改表单     | GET /menus/edit/{id}       | GET /menus/edit/{id}      |
//! | 提交修改     | POST /menus/edit/{id}      | POST /menus/edit/{id}     |
//! | 删除         | GET /menus/delete/{id}     | GET /menus/delete/{id}    |
//! | 批量删除     | POST /menus/delete         | POST /menus/delete        |
//!
//! # 关于 is_show 字段
//!
//! 模板里同时存在 `hidden input name="is_show"` 和 `radio name="is_show"`，
//! 所以后端用 `String` 接收再手动解析成 bool，兼容 "true"/"false"/"1"/"0"。

use axum::extract::{Path, State};
use axum::response::{Html, IntoResponse, Redirect, Response};
use axum::{Form, Router};
use serde::Deserialize;
use serde_json::{json, Map, Value};
use std::sync::Arc;

use crate::error::AppResult;
use crate::middleware::session::OptionalSession;
use crate::pages::require_session;
use crate::services::menus::{MenuInput, MenuService};
use crate::template::{render_page, render_single};
use crate::AppState;

/// 菜单页面路由
pub fn routes() -> Router<Arc<AppState>> {
    use axum::routing::{get, post};

    Router::new()
        .route("/menus/index", get(list_root))
        .route("/menus/index/{parent_id}", get(list_page))
        .route(
            "/menus/create/{parent_id}",
            get(create_page).post(do_create),
        )
        .route("/menus/edit/{id}", get(edit_page).post(do_edit))
        .route("/menus/delete/{id}", get(do_delete))
        .route("/menus/delete", post(do_batch_delete))
}

// =============================================================================
// 列表
// =============================================================================

pub async fn list_root(
    State(state): State<Arc<AppState>>,
    session: OptionalSession,
) -> AppResult<Response> {
    list_impl(state, session, 0).await
}

pub async fn list_page(
    State(state): State<Arc<AppState>>,
    session: OptionalSession,
    Path(parent_id): Path<i32>,
) -> AppResult<Response> {
    list_impl(state, session, parent_id).await
}

async fn list_impl(
    state: Arc<AppState>,
    session: OptionalSession,
    parent_id: i32,
) -> AppResult<Response> {
    let session = require_session(session)?;

    // 父菜单信息 (面包屑用)
    let parent_data = if parent_id > 0 {
        MenuService::find_by_id(&state.db, parent_id).await?
    } else {
        None
    };

    // 管理页要显示所有菜单，不过滤 is_show
    let list = MenuService::get_parent_all(&state.db, parent_id).await?;

    let list_json: Vec<Value> = list
        .iter()
        .map(|m| {
            json!({
                "id": m.id,
                "order_by": m.order_by,
                "path_full": m.path_full,
                "name": m.name,
                "level": m.level,
                "parent": m.parent,
                "icon": m.icon,
                "department": m.department,
                "is_show": m.is_show,
            })
        })
        .collect();

    let parent_json = parent_data.map(|m| {
        json!({
            "id": m.id,
            "name": m.name,
            "path_full": m.path_full,
        })
    });

    let mut data = Map::new();
    data.insert("list".to_string(), json!(list_json));
    data.insert("parent_data".to_string(), json!(parent_json));
    data.insert("parent_id".to_string(), json!(parent_id));

    let html = render_page(
        &state.db,
        "menus/menus_list.html",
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
    Path(parent_id): Path<i32>,
) -> AppResult<Response> {
    let session = require_session(session)?;

    let mut data = Map::new();
    data.insert("department".to_string(), level1_json(&state).await?);
    data.insert("menus".to_string(), left_menus_json(&state).await?);
    data.insert("parent_id".to_string(), json!(parent_id));

    let html = render_page(
        &state.db,
        "menus/menus_create.html",
        data,
        &session,
        &state.config.base_url,
    )
    .await?;
    Ok(Html(html).into_response())
}

/// 菜单表单
///
/// 注意: is_show 用 String 接收，因为模板里既有 hidden input 又有 radio。
#[derive(Debug, Deserialize)]
pub struct MenuForm {
    pub name: String,
    #[serde(default)]
    pub path_full: String,
    #[serde(default)]
    pub level: i16,
    #[serde(default = "default_order_by")]
    pub order_by: i16,
    #[serde(default)]
    pub icon: String,
    #[serde(default)]
    pub parent: i32,
    #[serde(default)]
    pub department: i32,
    #[serde(default)]
    pub is_show: String,
}

fn default_order_by() -> i16 {
    1
}

impl MenuForm {
    /// 把表单转成 Service 层输入
    fn to_input(&self) -> MenuInput {
        MenuInput {
            order_by: self.order_by,
            path_full: non_empty(self.path_full.clone()),
            name: self.name.clone(),
            level: Some(self.level),
            parent: Some(self.parent),
            icon: non_empty(self.icon.clone()),
            department: Some(self.department),
            is_show: parse_bool(&self.is_show),
        }
    }
}

pub async fn do_create(
    State(state): State<Arc<AppState>>,
    session: OptionalSession,
    Path(_parent_id): Path<i32>,
    Form(form): Form<MenuForm>,
) -> AppResult<Response> {
    let _session = require_session(session)?;

    MenuService::create(&state.db, form.to_input()).await?;

    Ok(Redirect::to("/menus/index").into_response())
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

    let menu = match MenuService::find_by_id(&state.db, id).await? {
        Some(m) => m,
        None => return Ok(hint_page(&state, "/menus/index", "查无此数据: menus 表")),
    };

    let mut data = Map::new();
    data.insert(
        "edit".to_string(),
        json!({
            "id": menu.id,
            "order_by": menu.order_by,
            "path_full": menu.path_full,
            "name": menu.name,
            "level": menu.level,
            "parent": menu.parent,
            "icon": menu.icon,
            "department": menu.department,
            "is_show": menu.is_show,
        }),
    );
    data.insert("menus".to_string(), left_menus_json(&state).await?);
    data.insert("department".to_string(), level1_json(&state).await?);

    let html = render_page(
        &state.db,
        "menus/menus_edit.html",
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
    Form(form): Form<MenuForm>,
) -> AppResult<Response> {
    let _session = require_session(session)?;

    MenuService::update(&state.db, id, form.to_input()).await?;

    Ok(Redirect::to("/menus/index").into_response())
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

    let _ = MenuService::delete(&state.db, id).await;
    Ok(Redirect::to("/menus/index").into_response())
}

/// 批量删除表单
#[derive(Debug, Deserialize)]
pub struct BatchDeleteForm {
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
        let _ = MenuService::delete(&state.db, id).await;
    }

    Ok(Redirect::to("/menus/index").into_response())
}

// =============================================================================
// 内部辅助
// =============================================================================

/// 获取一级菜单 (department 下拉用)
async fn level1_json(state: &AppState) -> AppResult<Value> {
    let menus = MenuService::get_by_level(&state.db, 1).await?;
    let list: Vec<Value> = menus
        .iter()
        .map(|m| json!({ "id": m.id, "name": m.name }))
        .collect();
    Ok(json!(list))
}

/// 获取带层级的菜单树 (parent 下拉用)
async fn left_menus_json(state: &AppState) -> AppResult<Value> {
    let menus = MenuService::build_left_menus(&state.db, 1).await?;
    let list: Vec<Value> = menus
        .iter()
        .map(|m| {
            let child: Vec<Value> = m
                .child
                .iter()
                .map(|c| json!({ "id": c.id, "name": c.name }))
                .collect();
            json!({
                "id": m.id,
                "name": m.name,
                "child": child,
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

/// 空字符串转 None
fn non_empty(s: String) -> Option<String> {
    if s.trim().is_empty() {
        None
    } else {
        Some(s)
    }
}

/// 把模板里可能出现的多种 bool 表示统一解析
fn parse_bool(s: &str) -> bool {
    matches!(
        s.trim().to_lowercase().as_str(),
        "true" | "1" | "on" | "yes"
    )
}
