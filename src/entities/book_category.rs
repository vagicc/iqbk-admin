//! `book_category` 表 —— 书籍分类
//!
//! 与 [`article_category`](super::article_category) 结构几乎相同，只是
//! `show` 列的类型从 `smallint` 变成了真正的 `bool`（历史演进结果）。
//!
//! | 字段             | 类型           | 可空 | 说明        |
//! |------------------|----------------|------|-------------|
//! | id               | serial         | NO   | 主键, 自增   |
//! | category         | varchar(20)    | NO   | 分类名      |
//! | seo_title        | varchar(255)   | YES  | SEO 标题    |
//! | seo_keywords     | varchar(255)   | YES  | SEO 关键词   |
//! | seo_description  | varchar(1000)  | YES  | SEO 描述    |
//! | show             | bool           | YES  | 是否显示    |
//! | order_by         | smallint       | YES  | 排序        |
//! | modify_id        | int4           | YES  | 修改人 ID   |
//! | modify_time      | timestamp      | YES  | 修改时间    |
//! | create_id        | int4           | YES  | 创建人 ID   |
//! | create_time      | timestamp      | YES  | 创建时间    |
//!
//! # 本文件用到的 Rust 概念
//!
//! - **`Option<bool>` 的三态**：数据库列可空时，`true`/`false`/`NULL` 三种值
//!   都能表示，所以必须用 `Option<bool>`；业务代码里常用
//!   `show.unwrap_or(true)` 把「未设置」当作「显示」。
//! - **`varchar(1000)` 仍是 `String`**：数据库的长度限制不在 Rust 类型里体现，
//!   所以「超长会被数据库拒绝」这件事需要在 services 层自己校验。
//! - **结构相似的实体各自独立**：哪怕字段几乎一样，也不要「复用一个实体」，
//!   因为表名、列名、可空性都可能不同，混用迟早出错。

use sea_orm::entity::prelude::*;

/// 表名常量
pub const TABLE_NAME: &str = "book_category";

/// 关联关系枚举（空，该表暂未定义关联）
#[derive(Debug, Clone, Copy, EnumIter, DeriveRelation)]
pub enum Relation {}

/// `book_category` 表的行数据模型
#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel, serde::Serialize, serde::Deserialize)]
#[sea_orm(table_name = "book_category")]
pub struct Model {
    /// 主键 ID（自增）
    #[sea_orm(primary_key)]
    pub id: i32,
    /// 分类名（如「计算机」、「文学」）
    pub category: String,
    /// SEO 标题
    pub seo_title: Option<String>,
    /// SEO 关键词
    pub seo_keywords: Option<String>,
    /// SEO 描述
    pub seo_description: Option<String>,
    /// 是否显示（前台分类页是否展示）
    pub show: Option<bool>,
    /// 排序值（越小越靠前）
    pub order_by: Option<i16>,
    /// 最后修改人 ID
    pub modify_id: Option<i32>,
    /// 最后修改时间
    pub modify_time: Option<chrono::NaiveDateTime>,
    /// 创建人 ID
    pub create_id: Option<i32>,
    /// 创建时间
    pub create_time: Option<chrono::NaiveDateTime>,
}

/// 使用 SeaORM 默认的插入/更新行为
impl ActiveModelBehavior for ActiveModel {}
