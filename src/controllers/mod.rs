//! 控制器 (Controllers) 模块入口
//!
//! 每个 controller 文件对应一组相关的 API。
//!
//! # Controller 的统一结构
//!
//! 1. **Handler 函数** 是 async fn
//! 2. **参数** 用 axum 的提取器: Query, Path, Json, State, Session 等
//! 3. **返回值** 是 Result<T, AppError>, axum 会自动处理 AppError → HTTP 响应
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
pub mod columns;
pub mod roles; // 角色 CRUD // 专栏 CRUD
