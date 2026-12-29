//! `menus` 表 —— 后台菜单 / 导航
//!
//! 左侧菜单树的数据来源。支持两级菜单：`level=1` 为一级菜单，
//! `level=2` 时用 `parent` 指向一级菜单的 ID（**自引用**结构）。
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
//!
//! # 菜单表在鉴权中的作用
//!
//! `path_full`（如 `admins/index`）是与 [`rights`](super::rights) 表、
//! `Session` 提取器里 `url_path` 对齐的「权限粒度」。
//! 左侧菜单渲染时，还靠它和当前请求路径比较来决定哪一项高亮。
//!
//! # 本文件用到的 Rust 概念
//!
//! - **自引用（树形结构）**：`parent: Option<i32>` 指向本表的 `id`，
//!   数据库层面就是一个「邻接表」；在 Rust 侧服务层会用
//!   `HashMap` 分组把它组装成两层树（见 `services::menus`）。
//! - **`Option` 表达「没有父级」**：一级菜单没有父菜单，用 `None` 而不是 `0`，
//!   避免「0 是不是特殊 ID」这种歧义。
//! - **`NOT NULL` 排序字段**：`order_by` 非空，保证任何菜单都能参与排序，
//!   不会出现「NULL 排哪儿」的数据库差异问题。

use sea_orm::entity::prelude::*;

/// 表名常量
pub const TABLE_NAME: &str = "menus";

/// 关联关系枚举（空，该表暂未定义关联）
#[derive(Debug, Clone, Copy, EnumIter, DeriveRelation)]
pub enum Relation {}

/// `menus` 表的行数据模型
#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel, serde::Serialize, serde::Deserialize)]
#[sea_orm(table_name = "menus")]
pub struct Model {
    /// 主键 ID（自增）
    #[sea_orm(primary_key)]
    pub id: i32,
    /// 排序权重（越小越靠前）
    pub order_by: i16,
    /// 完整路径（如 `admins/index`，同时作为权限路径与高亮匹配依据）
    pub path_full: Option<String>,
    /// 菜单显示名
    pub name: String,
    /// 层级: 1=一级菜单, 2=二级菜单
    pub level: Option<i16>,
    /// 父菜单 ID（一级菜单为 `None`）
    pub parent: Option<i32>,
    /// 图标类名（如 `layui-icon-home`，直接写进模板的 class）
    pub icon: Option<String>,
    /// 部门分组（用于按部门划分菜单，0/None 表示公共）
    pub department: Option<i32>,
    /// 是否显示（`false` 时该菜单及其子项都不渲染）
    pub is_show: bool,
}

/// 使用 SeaORM 默认的插入/更新行为
impl ActiveModelBehavior for ActiveModel {}
