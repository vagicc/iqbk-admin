//! 数据库连接初始化
//!
//! 本模块只做一件事：用 SeaORM 建立到 PostgreSQL 的**异步连接池**。
//! 连接池建好后会被塞进 `AppState`，交给上层的 services 层按需取用。
//!
//! # SeaORM vs Diesel 的对比
//!
//! | 特性                | Diesel       | SeaORM      |
//! |-------------------|-------------|-------------|
//! | 异步支持            | ❌ 同步      | ✅ async/await |
//! | 运行时              | 不需要       | Tokio       |
//! | 查询构建器          | ✅ 强类型    | ✅ 强类型 + 异步 |
//! | 实体映射            | Queryable/Insertable 宏 | Entity/Model 派生宏 |
//! | 连接池              | r2d2 (同步)  | sqlx PgPool (异步) |
//! | 分页               | 手动 limit/offset | 内置 Paginator |
//!
//! SeaORM 底层用 sqlx 驱动，连接池的创建、回收、超时全部交给 sqlx 处理，
//! 我们只需要在启动时调用一次 [`connect`]。
//!
//! # 本文件用到的 Rust 概念
//!
//! - **`type` 类型别名**：`pub type Database = DatabaseConnection;`
//!   只是给长类型起个短名字，不产生新类型，所以任何接受 `DatabaseConnection`
//!   的地方都能传 `Database`。
//! - **`use ... as ...`**：给导入的类型另起名字（`Database as SeaOrmDatabase`），
//!   避免和本文件自己的 `Database` 别名同名冲突。
//! - **`async fn` + `.await`**：建立连接是 IO 操作，必须异步；
//!   调用方要写 `connect(...).await`。
//! - **`Result<T, E>` 与 `?`**：函数签名里明确写出错误类型 `DbErr`，
//!   函数体内的 `?` 会在出错时提前返回该错误，不做任何包装。
//!
//! # 使用示例
//!
//! ```rust,no_run
//! use crate::db::Database;
//!
//! #[tokio::main]
//! async fn main() -> anyhow::Result<()> {
//!     let db = Database::connect("postgres://user:pass@localhost/iqbk").await?;
//!     // 之后就可以用 db.query_one, db.query_all 等方法
//!     Ok(())
//! }
//! ```

use sea_orm::{Database as SeaOrmDatabase, DatabaseConnection, DbErr};

/// 数据库连接池类型别名
///
/// SeaORM 的 `DatabaseConnection` 内部持有 sqlx 的 `PgPool`（异步连接池）。
/// 起个别名让函数签名更短、更好读。
pub type Database = DatabaseConnection;

/// 连接到 PostgreSQL 数据库
///
/// 建立带连接池的异步连接，并做一次 `ping` 确认真的连得上。
/// 连接池的生命周期由 SeaORM/sqlx 管理，无需手动 close。
///
/// # 参数
///
/// - `database_url`: PostgreSQL 连接字符串，
///   格式 `postgres://用户名:密码@主机:端口/数据库名`
///
/// # 返回
///
/// - `Ok(Database)`: 成功建立连接池
/// - `Err(DbErr)`: 连接失败（数据库没启动、密码错误、库不存在等）
pub async fn connect(database_url: &str) -> Result<Database, DbErr> {
    tracing::debug!("正在连接数据库...");

    // SeaOrmDatabase::connect 内部会:
    // 1. 解析连接字符串
    // 2. 创建 sqlx::PgPool（此时按需建连，不一定立刻建满）
    // 3. 返回 DatabaseConnection
    let db = SeaOrmDatabase::connect(database_url).await?;

    tracing::debug!("数据库连接池创建成功");

    // ping() 会真正取一条连接做一次健康检查。
    // 好处是「启动时就失败」，而不是等第一个用户请求进来才发现数据库连不上。
    db.ping().await?;
    tracing::debug!("数据库 ping 测试成功");

    Ok(db)
}
