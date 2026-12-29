//! `record` 表 —— 操作日志
//!
//! 记录「谁在什么时间、从哪里、对哪张表的哪条记录做了什么」。
//! 后台的「操作记录」页面就是查这张表；出问题时也靠它追溯误操作。
//!
//! | 字段         | 类型           | 可空 | 说明           |
//! |--------------|----------------|------|----------------|
//! | id           | serial         | NO   | 主键, 自增      |
//! | table_id     | int4           | NO   | 关联表的记录 ID |
//! | table_name   | varchar(180)   | NO   | 表名            |
//! | user_id      | int4           | NO   | 操作人 ID       |
//! | username     | varchar(18)    | NO   | 操作人用户名    |
//! | action       | varchar(180)   | NO   | 操作描述        |
//! | ip           | varchar(45)    | NO   | 操作来源 IP     |
//! | record_time  | timestamp      | NO   | 操作时间        |
//!
//! # 本文件用到的 Rust 概念
//!
//! - **全字段 `NOT NULL`**：写日志时必须把信息补全，因此这张表的字段
//!   没有任何 `Option`——日志缺字段就失去追溯价值。
//! - **`ip: String`（而不是 `IpNetwork`）**：`varchar(45)` 足以容纳 IPv6，
//!   存字符串的好处是「非法 IP 也能记下来」，便于排查异常请求。
//! - **`record_time: NaiveDateTime`（非 Option）**：写入时由业务层传入
//!   `utils::now()`，不接受「不知道几点」的日志。

use sea_orm::entity::prelude::*;

/// 表名常量
pub const TABLE_NAME: &str = "record";

/// 关联关系枚举（空，该表暂未定义关联）
#[derive(Debug, Clone, Copy, EnumIter, DeriveRelation)]
pub enum Relation {}

/// `record` 表的行数据模型
#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel, serde::Serialize, serde::Deserialize)]
#[sea_orm(table_name = "record")]
pub struct Model {
    /// 主键 ID（自增）
    #[sea_orm(primary_key)]
    pub id: i32,
    /// 被操作记录的主键值（配合 `table_name` 定位具体行）
    pub table_id: i32,
    /// 表名, 如 "admins", "article"
    pub table_name: String,
    /// 操作人 ID（外键 -> `admins.id`）
    pub user_id: i32,
    /// 操作人用户名（冗余，避免操作人注销后日志读不懂）
    pub username: String,
    /// 操作描述, 如 "新建管理员"
    pub action: String,
    /// 操作来源 IP
    pub ip: String,
    /// 操作时间
    pub record_time: chrono::NaiveDateTime,
}

/// 使用 SeaORM 默认的插入/更新行为
impl ActiveModelBehavior for ActiveModel {}
