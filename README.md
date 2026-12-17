# iqbk-admin

基于 Rust、Axum、SeaORM 和 PostgreSQL 的后台管理系统。

## 数据库迁移

数据库结构由 SeaORM Migration 管理。首次部署或更新数据库结构时，在项目根目录执行以下步骤。

### 1. 配置数据库连接

复制环境变量示例并编辑 `.env`，将 `DATABASE_URL` 设置为目标 PostgreSQL 数据库连接：

```bash
cp env.example .env
```

连接字符串格式：

```text
postgres://用户名:密码@主机:端口/数据库名
```

迁移命令会从项目根目录的 `.env` 读取 `DATABASE_URL`。也可以在运行命令前直接设置该环境变量。请确认连接的是正确的数据库，尤其是生产环境。

### 2. 查看迁移状态

```bash
cargo run -p migration -- status
```

SeaORM 会显示每个迁移是否已应用。已应用记录保存在数据库的 `seaql_migrations` 表中。

### 3. 执行待处理迁移

```bash
cargo run -p migration -- up
```

命令成功后，待处理迁移会被应用并记录到 `seaql_migrations`。重复执行 `up` 不会重复应用已记录的迁移。

### 4. 回滚迁移

只在确认需要回滚时执行：

```bash
cargo run -p migration -- down -n 1
```

回滚会撤销最近应用的一个迁移。**回滚前请先备份数据库**，并检查对应迁移的 `down` 实现；如果新字段中已有超出旧字段长度限制的数据，回滚可能失败。

> 不要在生产数据库上随意运行 `fresh` 或 `reset`：这些命令可能删除数据库表或回滚所有迁移。

## 当前迁移

`m20261216_220000_widen_book_metadata` 将以下字段改为 PostgreSQL `TEXT`，以避免抓取的完整简介和 SEO 描述超出旧的 `varchar` 长度限制：

- `books.description`
- `books.seo_description`
- `book_chapters.seo_description`

`seo_title` 和 `seo_keywords` 保持原有字段类型不变。
