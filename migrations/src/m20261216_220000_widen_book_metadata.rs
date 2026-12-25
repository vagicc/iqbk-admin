use sea_orm_migration::prelude::*;

#[derive(DeriveMigrationName)]
pub struct Migration;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .get_connection()
            .execute_unprepared(
                "ALTER TABLE books \
                    ALTER COLUMN description TYPE TEXT, \
                    ALTER COLUMN seo_description TYPE TEXT; \
                 ALTER TABLE book_chapters \
                    ALTER COLUMN seo_description TYPE VARCHAR(160);",
            )
            .await?;
        Ok(())
    }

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
