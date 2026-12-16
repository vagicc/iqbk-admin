//! column 表 - 专栏 (付费专栏)
//!
//! | 字段             | 类型           | 可空 | 说明               |
//! |------------------|----------------|------|--------------------|
//! | id               | serial         | NO   | 主键, 自增          |
//! | title            | varchar(50)    | NO   | 专栏标题           |
//! | subhead          | varchar(80)    | NO   | 副标题             |
//! | surface_plot     | varchar(255)   | YES  | 封面图             |
//! | author           | varchar(50)    | YES  | 作者               |
//! | excerpt          | text           | YES  | 专栏简介           |
//! | price            | money          | YES  | 价格 (BigDecimal)  |
//! | visit            | int8           | NO   | 浏览量             |
//! | collect          | int8           | NO   | 收藏数             |
//! | amount           | int4           | YES  | 章节数量           |
//! | complete         | int4           | NO   | 完成度             |
//! | seo_title        | varchar(255)   | YES  | SEO 标题           |
//! | seo_keywords     | varchar(255)   | YES  | SEO 关键词          |
//! | seo_description  | varchar(255)   | YES  | SEO 描述           |
//! | create_id        | int4           | YES  | 创建人 ID          |
//! | create_time      | timestamp      | YES  | 创建时间           |

use sea_orm::entity::prelude::*;

/// 表名常量
pub const TABLE_NAME: &str = "column";

/// 关联关系枚举 (空, 该表暂未定义关联)
#[derive(Debug, Clone, Copy, EnumIter, DeriveRelation)]
pub enum Relation {}

#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel, serde::Serialize, serde::Deserialize)]
#[sea_orm(table_name = "column")]
pub struct Model {
    #[sea_orm(primary_key)]
    pub id: i32,
    pub title: String,
    pub subhead: String,
    pub surface_plot: Option<String>,
    pub author: Option<String>,
    pub excerpt: Option<String>,
    /// PostgreSQL Money 类型 -> bigdecimal::BigDecimal
    pub price: Option<bigdecimal::BigDecimal>,
    pub visit: i64,
    pub collect: i64,
    pub amount: Option<i32>,
    pub complete: i32,
    pub seo_title: Option<String>,
    pub seo_keywords: Option<String>,
    pub seo_description: Option<String>,
    pub create_id: Option<i32>,
    pub create_time: Option<chrono::NaiveDateTime>,
}

impl ActiveModelBehavior for ActiveModel {}
