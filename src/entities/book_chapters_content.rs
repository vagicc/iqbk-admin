//! `book_chapters_content` 表 —— 章节正文
//!
//! 与 [`book_chapters`](super::book_chapters) 一对一（`chapter_id` 既是主键也是外键）。
//! 原理同 `article_content`：把大文本单独放一张表，目录查询不必读正文。
//!
//! | 字段         | 类型        | 可空 | 说明                        |
//! |--------------|-------------|------|-----------------------------|
//! | chapter_id   | int4        | NO   | 主键, 关联 book_chapters.id |
//! | content      | text        | NO   | 章节正文                    |
//! | last_time    | timestamp   | YES  | 最后更新时间                |
//!
//! # 本文件用到的 Rust 概念
//!
//! - **「主键 = 外键」的一对一建模**：这种设计保证一本书的同一章
//!   最多只有一条正文（主键唯一约束天然限制了重复插入）。
//! - **`#[sea_orm(primary_key)]` 与自增无关**：这里 `chapter_id` 是普通
//!   `int4`，SeaORM 默认不会给它做自增，插入时必须显式提供值。
//! - **`String` 无长度上限**：Rust 的 `String` 是可变长 UTF-8 字符串，
//!   与 PostgreSQL 的 `TEXT` 天然对应，可以存放任意长度的章节内容。

use sea_orm::entity::prelude::*;

/// 表名常量
pub const TABLE_NAME: &str = "book_chapters_content";

/// 关联关系枚举（空，该表暂未定义关联）
#[derive(Debug, Clone, Copy, EnumIter, DeriveRelation)]
pub enum Relation {}

/// `book_chapters_content` 表的行数据模型（一个章节的正文）
#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel, serde::Serialize, serde::Deserialize)]
#[sea_orm(table_name = "book_chapters_content")]
pub struct Model {
    /// 与 `book_chapters.id` 关联（主键，但不是自增列）
    #[sea_orm(primary_key)]
    pub chapter_id: i32,
    /// 章节正文（HTML 或纯文本）
    pub content: String,
    /// 最后更新时间
    pub last_time: Option<chrono::NaiveDateTime>,
}

/// 使用 SeaORM 默认的插入/更新行为
impl ActiveModelBehavior for ActiveModel {}
