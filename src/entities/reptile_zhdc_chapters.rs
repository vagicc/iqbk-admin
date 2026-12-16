//! reptile_zhdc_chapters 表 - 爬虫章节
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

use sea_orm::entity::prelude::*;

/// 表名常量
pub const TABLE_NAME: &str = "reptile_zhdc_chapters";

/// 关联关系枚举 (空, 该表暂未定义关联)
#[derive(Debug, Clone, Copy, EnumIter, DeriveRelation)]
pub enum Relation {}

#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel, serde::Serialize, serde::Deserialize)]
#[sea_orm(table_name = "reptile_zhdc_chapters")]
pub struct Model {
    #[sea_orm(primary_key)]
    pub id: i32,
    pub zhdc_books_id: i32,
    pub book_name: Option<String>,
    pub title: String,
    pub content: Option<String>,
    pub publish: Option<bool>,
    pub seo_title: Option<String>,
    pub seo_keywords: Option<String>,
    pub seo_description: Option<String>,
    pub reptile_url: String,
    pub create_time: Option<chrono::NaiveDateTime>,
}

impl ActiveModelBehavior for ActiveModel {}
