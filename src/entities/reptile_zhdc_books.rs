//! `reptile_zhdc_books` 表 —— 爬虫抓取的「中华读书网」书籍
//!
//! 爬虫数据先落到这张「暂存表」，人工审核后再发布到正式的 `books` 表。
//! `is_published` 标记是否已发布，`reptile_url` 记录来源地址（去重与溯源）。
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
//!
//! # 本文件用到的 Rust 概念
//!
//! - **「暂存表 + 发布标记」模式**：外部数据不可信，先落暂存表、再人工审核，
//!   这条链路在类型上体现为「两张不同的 Model」，而不是加一个 `source` 字段，
//!   好处是正式表的字段约束更严格、查询代码更简单。
//! - **`reptile_url: String`（NOT NULL）**：来源 URL 是去重的唯一依据，
//!   所以数据库强制要求填写，避免出现「不知道从哪抓的」脏数据。
//! - **`Option<bool>` 的 `front_cover_download`**：封面下载是异步过程，
//!   `None` 表示「还没开始下载」，`Some(false)` 表示下载失败，`Some(true)` 表示成功。

use sea_orm::entity::prelude::*;

/// 表名常量
pub const TABLE_NAME: &str = "reptile_zhdc_books";

/// 关联关系枚举（空，该表暂未定义关联）
#[derive(Debug, Clone, Copy, EnumIter, DeriveRelation)]
pub enum Relation {}

/// `reptile_zhdc_books` 表的行数据模型
#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel, serde::Serialize, serde::Deserialize)]
#[sea_orm(table_name = "reptile_zhdc_books")]
pub struct Model {
    /// 主键 ID（自增）
    #[sea_orm(primary_key)]
    pub id: i32,
    /// 书名（从来源页面解析得到）
    pub name: String,
    /// 作者
    pub author: Option<String>,
    /// 出版社（字段名沿用来源网站的拼写 `publishing`）
    pub publishing: Option<String>,
    /// 封面图原始 URL（第三方站点地址）
    pub front_cover: Option<String>,
    /// 封面是否已下载到本地 `static/` 目录
    pub front_cover_download: Option<bool>,
    /// 分类名
    pub category: Option<String>,
    /// 书籍简介
    pub description: Option<String>,
    /// 是否完结
    pub finish: Option<bool>,
    /// SEO 标题
    pub seo_title: Option<String>,
    /// SEO 关键词
    pub seo_keywords: Option<String>,
    /// SEO 描述
    pub seo_description: Option<String>,
    /// 爬虫来源 URL（用于去重与二次抓取）
    pub reptile_url: String,
    /// 是否已发布到正式的 `books` 表
    pub is_published: Option<bool>,
    /// 抓取入库时间
    pub create_time: Option<chrono::NaiveDateTime>,
}

/// 使用 SeaORM 默认的插入/更新行为
impl ActiveModelBehavior for ActiveModel {}
