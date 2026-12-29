//! `books` 表 —— 书籍
//!
//! 书籍的「主表」：只放列表页需要的概要信息，
//! 章节内容在 `book_chapters` / `book_chapters_content` 里通过 `book_id` 关联。
//!
//! | 字段             | 类型           | 可空 | 说明              |
//! |------------------|----------------|------|-------------------|
//! | id               | serial         | NO   | 主键, 自增         |
//! | name             | varchar(255)   | NO   | 书名              |
//! | author           | varchar(180)   | YES  | 作者              |
//! | publisher        | varchar(255)   | YES  | 出版社            |
//! | front_cover      | varchar(255)   | YES  | 封面图            |
//! | price            | money          | YES  | 价格 (BigDecimal) |
//! | category_id      | int4           | YES  | 分类 ID           |
//! | category         | varchar(20)    | YES  | 分类名            |
//! | description      | text           | YES  | 简介              |
//! | finish           | bool           | YES  | 是否完结          |
//! | collect          | int8           | YES  | 收藏数            |
//! | seo_title        | varchar(255)   | YES  | SEO 标题          |
//! | seo_keywords     | varchar(255)   | YES  | SEO 关键词         |
//! | seo_description  | text           | YES  | SEO 描述          |
//! | comment_count    | int4           | NO   | 评论数            |
//! | create_id        | int4           | YES  | 创建人 ID         |
//! | create_time      | timestamp      | YES  | 创建时间          |
//!
//! # 本文件用到的 Rust 概念
//!
//! - **`DeriveEntityModel` 的字段映射**：Rust 字段名 == 数据库列名，
//!   所以 `front_cover` 在 SQL 里也是 `front_cover`（snake_case 两边一致）。
//! - **`Option<bigdecimal::BigDecimal>`**：PostgreSQL 的 `money` 类型精度高，
//!   用 `f64` 会丢精度（钱不能这么算），因此映射为高精度小数 `BigDecimal`。
//! - **`Option<bool>`**：`finish` 在数据库里可空，三态含义是
//!   「未知 / 未完结 / 已完结」——用 `bool` 表达不了「未知」，必须 `Option`。
//! - **`i64` vs `i32`**：`collect`（收藏数）用 `int8`，因为计数可能超过 i32 上限。
//! - **`Eq` 派生**：`BigDecimal` 与 `NaiveDateTime` 都实现了 `Eq`，
//!   所以整个 Model 可以派生 `Eq`，方便在测试里整体比较。

use sea_orm::entity::prelude::*;

/// 表名常量
pub const TABLE_NAME: &str = "books";

/// 关联关系枚举（空，该表暂未定义关联）
#[derive(Debug, Clone, Copy, EnumIter, DeriveRelation)]
pub enum Relation {}

/// `books` 表的行数据模型
#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel, serde::Serialize, serde::Deserialize)]
#[sea_orm(table_name = "books")]
pub struct Model {
    /// 主键 ID（自增）
    #[sea_orm(primary_key)]
    pub id: i32,
    /// 书名
    pub name: String,
    /// 作者
    pub author: Option<String>,
    /// 出版社
    pub publisher: Option<String>,
    /// 封面图地址（相对 `static/` 或外部 URL）
    pub front_cover: Option<String>,
    /// 价格：PostgreSQL `Money` 类型 -> `bigdecimal::BigDecimal`
    pub price: Option<bigdecimal::BigDecimal>,
    /// 分类 ID（外键 -> `book_category.id`）
    pub category_id: Option<i32>,
    /// 分类名（冗余字段，列表页省一次 join）
    pub category: Option<String>,
    /// 书籍简介
    pub description: Option<String>,
    /// 是否完结
    pub finish: Option<bool>,
    /// 收藏数
    pub collect: Option<i64>,
    /// SEO 标题（前台页面 `<title>`）
    pub seo_title: Option<String>,
    /// SEO 关键词（`<meta name="keywords">`）
    pub seo_keywords: Option<String>,
    /// SEO 描述（`<meta name="description">`）
    pub seo_description: Option<String>,
    // pub comment_count: i32,
    /// 创建人 ID（外键 -> `admins.id`，用于操作日志追溯）
    pub create_id: Option<i32>,
    /// 创建时间
    pub create_time: Option<chrono::NaiveDateTime>,
}

/// 使用 SeaORM 默认的插入/更新行为
impl ActiveModelBehavior for ActiveModel {}
