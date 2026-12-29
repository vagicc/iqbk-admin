//! 角色控制器（JSON API）
//!
//! `/api/roles` 下的增删改查。角色本身没有敏感字段，所以直接返回数据库 `Model`，
//! 不像管理员那样需要脱敏转换。
//!
//! # 本文件用到的 Rust 概念
//!
//! - **`Query<PageParams>` / `Path<i32>` / `Json<T>`**：三种最常用的提取器，
//!   分别对应查询串、路径参数、请求体。
//! - **`Router<Arc<AppState>>`**：路由的状态类型必须与父路由一致才能 `nest` 合并。
//! - **`state.db`**：`AppState` 是共享状态，`Arc` 让多个请求可以同时借用它。
//! - **`.ok_or(AppError::NotFound(...))?`**：`Option` → `Result` → 提前返回，
//!   三件事一条链完成，是 handler 里最常见的错误处理写法。
//! - **`ApiResponse::<T>::success_msg(...)`**：泛型方法用 turbofish 显式指定 `T`，
//!   因为这里的返回值类型无法从参数推断。
//! - **`Result<impl IntoResponse, AppError>`**：`impl Trait` 由编译器推断具体类型。

use crate::common::pager::PageParams;
use crate::common::response::success;
use crate::services::roles::{CreateRoleInput, RoleService, UpdateRoleInput};
use crate::AppState;

use axum::extract::{Path, Query, State};
use axum::response::IntoResponse;
use axum::routing::get;
use axum::{Json, Router};

use std::sync::Arc;

/// 注册角色相关路由
pub fn routes() -> Router<Arc<AppState>> {
    Router::new()
        .route("/roles", get(list).post(create))
        // 注意: /roles/all 必须与 /roles/{id} 并存时放在前面声明,
        // 否则 "all" 会被当作 id 参数匹配 (axum 静态段优先, 实际不会冲突)
        .route("/roles/all", get(all))
        .route("/roles/{id}", get(get_one).put(update).delete(remove))
}

/// 分页列表
pub async fn list(
    State(state): State<Arc<AppState>>,
    Query(params): Query<PageParams>,
) -> Result<impl IntoResponse, crate::error::AppError> {
    let paged = RoleService::list(&state.db, &params).await?;
    Ok(Json(success(paged)))
}

/// 获取全部角色（下拉选择用，不分页）
pub async fn all(
    State(state): State<Arc<AppState>>,
) -> Result<impl IntoResponse, crate::error::AppError> {
    let list = RoleService::all(&state.db).await?;
    Ok(Json(success(list)))
}

/// 按 ID 查询单个角色
pub async fn get_one(
    State(state): State<Arc<AppState>>,
    Path(id): Path<i32>,
) -> Result<impl IntoResponse, crate::error::AppError> {
    let role =
        RoleService::find_by_id(&state.db, id)
            .await?
            .ok_or(crate::error::AppError::NotFound(format!(
                "角色 ID={} 不存在",
                id
            )))?;
    Ok(Json(success(role)))
}

/// 新建角色（`rights` 为权限 ID 数组）
pub async fn create(
    State(state): State<Arc<AppState>>,
    Json(input): Json<CreateRoleInput>,
) -> Result<impl IntoResponse, crate::error::AppError> {
    let role = RoleService::create(&state.db, input).await?;
    Ok(Json(crate::common::response::ApiResponse::success_msg(
        role,
        "创建成功",
    )))
}

/// 更新角色（整行覆盖名称、权限数组、默认配置）
pub async fn update(
    State(state): State<Arc<AppState>>,
    Path(id): Path<i32>,
    Json(input): Json<UpdateRoleInput>,
) -> Result<impl IntoResponse, crate::error::AppError> {
    let role = RoleService::update(&state.db, id, input).await?;
    Ok(Json(crate::common::response::ApiResponse::success_msg(
        role,
        "更新成功",
    )))
}

/// 删除角色，`data` 是受影响的行数
pub async fn remove(
    State(state): State<Arc<AppState>>,
    Path(id): Path<i32>,
) -> Result<impl IntoResponse, crate::error::AppError> {
    let affected = RoleService::delete(&state.db, id).await?;
    Ok(Json(crate::common::response::ApiResponse::success_msg(
        affected,
        "删除成功",
    )))
}
