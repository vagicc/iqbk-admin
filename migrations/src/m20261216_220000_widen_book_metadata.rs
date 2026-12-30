//! 加宽书籍与章节元数据字段。
//!
//! 该迁移由共享同一数据库的 iqbk-admin 项目编写并已在本库应用；本项目迁移
//! 需要登记相同版本，否则 sea-orm-migration 会因“已应用但缺少文件”而拒绝运行。
//!
//! # 本文件用到的 Rust 概念
//!
//! - **`#[derive(DeriveMigrationName)]`**：从「类型名 + 文件名」生成迁移标识，
//!   与其它迁移一起构成有顺序的列表，`sea-orm-migration` 据此记录执行进度。
//! - **`#[async_trait::async_trait]`**：让 trait 中的 `async fn` 能编译成
//!   返回装箱 `Future` 的普通方法（当前 Rust 版本对 trait 内 async 的兼容手段）。
//! - **`"\` 行尾续行符**：字符串字面量里的反斜杠换行会吞掉换行与缩进，
//!   于是多行 SQL 拼成一个连续字符串；相比 `r#"..."#` 更适合「只有两三条语句」的场景。
//! - **`execute_unprepared(sql)`**：一次性执行整段 DDL。
//! - **`?` 传播 `DbErr`**：方法签名固定为 `Result<(), DbErr>`。

use sea_orm_migration::prelude::*;

/// 迁移入口类型
#[derive(DeriveMigrationName)]
pub struct Migration;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    /// 正向迁移：长文本列改为 `TEXT`，章节 SEO 描述收窄到 160
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .get_connection()
            .execute_unprepared(
                // 反斜杠续行：整个字面量是三条 ALTER 语句拼成的字符串
                "ALTER TABLE books \
                    ALTER COLUMN description TYPE TEXT, \
                    ALTER COLUMN seo_description TYPE TEXT; \
                 ALTER TABLE book_chapters \
                    ALTER COLUMN seo_description TYPE VARCHAR(160);",
            )
            .await?;
        Ok(())
    }

    /// 回滚：把列类型改回原来的长度限制
    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .get_connection()
            .execute_unprepared(
                "ALTER TABLE books \
                    ALTER COLUMN description TYPE VARCHAR(1000), \
                    ALTER COLUMN seo_description TYPE VARCHAR(1000); \
                 ALTER TABLE book_chapters \
                    ALTER COLUMN seo_description TYPE VARCHAR(1000);",
            )
            .await?;
        Ok(())
    }
}
