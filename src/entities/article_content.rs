//! article_content 表 - 文章正文内容
//!
//! 与 article 表一对一关系 (通过 article_id 关联)。
//! 因为正文可能很长 (TEXT 类型), 单独拆表减少 article 表的体积。
//!
//! 注意: article_id 是主键, 不是自增, 由外部 (article 表) 传入。
//!
//! | 字段         | 类型        | 可空 | 说明                   |
//! |--------------|-------------|------|------------------------|
//! | article_id   | int4        | NO   | 主键, 关联 article.id  |
//! | content      | text        | NO   | 文章正文               |
//! | last_time    | timestamp   | YES  | 最后更新时间           |

use sea_orm::entity::prelude::*;

/// 表名常量
pub const TABLE_NAME: &str = "article_content";

/// 关联关系枚举 (空, 该表暂未定义关联)
#[derive(Debug, Clone, Copy, EnumIter, DeriveRelation)]
pub enum Relation {}

#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel, serde::Serialize, serde::Deserialize)]
#[sea_orm(table_name = "article_content")]
pub struct Model {
    /// 与 article.id 关联 (不是自增主键)
    #[sea_orm(primary_key)]
    pub article_id: i32,
    /// 文章正文 (HTML 或 Markdown)
    pub content: String,
    pub last_time: Option<chrono::NaiveDateTime>,
}

impl ActiveModelBehavior for ActiveModel {}
