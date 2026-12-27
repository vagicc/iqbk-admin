//! 数据库迁移入口。
//!
//! 本服务只新增评论表，不会创建、重命名或删除用户提供的书籍和文章表。

pub use sea_orm_migration::prelude::*;

mod m20261207_000001_create_comments;
mod m20261216_220000_widen_book_metadata;
mod m20261225_000001_create_users;

pub struct Migrator;

#[async_trait::async_trait]
impl MigratorTrait for Migrator {
    fn migrations() -> Vec<Box<dyn MigrationTrait>> {
        vec![
            Box::new(m20261207_000001_create_comments::Migration),
            Box::new(m20261216_220000_widen_book_metadata::Migration),
            Box::new(m20261225_000001_create_users::Migration),
        ]
    }
}

