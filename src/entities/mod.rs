//! SeaORM 实体 (Entity) 模块入口
//!
//! 本目录下每个 .rs 文件对应数据库里的一张表。
//! SeaORM 的 Entity 使用宏定义表结构，比 Diesel 的 table! 宏更直观。
//!
//! # Entity / Model 的区别
//!
//! - **Entity**: 用 `#[derive(Entity)]` 生成的代码，
//!   包含 `Column` (列枚举)、`PrimaryKey` (主键枚举)、`Relation` (关联)
//!   用于查询构建 (select.filter.order_by 等)
//!
//! - **Model**: 手动定义的普通 Rust struct，带 `#[derive(Model)]`
//!   对应查询结果的行数据。字段类型与数据库列类型对应。
//!
//! # SeaORM 典型用法
//!
//! ```rust,no_run
//! use sea_orm::{EntityTrait, QueryFilter, ColumnTrait};
//! use entity::admins;
//!
//! // 查询单个
//! let admin = admins::Entity::find_by_id(1).one(&db).await.unwrap();
//!
//! // 条件查询
//! let list = admins::Entity::find()
//!     .filter(admins::Column::Username.eq("admin"))
//!     .all(&db).await.unwrap();
//!
//! // 分页
//! use sea_orm::QuerySelect;
//! let page = admins::Entity::find()
//!     .order_by_desc(admins::Column::Id)
//!     .paginate(&db, 18);
//! let page1 = page.fetch_next().await.unwrap();
//! ```
//!
//! # 与 Diesel 的对比
//!
//! | 方面        | Diesel                              | SeaORM                              |
//! |------------|-------------------------------------|-------------------------------------|
//! | 异步        | ❌ 同步                             | ✅ async/await                      |
//! | 查询写法    | `admins.filter(username.eq("x"))`   | `admins::Entity::find().filter(...).all(&db).await` |
//! | 连接管理    | r2d2 Pool                           | sqlx Pool (自动)                    |
//! | 实体生成    | diesel print-schema 自动生成        | sea-orm-cli generate entity 自动生成 |
//! | 手动写实体  | `table! { admins {...} }`           | `entity! { pub admins { ... } }`    |

// ===== 逐个引入表实体 =====
pub mod admins;
pub mod article;
pub mod article_category;
pub mod article_content;
pub mod book_category;
pub mod book_chapters;
pub mod book_chapters_content;
pub mod books;
pub mod column;
pub mod menus;
pub mod record;
pub mod reptile_zhdc_books;
pub mod reptile_zhdc_chapters;
pub mod rights;
pub mod roles;
