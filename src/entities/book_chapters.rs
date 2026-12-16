//! book_chapters 表 - 书籍章节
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
//! | seo_description  | varchar(1000)  | YES  | SEO 描述          |
//! | create_id        | int4           | YES  | 创建人 ID         |
//! | create           | int8           | YES  | 创建时间戳        |
//! | last_time        | timestamp      | YES  | 最后更新时间      |

use sea_orm::entity::prelude::*;

/// 表名常量
pub const TABLE_NAME: &str = "book_chapters";

/// 关联关系枚举 (空, 该表暂未定义关联)
#[derive(Debug, Clone, Copy, EnumIter, DeriveRelation)]
pub enum Relation {}

#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel, serde::Serialize, serde::Deserialize)]
#[sea_orm(table_name = "book_chapters")]
pub struct Model {
    #[sea_orm(primary_key)]
    pub id: i32,
    pub book_id: i32,
    pub book_name: Option<String>,
    pub author: Option<String>,
    pub title: String,
    pub visit: i64,
    /// 上一章 ID
    pub previous: Option<i32>,
    /// 下一章 ID
    pub next: Option<i32>,
    pub publish: Option<bool>,
    pub seo_title: Option<String>,
    pub seo_keywords: Option<String>,
    pub seo_description: Option<String>,
    pub create_id: Option<i32>,
    pub create: Option<i64>,
    pub last_time: Option<chrono::NaiveDateTime>,
}

impl ActiveModelBehavior for ActiveModel {}
