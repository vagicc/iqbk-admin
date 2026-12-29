//! `column` 表 —— 专栏（付费专栏）
//!
//! 注意表名是 `column`，与 SQL 关键字同名，写原生 SQL 时必须加引号（`"column"`）。
//! SeaORM 生成的查询会自动加引号，所以在 ORM 里可以直接用。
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
//!
//! # 本文件用到的 Rust 概念
//!
//! - **模块名与关键字冲突**：模块名 `column` 不是 Rust 关键字，可以直接用；
//!   但如果某个字段想叫 `type`，就得写 `r#type`（原始标识符）。
//! - **金额用 `BigDecimal`**：`price` 是 `money` 类型，用浮点会出现
//!   `0.1 + 0.2 != 0.3` 这类精度问题，`BigDecimal` 精确到分，适合做金额计算。
//! - **`Option` 表达「未填写」**：`amount`（章节数）可空，因为新建专栏时
//!   还没章节；而 `visit`/`collect`/`complete` 是 `NOT NULL`，永远有值。

use sea_orm::entity::prelude::*;

/// 表名常量
pub const TABLE_NAME: &str = "column";

/// 关联关系枚举（空，该表暂未定义关联）
#[derive(Debug, Clone, Copy, EnumIter, DeriveRelation)]
pub enum Relation {}

/// `column` 表的行数据模型
#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel, serde::Serialize, serde::Deserialize)]
#[sea_orm(table_name = "column")]
pub struct Model {
    /// 主键 ID（自增）
    #[sea_orm(primary_key)]
    pub id: i32,
    /// 专栏标题
    pub title: String,
    /// 副标题（列表页第二行小字）
    pub subhead: String,
    /// 封面图地址
    pub surface_plot: Option<String>,
    /// 作者名
    pub author: Option<String>,
    /// 专栏简介（详情页长篇介绍）
    pub excerpt: Option<String>,
    /// 价格：PostgreSQL `Money` 类型 -> `bigdecimal::BigDecimal`
    pub price: Option<bigdecimal::BigDecimal>,
    /// 浏览量
    pub visit: i64,
    /// 收藏数
    pub collect: i64,
    /// 章节数量（可由 article 表统计得到，这里冗余以提升列表性能）
    pub amount: Option<i32>,
    /// 完成度（0~100 的百分比）
    pub complete: i32,
    /// SEO 标题
    pub seo_title: Option<String>,
    /// SEO 关键词
    pub seo_keywords: Option<String>,
    /// SEO 描述
    pub seo_description: Option<String>,
    /// 创建人 ID（外键 -> `admins.id`）
    pub create_id: Option<i32>,
    /// 创建时间
    pub create_time: Option<chrono::NaiveDateTime>,
}

/// 使用 SeaORM 默认的插入/更新行为
impl ActiveModelBehavior for ActiveModel {}
