//! record 表 - 操作日志
//!
//! | 字段         | 类型           | 可空 | 说明           |
//! |--------------|----------------|------|----------------|
//! | id           | serial         | NO   | 主键, 自增      |
//! | table_id     | int4           | NO   | 关联表的记录 ID |
//! | table_name   | varchar(180)   | NO   | 表名            |
//! | user_id      | int4           | NO   | 操作人 ID       |
//! | username     | varchar(18)    | NO   | 操作人用户名    |
//! | action       | varchar(180)   | NO   | 操作描述        |
//! | ip           | varchar(45)    | NO   | 操作来源 IP     |
//! | record_time  | timestamp      | NO   | 操作时间        |

use sea_orm::entity::prelude::*;

/// 表名常量
pub const TABLE_NAME: &str = "record";

/// 关联关系枚举 (空, 该表暂未定义关联)
#[derive(Debug, Clone, Copy, EnumIter, DeriveRelation)]
pub enum Relation {}

#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel, serde::Serialize, serde::Deserialize)]
#[sea_orm(table_name = "record")]
pub struct Model {
    #[sea_orm(primary_key)]
    pub id: i32,
    /// 关联表的记录 ID
    pub table_id: i32,
    /// 表名, 如 "admins", "article"
    pub table_name: String,
    /// 操作人 ID
    pub user_id: i32,
    pub username: String,
    /// 操作描述, 如 "新建管理员"
    pub action: String,
    /// 操作来源 IP
    pub ip: String,
    /// 操作时间
    pub record_time: chrono::NaiveDateTime,
}

impl ActiveModelBehavior for ActiveModel {}
