//! `article_category` 表 —— 文章分类
//!
//! 文章的「分类字典」。文章表里同时存了 `category_id`（用于关联）
//! 和 `category`（分类名冗余），所以分类改名时要注意同步两处。
//!
//! | 字段             | 类型           | 可空 | 说明        |
//! |------------------|----------------|------|-------------|
//! | id               | serial         | NO   | 主键, 自增   |
//! | category         | varchar(20)    | NO   | 分类名      |
//! | seo_title        | varchar(255)   | YES  | SEO 标题    |
//! | seo_keywords     | varchar(255)   | YES  | SEO 关键词   |
//! | seo_description  | varchar(255)   | YES  | SEO 描述    |
//! | show             | smallint       | NO   | 是否显示    |
//! | order_by         | smallint       | YES  | 排序        |
//! | modify_id        | int4           | YES  | 修改人 ID   |
//! | modify_time      | timestamp      | YES  | 修改时间    |
//! | create_id        | int4           | YES  | 创建人 ID   |
//! | create_time      | timestamp      | YES  | 创建时间    |
//!
//! # 本文件用到的 Rust 概念
//!
//! - **`smallint → i16`**：分类的 `show` / `order_by` 是 `smallint`，
//!   对应 Rust 的 `i16`（16 位有符号整数），范围 -32768..=32767。
//! - **`NOT NULL` 与 `Option` 的对应关系**：`category` / `show` 非空 → 无 `Option`；
//!   其余可空列 → `Option<T>`。这就是「用类型表达数据库约束」。
//! - **审计字段成对出现**：`create_id/create_time`（谁建的）+
//!   `modify_id/modify_time`（谁最后改的），几乎所有字典表都是这个模式。

use sea_orm::entity::prelude::*;

/// 表名常量
pub const TABLE_NAME: &str = "article_category";

/// 关联关系枚举（空，该表暂未定义关联）
#[derive(Debug, Clone, Copy, EnumIter, DeriveRelation)]
pub enum Relation {}

/// `article_category` 表的行数据模型
#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel, serde::Serialize, serde::Deserialize)]
#[sea_orm(table_name = "article_category")]
pub struct Model {
    /// 主键 ID（自增）
    #[sea_orm(primary_key)]
    pub id: i32,
    /// 分类名（如「Rust 教程」）
    pub category: String,
    /// SEO 标题
    pub seo_title: Option<String>,
    /// SEO 关键词
    pub seo_keywords: Option<String>,
    /// SEO 描述
    pub seo_description: Option<String>,
    /// 是否显示（前台是否出现该分类）
    pub show: i16,
    /// 排序值（越小越靠前）
    pub order_by: Option<i16>,
    /// 最后修改人 ID（外键 -> `admins.id`）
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
