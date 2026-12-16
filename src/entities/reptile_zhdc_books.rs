//! reptile_zhdc_books 表 - 中华读书网爬虫书籍
//!
//! | 字段                  | 类型           | 可空 | 说明                  |
//! |-----------------------|----------------|------|-----------------------|
//! | id                    | serial         | NO   | 主键, 自增             |
//! | name                  | varchar(255)   | NO   | 书名                  |
//! | author                | varchar(180)   | YES  | 作者                  |
//! | publishing            | varchar(255)   | YES  | 出版社                |
//! | front_cover           | varchar(255)   | YES  | 封面 URL              |
//! | front_cover_download  | bool           | YES  | 封面是否已下载         |
//! | category              | varchar(20)    | YES  | 分类                  |
//! | description           | varchar(1800)  | YES  | 简介                  |
//! | finish                | bool           | YES  | 是否完结              |
//! | seo_title             | varchar(255)   | YES  | SEO 标题              |
//! | seo_keywords          | varchar(255)   | YES  | SEO 关键词             |
//! | seo_description       | varchar(1000)  | YES  | SEO 描述              |
//! | reptile_url           | varchar(255)   | NO   | 爬虫来源 URL          |
//! | is_published          | bool           | YES  | 是否已发布到正式表     |
//! | create_time           | timestamp      | YES  | 创建时间              |

use sea_orm::entity::prelude::*;

/// 表名常量
pub const TABLE_NAME: &str = "reptile_zhdc_books";

/// 关联关系枚举 (空, 该表暂未定义关联)
#[derive(Debug, Clone, Copy, EnumIter, DeriveRelation)]
pub enum Relation {}

#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel, serde::Serialize, serde::Deserialize)]
#[sea_orm(table_name = "reptile_zhdc_books")]
pub struct Model {
    #[sea_orm(primary_key)]
    pub id: i32,
    pub name: String,
    pub author: Option<String>,
    pub publishing: Option<String>,
    pub front_cover: Option<String>,
    pub front_cover_download: Option<bool>,
    pub category: Option<String>,
    pub description: Option<String>,
    pub finish: Option<bool>,
    pub seo_title: Option<String>,
    pub seo_keywords: Option<String>,
    pub seo_description: Option<String>,
    pub reptile_url: String,
    pub is_published: Option<bool>,
    pub create_time: Option<chrono::NaiveDateTime>,
}

impl ActiveModelBehavior for ActiveModel {}
