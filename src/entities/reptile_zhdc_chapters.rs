//! `reptile_zhdc_chapters` 表 —— 爬虫抓取的章节
//!
//! 与 [`reptile_zhdc_books`](super::reptile_zhdc_books) 是一对多关系，
//! 通过 `zhdc_books_id` 关联。正文直接存在本表（`content` 列），
//! 因为爬虫数据的正文和标题是同时抓到的，没必要再拆一张正文表。
//!
//! | 字段             | 类型           | 可空 | 说明                      |
//! |------------------|----------------|------|---------------------------|
//! | id               | serial         | NO   | 主键, 自增                 |
//! | zhdc_books_id    | int4           | NO   | 关联 reptile_zhdc_books.id |
//! | book_name        | varchar(255)   | YES  | 书名 (冗余)               |
//! | title            | varchar(255)   | NO   | 章节标题                  |
//! | content          | text           | YES  | 章节正文                  |
//! | publish          | bool           | YES  | 是否发布                  |
//! | seo_title        | varchar(255)   | YES  | SEO 标题                  |
//! | seo_keywords     | varchar(255)   | YES  | SEO 关键词                 |
//! | seo_description  | varchar(1000)  | YES  | SEO 描述                  |
//! | reptile_url      | varchar(255)   | NO   | 爬虫来源 URL              |
//! | create_time      | timestamp      | YES  | 创建时间                  |
//!
//! # 本文件用到的 Rust 概念
//!
//! - **外键字段命名**：`zhdc_books_id` 而不是 `book_id`，是为了让人一眼看出
//!   它指向的是「暂存表」而不是正式表，避免和 `book_chapters.book_id` 混淆。
//! - **`content: Option<String>`**：章节正文可空，因为抓取可能只成功拿到标题，
//!   后续补抓正文时再填充（这也是「先落库、后补全」流程的体现）。
//! - **`publish: Option<bool>`**：三态 —— 「未审核（None）/ 不发布 / 发布」，
//!   审核流程靠它推进。

use sea_orm::entity::prelude::*;

/// 表名常量
pub const TABLE_NAME: &str = "reptile_zhdc_chapters";

/// 关联关系枚举（空，该表暂未定义关联）
#[derive(Debug, Clone, Copy, EnumIter, DeriveRelation)]
pub enum Relation {}

/// `reptile_zhdc_chapters` 表的行数据模型
#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel, serde::Serialize, serde::Deserialize)]
#[sea_orm(table_name = "reptile_zhdc_chapters")]
pub struct Model {
    /// 主键 ID（自增）
    #[sea_orm(primary_key)]
    pub id: i32,
    /// 所属暂存书籍 ID（外键 -> `reptile_zhdc_books.id`）
    pub zhdc_books_id: i32,
    /// 书名（冗余字段，列表页免 join）
    pub book_name: Option<String>,
    /// 章节标题
    pub title: String,
    /// 章节正文（抓取成功后才写入）
    pub content: Option<String>,
    /// 是否发布（审核通过后置为 true）
    pub publish: Option<bool>,
    /// SEO 标题
    pub seo_title: Option<String>,
    /// SEO 关键词
    pub seo_keywords: Option<String>,
    /// SEO 描述
    pub seo_description: Option<String>,
    /// 爬虫来源 URL（去重与补抓依据）
    pub reptile_url: String,
    /// 抓取入库时间
    pub create_time: Option<chrono::NaiveDateTime>,
}

/// 使用 SeaORM 默认的插入/更新行为
impl ActiveModelBehavior for ActiveModel {}
