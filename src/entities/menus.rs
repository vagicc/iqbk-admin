//! menus 表 - 菜单/导航
//!
//! 支持多级菜单 (通过 parent 字段自引用)。level 区分一级菜单 (1) 和二级菜单 (2)。
//!
//! | 字段          | 类型           | 可空 | 说明                  |
//! |---------------|----------------|------|-----------------------|
//! | id            | serial         | NO   | 主键, 自增             |
//! | order_by      | smallint       | NO   | 排序权重               |
//! | path_full     | varchar(255)   | YES  | 完整路径               |
//! | name          | varchar(20)    | NO   | 菜单名                 |
//! | level         | smallint       | YES  | 层级: 1=一级, 2=二级   |
//! | parent        | int4           | YES  | 父菜单 ID              |
//! | icon          | varchar(50)    | YES  | 图标类名               |
//! | department    | int4           | YES  | 部门分组               |
//! | is_show       | bool           | NO   | 是否显示               |

use sea_orm::entity::prelude::*;

/// 表名常量
pub const TABLE_NAME: &str = "menus";

/// 关联关系枚举 (空, 该表暂未定义关联)
#[derive(Debug, Clone, Copy, EnumIter, DeriveRelation)]
pub enum Relation {}

#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel, serde::Serialize, serde::Deserialize)]
#[sea_orm(table_name = "menus")]
pub struct Model {
    #[sea_orm(primary_key)]
    pub id: i32,
    /// 排序权重
    pub order_by: i16,
    /// 完整路径
    pub path_full: Option<String>,
    /// 菜单名
    pub name: String,
    /// 层级: 1=一级, 2=二级
    pub level: Option<i16>,
    /// 父菜单 ID (一级菜单为 None)
    pub parent: Option<i32>,
    /// 图标类名
    pub icon: Option<String>,
    /// 部门分组
    pub department: Option<i32>,
    /// 是否显示
    pub is_show: bool,
}

impl ActiveModelBehavior for ActiveModel {}
