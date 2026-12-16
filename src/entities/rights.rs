//! rights 表 - 权限定义
//!
//! 每个 URL 路径对应一个权限记录。角色组的 rights 数组就是这些权限的 ID。
//!
//! | 字段          | 类型           | 可空 | 说明           |
//! |---------------|----------------|------|----------------|
//! | right_id      | serial         | NO   | 主键, 自增      |
//! | right_name    | varchar(30)    | YES  | 权限名称        |
//! | path_full     | varchar(255)   | NO   | 完整 URL 路径   |
//! | right_detail  | varchar(30)    | YES  | 权限说明        |

use sea_orm::entity::prelude::*;

/// 表名常量
pub const TABLE_NAME: &str = "rights";

/// 关联关系枚举 (空, 该表暂未定义关联)
#[derive(Debug, Clone, Copy, EnumIter, DeriveRelation)]
pub enum Relation {}

#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel, serde::Serialize, serde::Deserialize)]
#[sea_orm(table_name = "rights")]
pub struct Model {
    #[sea_orm(primary_key)]
    pub right_id: i32,
    /// 权限名称 (可选)
    pub right_name: Option<String>,
    /// 完整 URL 路径, 如 "admins/index"
    pub path_full: String,
    /// 权限说明
    pub right_detail: Option<String>,
}

impl ActiveModelBehavior for ActiveModel {}
