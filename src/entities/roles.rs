//! roles 表 - 角色组
//!
//! | 字段    | 类型         | 可空 | 说明                                     |
//! |---------|--------------|------|------------------------------------------|
//! | id      | serial       | NO   | 主键, 自增                                |
//! | name    | varchar(20)  | NO   | 角色名, 如 "超级管理员", "编辑"            |
//! | rights  | int4[]       | YES  | 权限 ID 数组, Rust 侧映射为 Option<Vec<i32>> |
//! | default | varchar(50)  | YES  | 角色默认配置 (如默认跳转页)                |
//!
//! 注意: rights 是 PostgreSQL 原生数组 int4[]。SeaORM 的 `sqlx-postgres`
//! feature 已包含 `postgres-array` 支持，因此可直接映射为 `Vec<i32>`，
//! 无需手工做 JSON 序列化。

use sea_orm::entity::prelude::*;

/// 表名常量
pub const TABLE_NAME: &str = "roles";

/// 关联关系枚举 (空, 该表暂未定义关联)
#[derive(Debug, Clone, Copy, EnumIter, DeriveRelation)]
pub enum Relation {}

#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel, serde::Serialize, serde::Deserialize)]
#[sea_orm(table_name = "roles")]
pub struct Model {
    #[sea_orm(primary_key)]
    pub id: i32,
    /// 角色名, 如 "超级管理员", "编辑"
    pub name: String,
    /// 权限 ID 数组 (对应数据库 int4[])
    pub rights: Option<Vec<i32>>,
    /// 角色默认配置 (如默认跳转页)
    pub default: Option<String>,
}

impl ActiveModelBehavior for ActiveModel {}
