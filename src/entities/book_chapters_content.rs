//! book_chapters_content 表 - 章节正文内容
//!
//! 与 book_chapters 表一对一关系 (通过 chapter_id 关联)。
//!
//! 注意: chapter_id 是主键, 不是自增, 由外部 (book_chapters 表) 传入。
//!
//! | 字段         | 类型        | 可空 | 说明                        |
//! |--------------|-------------|------|-----------------------------|
//! | chapter_id   | int4        | NO   | 主键, 关联 book_chapters.id |
//! | content      | text        | NO   | 章节正文                    |
//! | last_time    | timestamp   | YES  | 最后更新时间                |

use sea_orm::entity::prelude::*;

/// 表名常量
pub const TABLE_NAME: &str = "book_chapters_content";

/// 关联关系枚举 (空, 该表暂未定义关联)
#[derive(Debug, Clone, Copy, EnumIter, DeriveRelation)]
pub enum Relation {}

#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel, serde::Serialize, serde::Deserialize)]
#[sea_orm(table_name = "book_chapters_content")]
pub struct Model {
    /// 与 book_chapters.id 关联 (不是自增主键)
    #[sea_orm(primary_key)]
    pub chapter_id: i32,
    /// 章节正文
    pub content: String,
    pub last_time: Option<chrono::NaiveDateTime>,
}

impl ActiveModelBehavior for ActiveModel {}
