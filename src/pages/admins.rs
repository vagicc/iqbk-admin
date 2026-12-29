//! 管理员管理页面（列表 / 新增 / 修改 / 删除）
//!
//! 传统的服务端渲染 CRUD 页面：每个操作分「显示表单（GET）」和
//! 「提交处理（POST）」两个 handler，处理成功后 302/303 跳回列表页。
//! 这是「Post/Redirect/Get」模式，刷新页面不会重复提交。
//!
//! # 路径对照 (旧 warp → 新 axum)
//!
//! | 功能       | 旧项目路径             | 新项目路径              |
//! |------------|------------------------|-------------------------|
//! | 列表第 1 页 | GET /admins/index      | GET /admins/index       |
//! | 列表第 N 页 | GET /admins/index/{n}  | GET /admins/index/{n}   |
//! | 新增表单   | GET /admins/create     | GET /admins/create      |
//! | 提交新增   | POST /admins/create    | POST /admins/create     |
//! | 修改表单   | GET /admins/edit/{id}  | GET /admins/edit/{id}   |
//! | 提交修改   | POST /admins/edit/{id} | POST /admins/edit/{id}  |
//! | 删除       | GET /admins/delete/{id}| GET /admins/delete/{id} |
//!
//! # 与 JSON API 的区别
//!
//! `/api/admins` 返回 JSON（机器读），这里返回 HTML（浏览器看）。
//! 两者共用同一个 `AdminService`，业务规则不会重复实现。
//!
//! # 本文件用到的 Rust 概念
//!
//! - **`#[serde(default)]`**：表单里没提交这个字段时用类型的默认值填充，
//!   这样「修改时密码留空」不会因为缺字段而反序列化失败。
//! - **`Form<T>` 与 `Path<T>` 同时使用**：axum 按 trait 区分参数来源，
//!   不会互相干扰。
//! - **`json!` 宏嵌套**：可以构造对象、数组、`Option`（`None` 会序列化成 `null`），
//!   在这里用来把数据库行转成模板变量。
//! - **`match Option` 提前返回**：`None => return Ok(hint_page(...))`，
//!   让主流程保持直线，无需层层缩进。
//! - **`_session`**：下划线开头表示「只为了触发登录校验，值本身不用」。
//! - **`let _ = ...await`**：显式丢弃 `Result`，表示「失败也不影响后续流程」。
//! - **`non_empty(String) -> Option<String>`**：把空串归一成 `None`，
//!   避免把 `""` 写进可空列。
//! - **`Arc<AppState>` 按值传参**：`list_impl` 会跨 `.await` 多次借用，
//!   直接持有 `Arc` 比传引用更简单。
//! - **`impl IntoResponse`**：`Html`、`Redirect`、`AppError` 都实现了它，
//!   于是同一个 handler 可以按分支返回不同响应。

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
use crate::services::admins::{AdminService, CreateAdminInput, UpdateAdminInput};
use crate::services::roles::RoleService;
use crate::template::{render_page, render_single};
use crate::AppState;

/// 管理员页面路由
pub fn routes() -> Router<Arc<AppState>> {
    use axum::routing::get;

    Router::new()
        .route("/admins/index", get(list_first))
        .route("/admins/index/{page}", get(list_page))
        .route("/admins/create", get(create_page).post(do_create))
        .route("/admins/edit/{id}", get(edit_page).post(do_edit))
        .route("/admins/delete/{id}", get(do_delete))
}

// =============================================================================
// 列表
// =============================================================================

/// GET /admins/index - 列表第 1 页
pub async fn list_first(
    State(state): State<Arc<AppState>>,
    session: OptionalSession,
) -> AppResult<Response> {
    list_impl(state, session, 1).await
}

/// GET /admins/index/{page} - 列表第 N 页
pub async fn list_page(
    State(state): State<Arc<AppState>>,
    session: OptionalSession,
    Path(page): Path<u32>,
) -> AppResult<Response> {
    list_impl(state, session, page).await
}

