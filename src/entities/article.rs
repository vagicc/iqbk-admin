//! `article` 表 —— 文章 / 博客
//!
//! 只存文章「列表页需要的信息」（标题、封面、SEO、统计数），
//! 正文在 `article_content` 表里通过 `article_id` 关联 ——
//! 这样列表查询不会把大字段（TEXT）一起读出来，速度更快。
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
//!
//! # 本文件用到的 Rust 概念
//!
//! - **`NOT NULL` 列 → 非 Option 类型**：`title: String`、`visit: i64`
//!   在数据库里是 `NOT NULL`，所以 Rust 侧不需要 `Option` 包裹。
//!   反过来，非 `Option` 的字段永远有值，用的时候不必 `unwrap`。
//! - **`i16` 承载枚举值**：`available` 用 `Option<i16>` 表示「阅读权限」，
//!   取值含义写在字段文档里（0 免费 / 1 登录 / 2 私密）。
//!   追求更强类型安全时可用 `#[derive(DbEnum)]` 定义真正的 Rust 枚举。
//! - **时间字段两种表示**：`create` 是 `i64` 时间戳（旧系统遗留），
//!   `last_time` 是 `NaiveDateTime` —— 同一张表里两种表示并存是历史包袱，
//!   写业务代码时要看清类型，不要混用。

use sea_orm::entity::prelude::*;

/// 表名常量
pub const TABLE_NAME: &str = "article";

/// 关联关系枚举（空，该表暂未定义关联）
#[derive(Debug, Clone, Copy, EnumIter, DeriveRelation)]
pub enum Relation {}

/// `article` 表的行数据模型
#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel, serde::Serialize, serde::Deserialize)]
#[sea_orm(table_name = "article")]
pub struct Model {
    /// 主键 ID（自增）
    #[sea_orm(primary_key)]
    pub id: i32,
    /// 文章标题
    pub title: String,
    /// 封面图地址
    pub cover: Option<String>,
    /// 摘要（列表页显示，通常是正文前几十个字）
    pub summary: Option<String>,
    /// SEO 标题
    pub seo_title: Option<String>,
    /// SEO 关键词
    pub seo_keywords: Option<String>,
    /// SEO 描述
    pub seo_description: Option<String>,
    /// 文章分类 ID（外键 -> `article_category.id`）
    pub category_id: Option<i32>,
    /// 分类名（冗余字段）
    pub category: Option<String>,
    /// 所属专栏 ID（外键 -> `column.id`，不可空表示文章必须归属某专栏）
    pub columns_id: i32,
    /// 阅读权限: 0=免费, 1=登录, 2=私密
    pub available: Option<i16>,
    /// 导航 ID（前台导航栏位置）
    pub nav_id: Option<i32>,
    /// 浏览量
    pub visit: i64,
    /// 收藏数
    pub collect: i64,
    /// 分享数
    pub share: i64,
    /// 作者用户 ID（外键 -> `admins.id`）
    pub user_id: Option<i32>,
    /// 作者名（冗余字段，避免列表页 join）
    pub username: Option<String>,
    /// 评论数
    pub comment_count: i32,
    /// 创建时间戳（Unix 秒，旧系统遗留字段）
    pub create: Option<i64>,
    /// 最后更新时间
    pub last_time: Option<chrono::NaiveDateTime>,
}

/// 使用 SeaORM 默认的插入/更新行为
impl ActiveModelBehavior for ActiveModel {}
