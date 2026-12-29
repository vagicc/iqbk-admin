//! `roles` 表 —— 角色组
//!
//! 权限模型是「角色 → 权限点集合」：一个角色拥有若干 `rights`，
//! 管理员通过 `admins.role` 关联到某个角色，从而间接获得权限。
//!
//! | 字段    | 类型         | 可空 | 说明                                     |
//! |---------|--------------|------|------------------------------------------|
//! | id      | serial       | NO   | 主键, 自增                                |
//! | name    | varchar(20)  | NO   | 角色名, 如 "超级管理员", "编辑"            |
//! | rights  | int4[]       | YES  | 权限 ID 数组, Rust 侧映射为 Option<Vec<i32>> |
//! | default | varchar(50)  | YES  | 角色默认配置 (如默认跳转页)                |
//!
//! 注意：`rights` 是 PostgreSQL 原生数组 `int4[]`。SeaORM 的 `sqlx-postgres`
//! feature 已包含 `postgres-array` 支持，因此可直接映射为 `Vec<i32>`，
//! 无需手工做 JSON 序列化。
//!
//! # 本文件用到的 Rust 概念
//!
//! - **`Option<Vec<i32>>`**：两层含义叠加 —— 外层 `Option` 表示「该行这一列是
//!   NULL（没配权限）」，内层 `Vec` 表示「可以有多个权限 ID」。
//!   使用时通常写成 `role.rights.clone().unwrap_or_default()`（空 Vec 即无权限）。
//! - **`default` 不是关键字**：`default` 在 Rust 里不是保留字（`Default` 是 trait 名，
//!   大小写不同），所以可以直接作为字段名使用。
//! - **数据库数组 vs 关联表**：这里用原生数组存权限 ID，好处是读写一行即可，
//!   代价是无法做外键约束（删除权限点后旧 ID 会残留，需要业务层清理）。

use sea_orm::entity::prelude::*;

/// 表名常量
pub const TABLE_NAME: &str = "roles";

/// 关联关系枚举（空，该表暂未定义关联）
#[derive(Debug, Clone, Copy, EnumIter, DeriveRelation)]
pub enum Relation {}

/// `roles` 表的行数据模型
#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel, serde::Serialize, serde::Deserialize)]
#[sea_orm(table_name = "roles")]
pub struct Model {
    /// 主键 ID（自增）
    #[sea_orm(primary_key)]
    pub id: i32,
    /// 角色名, 如 "超级管理员", "编辑"
    pub name: String,
    /// 权限 ID 数组（对应数据库 `int4[]`，元素是 `rights.right_id`）
    pub rights: Option<Vec<i32>>,
    /// 角色默认配置（如登录后默认跳转的页面路径）
    pub default: Option<String>,
}

/// 使用 SeaORM 默认的插入/更新行为
impl ActiveModelBehavior for ActiveModel {}
