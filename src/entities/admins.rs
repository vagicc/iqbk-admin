//! admins 表 - 管理员用户
//!
//! | 字段         | 类型          | 可空 | 说明                |
//! |-------------|---------------|------|---------------------|
//! | id          | serial        | NO   | 主键, 自增           |
//! | username    | varchar(16)   | NO   | 登录名              |
//! | password    | varchar(40)   | NO   | SHA1 加密后的密码    |
//! | salt        | bpchar(10)    | NO   | 密码盐              |
//! | email       | varchar(100)  | YES  | 邮箱                |
//! | mobile      | bpchar(11)    | YES  | 手机号              |
//! | role        | int4          | YES  | 所属角色 ID          |
//! | status      | int8          | YES  | 状态: 0=正常, 1=冻结  |
//! | create_time | timestamp     | YES  | 创建时间            |
//! | last_login  | timestamp     | YES  | 最后登录时间         |

use sea_orm::entity::prelude::*;

/// 表名常量
pub const TABLE_NAME: &str = "admins";

/// 关联关系枚举 (空, 该表暂未定义关联)
#[derive(Debug, Clone, Copy, EnumIter, DeriveRelation)]
pub enum Relation {}

#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel, serde::Serialize, serde::Deserialize)]
#[sea_orm(table_name = "admins")]
pub struct Model {
    /// 主键 ID
    #[sea_orm(primary_key)]
    pub id: i32,
    /// 登录用户名 (唯一)
    pub username: String,
    /// SHA1 加密后的密码
    pub password: String,
    /// 密码盐 (10 位随机字符串)
    pub salt: String,
    /// 邮箱 (可空)
    pub email: Option<String>,
    /// 手机号 (可空)
    pub mobile: Option<String>,
    /// 角色 ID (外键 -> roles.id)
    pub role: Option<i32>,
    /// 状态: 0=正常, 1=冻结
    pub status: Option<i64>,
    /// 创建时间
    pub create_time: Option<chrono::NaiveDateTime>,
    /// 最后登录时间
    pub last_login: Option<chrono::NaiveDateTime>,
}

impl ActiveModelBehavior for ActiveModel {}
