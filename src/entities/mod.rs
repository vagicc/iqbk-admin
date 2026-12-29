//! SeaORM 实体（Entity）模块入口
//!
//! 本目录下每个 `.rs` 文件对应数据库里的一张表，是「数据库结构在 Rust 里的镜像」。
//! 上层的 services 只管调用 `Entity::find()` 之类的 API，不用再写 SQL 字符串。
//!
//! # Entity / Model 的区别（新手最容易混淆的地方）
//!
//! - **Entity**：由 `#[derive(DeriveEntityModel)]` 自动生成的一组「类型 + 枚举」，
//!   包含 `Entity`（表）、`Column`（列枚举）、`PrimaryKey`（主键枚举）、
//!   `Relation`（关联）以及 `ActiveModel`（可写模型）。
//!   用法是查询构建：`Entity::find().filter(Column::Username.eq("admin"))`。
//!
//! - **Model**：本文件里手写的普通 Rust struct，代表「查询出来的一行数据」。
//!   字段与数据库列一一对应，可空列用 `Option<T>` 表达。
//!
//! - **ActiveModel**：由宏生成的「部分字段 + 变更标记」结构，
//!   用于 insert/update，`Set(x)` 表示要写、`NotSet` 表示不动这一列。
//!
//! # 为什么可空列必须用 `Option<T>`?
//!
//! 数据库的 `NULL` 在 Rust 里没有对应的 `null` 值，`Option<T>` 正是它的类型级表达：
//! 编译期就强制你处理「这一列可能没有值」的情况，不会像其它语言那样在运行时
//! 突然拿到 null 而崩溃。
//!
//! # 本文件用到的 Rust 概念
//!
//! - **`pub mod`**：逐一声明 16 张表的实体模块，外部通过
//!   `crate::entities::admins::Entity` 访问。
//! - **约定优于配置**：`migrations/` 里建的每张表，这里都要有一个同名模块，
//!   否则 services 层没法按类型安全的方式查询它。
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
pub mod admins; // 管理员
pub mod article; // 文章
pub mod article_category; // 文章分类
pub mod article_content; // 文章正文
pub mod book_category; // 书籍分类
pub mod book_chapters; // 书籍章节
pub mod book_chapters_content; // 章节正文
pub mod books; // 书籍
pub mod column; // 专栏
pub mod comments; // 评论（书籍/文章通用）
pub mod menus; // 菜单
pub mod record; // 操作日志
pub mod reptile_zhdc_books; // 爬虫：书籍
pub mod reptile_zhdc_chapters; // 爬虫：章节
pub mod rights; // 权限点
pub mod roles; // 角色组
