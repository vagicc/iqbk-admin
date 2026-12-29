//! 控制器（Controllers）模块入口
//!
//! 本模块是「JSON API」层：每个文件对应一组 RESTful 接口，只负责
//! 「解析请求 → 调用 service → 包装响应」，不含业务规则。
//! 与之并列的 `pages` 模块返回 HTML 页面，两者共用同一套 `services`。
//!
//! # 路由挂载方式
//!
//! 每个子模块都提供一个 `pub fn routes() -> Router<Arc<AppState>>`，
//! 在 `routes/mod.rs` 里通过 `.nest("/api/xxx", xxx::routes())` 合并到总路由。
//!
//! # Controller 的统一结构
//!
//! 1. **Handler 函数** 是 `async fn`
//! 2. **参数** 用 axum 的提取器：`Query`、`Path`、`Json`、`State`、`Session` 等
//! 3. **返回值** 是 `Result<T, AppError>`，axum 会自动把 `AppError` 变成 HTTP 响应
//!
//! # 典型的提取器
//!
//! ```rust,no_run
//! // URL 查询参数 (?page=1&per_page=20)
//! async fn list(Query(params): Query<PageParams>) -> ... { }
//!
//! // URL 路径参数 (/admins/{id})
//! async fn get_admin(Path(id): Path<i32>) -> ... { }
//!
//! // JSON 请求体
//! async fn create(Json(input): Json<CreateAdminInput>) -> ... { }
//!
//! // 表单请求体 (旧项目常用 application/x-www-form-urlencoded)
//! async fn create(Form(input): Form<CreateAdminInput>) -> ... { }
//!
//! // 应用状态 (共享的 db 和 config)
//! async fn list(State(state): State<SharedState>) -> ... { }
//!
//! // 已登录会话 (自动从 Cookie 解析 + 验证)
//! async fn list(session: Session) -> ... { }
//! ```
//!
//! # 本文件用到的 Rust 概念
//!
//! - **`pub mod`**：声明子模块并把它们「公开」出去，于是 `crate::controllers::admins`
//!   这样的路径在 crate 内可见（模块可见性由 `pub` 控制）。
//! - **`Router<Arc<AppState>>`**：泛型参数是「路由携带的状态类型」，
//!   所有子路由必须是同一种状态类型才能合并，这是编译期检查的。
//! - **`async fn` + `impl IntoResponse`**：`impl Trait` 作为返回类型时，
//!   编译器根据函数体推断具体类型，调用方无需知道是 `Json` 还是自定义响应。
//!
//! # 与旧项目对比
//!
//! 旧项目 warp 写法:
//! ```rust,no_run
//! pub async fn list(page: u32, session: Session) -> Result<impl Reply, Rejection> {
//!     let (count, list, pages) = admins_model::list(Some(page), PER_PAGE);
//!     // ...
//! }
//! ```
//!
//! 新项目 axum 写法:
//! ```rust,no_run
//! pub async fn list(
//!     State(state): State<SharedState>,
//!     Session(session): Session,
//!     Query(params): Query<PageParams>,
//! ) -> Result<ApiResponse<PagedData<AdminResponse>>, AppError> {
//!     let paged = AdminService::list(&state.db, &params).await?;
//!     // ...
//! }
//! ```

pub mod admins; // 管理员 CRUD
pub mod articles; // 文章 CRUD
pub mod auth; // 登录 / 登出
pub mod books; // 书籍 CRUD
pub mod columns; // 专栏 CRUD
pub mod comments; // 评论 JSON API
pub mod roles; // 角色 CRUD
