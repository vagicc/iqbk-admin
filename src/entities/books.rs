//! books 表 - 书籍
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

use sea_orm::entity::prelude::*;

/// 表名常量
pub const TABLE_NAME: &str = "books";

/// 关联关系枚举 (空, 该表暂未定义关联)
#[derive(Debug, Clone, Copy, EnumIter, DeriveRelation)]
pub enum Relation {}

#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel, serde::Serialize, serde::Deserialize)]
#[sea_orm(table_name = "books")]
pub struct Model {
    #[sea_orm(primary_key)]
    pub id: i32,
    pub name: String,
    pub author: Option<String>,
    pub publisher: Option<String>,
    pub front_cover: Option<String>,
    /// PostgreSQL Money 类型 -> bigdecimal::BigDecimal
    pub price: Option<bigdecimal::BigDecimal>,
    pub category_id: Option<i32>,
    pub category: Option<String>,
    pub description: Option<String>,
    /// 是否完结
    pub finish: Option<bool>,
    pub collect: Option<i64>,
    pub seo_title: Option<String>,
    pub seo_keywords: Option<String>,
    pub seo_description: Option<String>,
    // pub comment_count: i32,
    pub create_id: Option<i32>,
    pub create_time: Option<chrono::NaiveDateTime>,
}

impl ActiveModelBehavior for ActiveModel {}
