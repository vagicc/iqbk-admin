//! `book_chapters` 表 —— 书籍章节
//!
//! 一本书的目录：每条记录是一个章节的「标题级信息」，
//! 章节正文在 `book_chapters_content` 表（一对一）里。
//!
//! | 字段             | 类型           | 可空 | 说明              |
//! |------------------|----------------|------|-------------------|
//! | id               | serial         | NO   | 主键, 自增         |
//! | book_id          | int4           | NO   | 所属书籍 ID       |
//! | book_name        | varchar(255)   | YES  | 书名 (冗余)       |
//! | author           | varchar(180)   | YES  | 作者 (冗余)       |
//! | title            | varchar(255)   | NO   | 章节标题          |
//! | visit            | int8           | NO   | 浏览量            |
//! | previous         | int4           | YES  | 上一章 ID         |
//! | next             | int4           | YES  | 下一章 ID         |
//! | publish          | bool           | YES  | 是否发布          |
//! | seo_title        | varchar(255)   | YES  | SEO 标题          |
//! | seo_keywords     | varchar(255)   | YES  | SEO 关键词         |
//! | seo_description  | varchar(160)   | YES  | SEO 描述          |
//! | create_id        | int4           | YES  | 创建人 ID         |
//! | create           | int8           | YES  | 创建时间戳        |
//! | last_time        | timestamp      | YES  | 最后更新时间      |
//!
//! # 本文件用到的 Rust 概念
//!
//! - **`next` 字段名要小心**：Rust 里 `next` 不是关键字，可以安全用作字段名；
//!   但 `type`、`match` 这类关键字就不能直接用（需要 `r#type` 原始标识符）。
//! - **`previous` / `next` 双向链表式设计**：章节阅读页靠这两个 ID 直接跳转，
//!   不必每次「按 ID 排序取相邻行」，代价是新增/删除章节时要维护指针。
//! - **冗余字段（`book_name` / `author`）**：为了列表页省一次 join，
//!   代价是改名时要批量更新——典型的「空间/一致性换性能」取舍。
//! - **`i64` 与 `i32` 混用**：`visit`/`create` 是 `int8 → i64`，
//!   而 `previous`/`next`/`book_id` 是 `int4 → i32`，写查询条件时类型要匹配。

use sea_orm::entity::prelude::*;

/// 表名常量
pub const TABLE_NAME: &str = "book_chapters";

/// 关联关系枚举（空，该表暂未定义关联）
#[derive(Debug, Clone, Copy, EnumIter, DeriveRelation)]
pub enum Relation {}

/// `book_chapters` 表的行数据模型
#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel, serde::Serialize, serde::Deserialize)]
#[sea_orm(table_name = "book_chapters")]
pub struct Model {
    /// 主键 ID（自增）
    #[sea_orm(primary_key)]
    pub id: i32,
    /// 所属书籍 ID（外键 -> `books.id`，不可空）
    pub book_id: i32,
    /// 书名（冗余字段）
    pub book_name: Option<String>,
    /// 作者（冗余字段）
    pub author: Option<String>,
    /// 章节标题
    pub title: String,
    /// 本章浏览量
    pub visit: i64,
    /// 上一章 ID
    pub previous: Option<i32>,
    /// 下一章 ID
    pub next: Option<i32>,
    /// 是否发布（未发布的章节前台不可见）
    pub publish: Option<bool>,
    /// SEO 标题
    pub seo_title: Option<String>,
    /// SEO 关键词
    pub seo_keywords: Option<String>,
    /// SEO 描述
    pub seo_description: Option<String>,
    /// 创建人 ID（外键 -> `admins.id`）
    pub create_id: Option<i32>,
    /// 创建时间戳（Unix 秒）
    pub create: Option<i64>,
    /// 最后更新时间
    pub last_time: Option<chrono::NaiveDateTime>,
}

/// 使用 SeaORM 默认的插入/更新行为
impl ActiveModelBehavior for ActiveModel {}