/// 列表的公共实现（两个入口只差页码来源）
async fn list_impl(
    state: Arc<AppState>,
    session: OptionalSession,
    page: u32,
) -> AppResult<Response> {
    let session = require_session(session)?;

    // 复用 API 层的分页查询，每页条数取配置里的 PER_PAGE
    let params = PageParams {
        page,
        per_page: state.config.per_page,
    };
    let paged = AdminService::list(&state.db, &params).await?;

    // 模板里只需要部分字段，而且绝不能把 password/salt 输出到 HTML
    // `.map(|t| ...)` 把 NaiveDateTime 格式化成字符串；None 会输出 null
    let list: Vec<Value> = paged
        .items
        .iter()
        .map(|a| {
            json!({
                "id": a.id,
                "username": a.username,
                "email": a.email,
                "mobile": a.mobile,
                "role": a.role,
                "status": a.status,
                "create_time": a.create_time.map(|t| t.format("%Y-%m-%d %H:%M:%S").to_string()),
                "last_login": a.last_login.map(|t| t.format("%Y-%m-%d %H:%M:%S").to_string()),
            })
        })
        .collect();

    let mut data = Map::new();
    data.insert("list_len".to_string(), json!(paged.total));
    data.insert("list".to_string(), json!(list));
    // 生成与旧项目一致的分页条
    data.insert(
        "pages".to_string(),
        json!(params.page_links(&state.config.base_url, "admins/index", paged.total)),
    );

    let html = render_page(
        &state.db,
        "admins/admins_list.html",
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

/// GET /admins/create - 新增表单
///
/// 额外查出全部角色，供表单里的「所属角色」下拉框使用。
pub async fn create_page(
    State(state): State<Arc<AppState>>,
    session: OptionalSession,
) -> AppResult<Response> {
    let session = require_session(session)?;

    let mut data = Map::new();
    data.insert("all_roles".to_string(), roles_json(&state).await?);

    let html = render_page(
        &state.db,
        "admins/admins_create.html",
        data,
        &session,
        &state.config.base_url,
    )
    .await?;
    Ok(Html(html).into_response())
}

/// 新增 / 修改共用的表单结构
///
/// 对应 `admins_create.html` 和 `admins_edit.html` 里的 input name。
/// 注意 `password` 在修改时可以留空 (表示不改密码)。
#[derive(Debug, Deserialize)]
pub struct AdminForm {
    /// 登录名
    pub username: String,
    /// 密码（修改时可为空，空表示不改）
    #[serde(default)]
    pub password: String,
    /// 邮箱（可空串）
    #[serde(default)]
    pub email: String,
    /// 手机号（可空串）
    #[serde(default)]
    pub mobile: String,
    /// 所属角色 ID
    pub role: i32,
    /// 状态：0=正常, 1=冻结
    #[serde(default)]
    pub status: i64,
}

/// POST /admins/create - 提交新增
pub async fn do_create(
    State(state): State<Arc<AppState>>,
    session: OptionalSession,
    Form(form): Form<AdminForm>,
) -> AppResult<Response> {
    // 只做登录校验，不需要 session 里的内容
    let _session = require_session(session)?;

    AdminService::create(
        &state.db,
        CreateAdminInput {
            username: form.username,
            password: form.password,
            email: non_empty(form.email),
            mobile: non_empty(form.mobile),
            role: form.role,
        },
    )
    .await?;

    // 处理完表单，跳回列表页 (等价于旧项目的 see_other)
    Ok(Redirect::to("/admins/index").into_response())
}

// =============================================================================
// 修改
// =============================================================================

/// GET /admins/edit/{id} - 修改表单
pub async fn edit_page(
    State(state): State<Arc<AppState>>,
    session: OptionalSession,
    Path(id): Path<i32>,
) -> AppResult<Response> {
    let session = require_session(session)?;

    // 查不到就显示提示页并跳回列表（而不是报 500）
    let admin = match AdminService::find_by_id(&state.db, id).await? {
        Some(admin) => admin,
        None => return Ok(hint_page(&state, "/admins/index", "查无此数据: admins 表")),
    };

    let mut data = Map::new();
    data.insert("all_roles".to_string(), roles_json(&state).await?);
    // 用 `edit` 变量把原值回填到表单（不含密码）
    data.insert(
        "edit".to_string(),
        json!({
            "id": admin.id,
            "username": admin.username,
            "email": admin.email,
            "mobile": admin.mobile,
            "role": admin.role,
            "status": admin.status,
        }),
    );

    let html = render_page(
        &state.db,
        "admins/admins_edit.html",
        data,
        &session,
        &state.config.base_url,
    )
    .await?;
    Ok(Html(html).into_response())
}

/// POST /admins/edit/{id} - 提交修改
pub async fn do_edit(
    State(state): State<Arc<AppState>>,
    session: OptionalSession,
    Path(id): Path<i32>,
    Form(form): Form<AdminForm>,
) -> AppResult<Response> {
    let _session = require_session(session)?;

    AdminService::update(
        &state.db,
        id,
        UpdateAdminInput {
            username: form.username,
            // 密码留空表示不修改
            password: non_empty(form.password),
            email: non_empty(form.email),
            mobile: non_empty(form.mobile),
            role: form.role,
            status: form.status,
        },
    )
    .await?;

    Ok(Redirect::to("/admins/index").into_response())
}

// =============================================================================
// 删除
// =============================================================================

/// GET /admins/delete/{id} - 删除后跳回列表
pub async fn do_delete(
    State(state): State<Arc<AppState>>,
    session: OptionalSession,
    Path(id): Path<i32>,
) -> AppResult<Response> {
    let _session = require_session(session)?;

    // 记录不存在时 delete 会返回 NotFound，这里忽略错误直接回列表，
    // 与旧项目行为一致 (旧代码 `let _ = admins_model::delete(id);`)
    let _ = AdminService::delete(&state.db, id).await;

    Ok(Redirect::to("/admins/index").into_response())
}

// =============================================================================
// 内部辅助
// =============================================================================

/// 查询所有角色，转成模板需要的 `{id, name}` 数组
async fn roles_json(state: &AppState) -> AppResult<Value> {
    let roles = RoleService::all(&state.db).await?;
    let list: Vec<Value> = roles
        .iter()
        .map(|r| json!({ "id": r.id, "name": r.name }))
        .collect();
    Ok(json!(list))
}

/// 空字符串转 None，方便写库
///
/// 表单里没填的可选字段会提交空串，直接入库会得到 `""` 而不是 `NULL`，
/// 所以统一在边界处归一化。
fn non_empty(s: String) -> Option<String> {
    if s.trim().is_empty() {
        None
    } else {
        Some(s)
    }
}

/// 渲染提示页 (hint.html)，3 秒后自动跳转
fn hint_page(state: &AppState, jump_url: &str, message: &str) -> Response {
    let mut data = Map::new();
    data.insert("jump_url".to_string(), Value::String(jump_url.to_string()));
    data.insert("message".to_string(), Value::String(message.to_string()));

    // 渲染失败时把 AppError 直接当响应返回（不会 panic）
    match render_single("hint.html", data, &state.config.base_url) {
        Ok(html) => Html(html).into_response(),
        Err(e) => e.into_response(),
    }
}
