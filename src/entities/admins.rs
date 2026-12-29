//! `admins` 表 —— 后台管理员账号
//!
//! 后台的「用户表」：登录、改密、角色分配都以这张表为准。
//! 表结构见 [`Model`] 字段说明，完整 DDL 在 `表设计.sql` 中。
//!
//! | 字段         | 类型          | 可空 | 说明                |
//! |-------------|---------------|------|---------------------|
//! | id          | serial        | NO   | 主键, 自增           |
//! | username    | varchar(16)   | NO   | 登录名              |
//! | password    | varchar(40)   | NO   | SHA1 加密后的密码    |
//! | salt        | bpchar(10)    | NO   | 密码盐              |
//! | email       | varchar(100)  | YES  | 邮箱                |
//! | mobile      | bpchar(11)    | YES  | 手机号              |
//! | role        | int4          | YES  | 所属角色 ID          |
//! | status      | int8          | YES  | 状态: 0=正常, 1=冻结  |
//! | create_time | timestamp     | YES  | 创建时间            |
//! | last_login  | timestamp     | YES  | 最后登录时间         |
//!
//! # 本文件用到的 Rust 概念
//!
//! - **`#[derive(DeriveEntityModel)]`**：SeaORM 的核心宏，读到
//!   `#[sea_orm(table_name = "admins")]` 后自动生成 `Entity` / `Column` /
//!   `PrimaryKey` / `ActiveModel` 等类型，把结构体字段名映射成列名。
//! - **`#[sea_orm(primary_key)]`**：标记主键。这里 `id` 是自增 `serial`，
//!   所以不需要写 `auto_increment = false`。
//! - **`Option<T>`**：可空列。`email: Option<String>` 对应数据库允许 NULL 的列。
//! - **`#[derive(EnumIter, DeriveRelation)]`**：`Relation` 枚举需要这两个宏才能
//!   被 SeaORM 的关联查询使用；本表暂不定义外键关联，所以枚举是空的 `{}`。
//! - **`impl ActiveModelBehavior for ActiveModel {}`**：空实现即可，
//!   它给 `ActiveModel` 提供默认的「插入/更新前钩子」行为。
//! - **`serde::Serialize / Deserialize`**：让 Model 能直接转成 JSON
//!   交给前端或 Handlebars 模板，不必再手写转换代码。

use sea_orm::entity::prelude::*;

/// 表名常量
///
/// 需要拼原生 SQL 或做日志时可直接引用，避免手写字符串写错表名。
pub const TABLE_NAME: &str = "admins";

/// 关联关系枚举（空，该表暂未定义关联）
///
/// 如果将来要和 `roles` 做 `join`，就在这里加一个变体并标注
/// `#[sea_orm(belongs_to = "super::roles::Entity", from = "Column::Role", to = "super::roles::Column::Id")]`。
#[derive(Debug, Clone, Copy, EnumIter, DeriveRelation)]
pub enum Relation {}

/// `admins` 表的行数据模型（一行的 Rust 表示）
///
/// 每次查询返回的都是 `Vec<Model>` 或 `Option<Model>`，
/// services 层拿到后按字段访问即可，例如 `admin.username`。
#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel, serde::Serialize, serde::Deserialize)]
#[sea_orm(table_name = "admins")]
pub struct Model {
    /// 主键 ID（自增）
    #[sea_orm(primary_key)]
    pub id: i32,
    /// 登录用户名（唯一）
    pub username: String,
    /// SHA1 加密后的密码（40 位十六进制字符串）
    ///
    /// 由 `sha1_encrypt(明文密码, salt)` 生成，登录时比对。
    pub password: String,
    /// 密码盐（10 位随机字符串）
    ///
    /// 每个账号一份，作用是让相同密码得到不同的哈希值，抵御彩虹表。
    pub salt: String,
    /// 邮箱（可空）
    pub email: Option<String>,
    /// 手机号（可空，数据库为定长 char(11)）
    pub mobile: Option<String>,
    /// 角色 ID（外键 -> `roles.id`）
    ///
    /// `None` 表示未分配角色；权限校验时会 `unwrap_or(0)` 当作「无任何权限」。
    pub role: Option<i32>,
    /// 状态：0=正常, 1=冻结
    ///
    /// 数据库列类型是 `int8`，所以 Rust 侧是 `i64`。
    pub status: Option<i64>,
    /// 创建时间
    pub create_time: Option<chrono::NaiveDateTime>,
    /// 最后登录时间（登录成功时刷新）
    pub last_login: Option<chrono::NaiveDateTime>,
}

/// 让 `ActiveModel` 使用 SeaORM 的默认行为（无需自定义插入/更新钩子）
impl ActiveModelBehavior for ActiveModel {}
