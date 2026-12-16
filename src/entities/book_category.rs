//! book_category 表 - 书籍分类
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

use sea_orm::entity::prelude::*;

/// 表名常量
pub const TABLE_NAME: &str = "book_category";

/// 关联关系枚举 (空, 该表暂未定义关联)
#[derive(Debug, Clone, Copy, EnumIter, DeriveRelation)]
pub enum Relation {}

#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel, serde::Serialize, serde::Deserialize)]
#[sea_orm(table_name = "book_category")]
pub struct Model {
    #[sea_orm(primary_key)]
    pub id: i32,
    pub category: String,
    pub seo_title: Option<String>,
    pub seo_keywords: Option<String>,
    pub seo_description: Option<String>,
    pub show: Option<bool>,
    pub order_by: Option<i16>,
    pub modify_id: Option<i32>,
    pub modify_time: Option<chrono::NaiveDateTime>,
    pub create_id: Option<i32>,
    pub create_time: Option<chrono::NaiveDateTime>,
}

impl ActiveModelBehavior for ActiveModel {}
