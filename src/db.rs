//! 数据库连接初始化模块
//!
//! 本模块使用 SeaORM 的 [`Database`] 来建立与 PostgreSQL 的连接池。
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
//! SeaORM 底层使用 sqlx 作为驱动，sqlx 会自动管理连接池。
//! 连接池的默认参数可以在 DatabaseOptions 中配置。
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
/// SeaORM 的 DatabaseConnection 就是一个 sqlx 的 PgPool (异步连接池)。
/// 我们把它起个别名方便阅读。
pub type Database = DatabaseConnection;

/// 连接到 PostgreSQL 数据库
///
/// 建立一个带连接池的异步数据库连接。
/// SeaORM 内部会用 sqlx 创建连接池, 无需我们手动管理。
///
/// # 参数
///
/// - `database_url`: PostgreSQL 连接字符串
///   格式: `postgres://用户名:密码@主机:端口/数据库名`
///
/// # 返回
///
/// - `Ok(Database)`: 成功建立连接池
/// - `Err(DbErr)`: 连接失败 (例如数据库没启动、密码错误等)
pub async fn connect(database_url: &str) -> Result<Database, DbErr> {
    tracing::debug!("正在连接数据库...");

    // SeaOrmDatabase::connect 内部会:
    // 1. 解析连接字符串
    // 2. 创建 sqlx::PgPool
    // 3. 返回 DatabaseConnection
    let db = SeaOrmDatabase::connect(database_url).await?;

    tracing::debug!("数据库连接池创建成功");

    // 可以用 ping 测试连接是否真的通了
    // 如果 ping 失败，这里会返回错误
    db.ping().await?;
    tracing::debug!("数据库 ping 测试成功");

    Ok(db)
}
