//! article 表 - 文章/博客
//!
//! 存储文章的基本信息 (标题、封面、SEO 等), 详细内容在 article_content 表里
//! (通过 article_id 关联)。
//!
//! | 字段             | 类型           | 可空 | 说明                  |
//! |------------------|----------------|------|-----------------------|
//! | id               | serial         | NO   | 主键, 自增             |
//! | title            | varchar(180)   | NO   | 文章标题               |
//! | cover            | varchar(255)   | YES  | 封面图                |
//! | summary          | varchar(255)   | YES  | 摘要                  |
//! | seo_title        | varchar(255)   | YES  | SEO 标题              |
//! | seo_keywords     | varchar(255)   | YES  | SEO 关键词             |
//! | seo_description  | varchar(255)   | YES  | SEO 描述              |
//! | category_id      | int4           | YES  | 分类 ID               |
//! | category         | varchar(20)    | YES  | 分类名                |
//! | columns_id       | int4           | NO   | 所属专栏 ID            |
//! | available        | smallint       | YES  | 阅读权限: 0=免费, 1=登录, 2=私密 |
//! | nav_id           | int4           | YES  | 导航 ID               |
//! | visit            | int8           | NO   | 浏览量                |
//! | collect          | int8           | NO   | 收藏数                |
//! | share            | int8           | NO   | 分享数                |
//! | user_id          | int4           | YES  | 作者 ID               |
//! | username         | varchar(50)    | YES  | 作者名                |
//! | comment_count    | int4           | NO   | 评论数               |
//! | create           | int8           | YES  | 创建时间戳            |
//! | last_time        | timestamp      | YES  | 最后更新时间          |

use sea_orm::entity::prelude::*;

/// 表名常量
pub const TABLE_NAME: &str = "article";

/// 关联关系枚举 (空, 该表暂未定义关联)
#[derive(Debug, Clone, Copy, EnumIter, DeriveRelation)]
pub enum Relation {}

#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel, serde::Serialize, serde::Deserialize)]
#[sea_orm(table_name = "article")]
pub struct Model {
    #[sea_orm(primary_key)]
    pub id: i32,
    pub title: String,
    pub cover: Option<String>,
    pub summary: Option<String>,
    pub seo_title: Option<String>,
    pub seo_keywords: Option<String>,
    pub seo_description: Option<String>,
    pub category_id: Option<i32>,
    pub category: Option<String>,
    pub columns_id: i32,
    /// 阅读权限: 0=免费, 1=登录, 2=私密
    pub available: Option<i16>,
    pub nav_id: Option<i32>,
    pub visit: i64,
    pub collect: i64,
    pub share: i64,
    pub user_id: Option<i32>,
    pub username: Option<String>,
    pub comment_count: i32,
    /// 创建时间戳
    pub create: Option<i64>,
    pub last_time: Option<chrono::NaiveDateTime>,
}

impl ActiveModelBehavior for ActiveModel {}
