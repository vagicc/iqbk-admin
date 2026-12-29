//! `comments` 表 —— 文章与书籍通用评论
//!
//! 亮点是**一张表存两种业务对象的评论**：靠 `target_type` 区分
//! （`1`=书籍，`2`=文章，见 [`TARGET_BOOK`] / [`TARGET_ARTICLE`]）。
//!
//! # 复合主键（重要）
//!
//! 本表主键是 `(id, target_type)` 两列组合，因此：
//! - 查询/修改单条评论时**必须同时提供**这两个条件，否则会命中另一业务的同 ID 评论；
//! - `auto_increment = false`：`id` 由业务层自行分配（不同 target_type 各自编号），
//!   数据库不做自增。
//!
//! 评论支持楼中楼：`root_id` 指第一层评论，`parent_id` 指直接父评论。
//!
//! # 本文件用到的 Rust 概念
//!
//! - **两个 `#[sea_orm(primary_key)]` 字段**：SeaORM 支持复合主键，
//!   生成的 `PrimaryKey` 枚举里会有 `Id`、`TargetType` 两个变体。
//! - **`ipnetwork::IpNetwork`**：数据库 `inet` 类型的映射，比存字符串更省空间、
//!   还能直接做网段判断（判断「这个 IP 是否来自内网」等）。
//! - **`chrono::DateTime<Utc>`**：带时区的 UTC 时间；
//!   与 `NaiveDateTime`（不带时区）的区别是「它明确知道自己是 UTC」。
//! - **常量 `pub const`**：`TARGET_BOOK` / `TARGET_ARTICLE` 是编译期常量，
//!   用常量代替裸数字 `1` / `2`，读代码时不用猜含义，也不会写错。
//! - **`bool` / `i16` / `i32` 的选择**：`is_top`（是否置顶）用 `bool`，
//!   `status`（0=待审,1=通过,2=拒绝）用 `i16`，计数用 `i32`。

use sea_orm::entity::prelude::*;

/// 表名常量
pub const TABLE_NAME: &str = "comments";

/// 评论目标类型：书籍
pub const TARGET_BOOK: i16 = 1;

/// 评论目标类型：文章
pub const TARGET_ARTICLE: i16 = 2;

/// 关联关系枚举（空，该表暂未定义关联）
#[derive(Debug, Clone, Copy, EnumIter, DeriveRelation)]
pub enum Relation {}

/// `comments` 表的行数据模型
#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel, serde::Serialize, serde::Deserialize)]
#[sea_orm(table_name = "comments")]
pub struct Model {
    /// 评论 ID（复合主键之一；不自增，由业务层分配）
    #[sea_orm(primary_key, auto_increment = false)]
    pub id: i64,
    /// 目标类型：1=书籍, 2=文章（复合主键之一）
    #[sea_orm(primary_key, auto_increment = false)]
    pub target_type: i16,
    /// 被评论对象的 ID（`books.id` 或 `article.id`，取决于 `target_type`）
    pub target_id: i64,
    /// 楼层根评论 ID（一级评论为 None，楼中楼回复时为根评论 ID）
    pub root_id: Option<i64>,
    /// 直接父评论 ID（回复「回复」时使用，用于构建回复树）
    pub parent_id: Option<i64>,
    /// 被回复者的用户 ID（前端显示「回复 @xxx」）
    pub reply_user_id: Option<i32>,
    /// 被回复者的用户名（冗余存储，避免每次查用户表）
    pub reply_username: Option<String>,
    /// 评论者用户 ID（未登录访客为 None）
    pub user_id: Option<i32>,
    /// 评论者用户名（已登录用户冗余记录，保证历史可读）
    pub username: String,
    /// 评论正文
    pub content: String,
    /// 评分（1~5 星，书籍评论使用；文章评论通常为 None）
    pub rating: Option<i16>,
    /// 点赞数
    pub like_count: i32,
    /// 回复数（冗余计数，列表页直接显示，避免 N+1 查询）
    pub reply_count: i32,
    /// 审核状态：0=待审核, 1=已通过, 2=已拒绝
    pub status: i16,
    /// 是否置顶
    pub is_top: bool,
    /// 评论者客户端 IP（数据库 `inet` 类型）
    pub client_ip: Option<ipnetwork::IpNetwork>,
    /// IP 归属地（如「陕西 西安」，由离线 IP 库解析后存入）
    pub ip_location: Option<String>,
    /// 浏览器 User-Agent（风控与问题排查用）
    pub user_agent: Option<String>,
    /// 创建时间（UTC）
    pub create_time: chrono::DateTime<chrono::Utc>,
    /// 更新时间（UTC，未编辑过为 None）
    pub update_time: Option<chrono::DateTime<chrono::Utc>>,
}

/// 使用 SeaORM 默认的插入/更新行为
impl ActiveModelBehavior for ActiveModel {}
