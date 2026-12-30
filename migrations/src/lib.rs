//! 数据库迁移入口。
//!
//! 迁移是“带版本号的数据库变更脚本”：每个文件只描述一次结构变更，
//! 已经上线的迁移不要再改，需要调整时新增一个文件。
//!
//! 后台（iqbk-admin）与 API（iqbk-api）共用同一个数据库，因此这里登记的
//! 迁移版本必须与另一个项目保持一致：如果数据库里已经应用了某个版本，
//! 而本项目的迁移列表缺少它，`sea-orm-migration` 会认为迁移文件丢失并拒绝运行。
//!
//! 本服务只新增自己拥有的表（用户、评论、收藏、密码找回验证码、邮箱绑定验证码），
//! 不会创建、重命名或删除用户提供的书籍和文章表。
//!
//! # 给 Rust 新手
//!
//! * `mod xxx;` 声明同目录下的迁移文件；顺序由下面的 `vec![]` 决定；
//! * `Box<dyn MigrationTrait>` 是 trait object：不同迁移文件的具体类型不同，
//!   但都可以放进同一个 `Vec` 里按统一接口调用；
//! * `#[async_trait::async_trait]` 让 trait 里可以写 `async fn`。

pub use sea_orm_migration::prelude::*;

mod m20261207_000001_create_comments;
mod m20261216_220000_widen_book_metadata;
mod m20261225_000001_create_users;
mod m20261229_000001_create_collect;
mod m20261230_000001_create_password_reset_codes;
mod m20261231_000001_profile_settings;

pub struct Migrator;

#[async_trait::async_trait]
impl MigratorTrait for Migrator {
    fn migrations() -> Vec<Box<dyn MigrationTrait>> {
        vec![
            Box::new(m20261207_000001_create_comments::Migration),
            Box::new(m20261216_220000_widen_book_metadata::Migration),
            Box::new(m20261225_000001_create_users::Migration),
            Box::new(m20261229_000001_create_collect::Migration),
            Box::new(m20261230_000001_create_password_reset_codes::Migration),
            Box::new(m20261231_000001_profile_settings::Migration),
        ]
    }
}
