//! `article_content` 表 —— 文章正文
//!
//! 与 `article` 表是**一对一**关系（`article_id` 同时是主键和外键）。
//! 拆表的理由：正文是 `TEXT` 大字段，如果和文章概要放在一起，
//! 每次列表查询都会把几百 KB 的正文读进内存，白白浪费 IO 和带宽。
//!
//! 注意：`article_id` 是主键但**不自增**，值由 article 表插入后回传，
//! 所以 SeaORM 里不需要 `auto_increment` 标注（非 `serial` 列默认就是不处理自增）。
//!
//! | 字段         | 类型        | 可空 | 说明                   |
//! |--------------|-------------|------|------------------------|
//! | article_id   | int4        | NO   | 主键, 关联 article.id  |
//! | content      | text        | NO   | 文章正文               |
//! | last_time    | timestamp   | YES  | 最后更新时间           |
//!
//! # 本文件用到的 Rust 概念
//!
//! - **主键不一定是自增 ID**：`#[sea_orm(primary_key)]` 只声明「这是主键」，
//!   是否自增由列类型（`serial`）决定。一对一表的典型写法就是「主键=外键」。
//! - **`String` 承载 `TEXT`**：不论是 varchar 还是 text，Rust 侧都是 `String`，
//!   区别只在数据库端的存储方式与长度限制。
//! - **字段最少但结构清晰**：一个文件只有 3 个字段，仍然独立成模块，
//!   因为它在概念上是一张独立的表，这样 services 层可以按表名直接引用。

use sea_orm::entity::prelude::*;

/// 表名常量
pub const TABLE_NAME: &str = "article_content";

/// 关联关系枚举（空，该表暂未定义关联）
#[derive(Debug, Clone, Copy, EnumIter, DeriveRelation)]
pub enum Relation {}

/// `article_content` 表的行数据模型（一篇文章的正文）
#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel, serde::Serialize, serde::Deserialize)]
#[sea_orm(table_name = "article_content")]
pub struct Model {
    /// 与 `article.id` 关联（主键，但不是自增列）
    #[sea_orm(primary_key)]
    pub article_id: i32,
    /// 文章正文（HTML 或 Markdown 源文本，由前端编辑器产生）
    pub content: String,
    /// 最后更新时间（正文保存时刷新）
    pub last_time: Option<chrono::NaiveDateTime>,
}

/// 使用 SeaORM 默认的插入/更新行为
impl ActiveModelBehavior for ActiveModel {}
