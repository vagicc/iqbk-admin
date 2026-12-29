//! `rights` 表 —— 权限点定义
//!
//! 每一行 = 一个「可访问的路径」。角色组（[`roles`](super::roles)）的
//! `rights` 数组存的就是这些权限 ID，鉴权时用它判断「某角色能否访问某路径」。
//!
//! | 字段          | 类型           | 可空 | 说明           |
//! |---------------|----------------|------|----------------|
//! | right_id      | serial         | NO   | 主键, 自增      |
//! | right_name    | varchar(30)    | YES  | 权限名称        |
//! | path_full     | varchar(255)   | NO   | 完整 URL 路径   |
//! | right_detail  | varchar(30)    | YES  | 权限说明        |
//!
//! # 注意主键字段名
//!
//! 主键不叫 `id` 而叫 `right_id`，所以查询单条时不能写 `find_by_id`，
//! 需要 `find_by_id` 的等价写法或者用 `filter(Column::RightId.eq(x))`。
//! 这是历史表结构遗留，改列名会影响已有 SQL，故保持不变。
//!
//! # 本文件用到的 Rust 概念
//!
//! - **列名 → 枚举变体的命名转换**：`right_id` 会被 SeaORM 转成
//!   `Column::RightId`（snake_case → PascalCase），写查询时按变体名访问。
//! - **`NOT NULL` 的 `path_full`**：路径是权限的唯一标识，必须非空；
//!   而 `right_name` / `right_detail` 只是给人看的描述，可以为空。

use sea_orm::entity::prelude::*;

/// 表名常量
pub const TABLE_NAME: &str = "rights";

/// 关联关系枚举（空，该表暂未定义关联）
#[derive(Debug, Clone, Copy, EnumIter, DeriveRelation)]
pub enum Relation {}

/// `rights` 表的行数据模型
#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel, serde::Serialize, serde::Deserialize)]
#[sea_orm(table_name = "rights")]
pub struct Model {
    /// 主键（自增）；字段名是 `right_id` 而非 `id`
    #[sea_orm(primary_key)]
    pub right_id: i32,
    /// 权限名称（可选，如「管理员列表」）
    pub right_name: Option<String>,
    /// 完整 URL 路径, 如 `admins/index`
    ///
    /// 与 `menus.path_full`、`Session.url_path` 使用同一套两段式格式，
    /// 三者对得上才能完成鉴权与菜单高亮。
    pub path_full: String,
    /// 权限说明（备注用）
    pub right_detail: Option<String>,
}

/// 使用 SeaORM 默认的插入/更新行为
impl ActiveModelBehavior for ActiveModel {}
