# iqbk-admin 后台管理系统

基于 **Rust + Axum 0.8 + SeaORM 2.0 + PostgreSQL + Handlebars** 的服务端渲染后台，负责书籍、章节、文章、分类、专栏、管理员、角色权限、评论审核和数据抓取等管理功能。

前端页面由 Handlebars 在服务端渲染成 HTML；同时提供一组 `/api/*` JSON 接口。

## 文档导航

| 文档 | 适合谁 | 内容 |
|---|---|---|
| 本文 | 所有人 | 启动、配置、目录速览、安全约定 |
| [01-项目结构与分层](docs/01-项目结构与分层.md) | Rust 新手 / 二次开发者 | 每层职责、一次请求的链路、Rust 概念索引 |
| [02-项目开发教程](docs/02-项目开发教程.txt) | 新手 | 以“公告模块”为例，从建表到菜单上线的完整实战 |
| [03-评论模块二次开发](docs/03-评论模块二次开发.md) | 二次开发者 | 评论表结构、审核流程、后台页面与 JSON API |

## 快速开始

```bash
cd iqbk-admin
cp env.example .env     # 编辑 DATABASE_URL 等配置
cargo run -p migration -- up
cargo run
```

默认访问 `http://127.0.0.1:5813/`（以 `.env` 中的 `PORT` 和实际日志为准）。

## 配置项

| 环境变量 | 必需 | 默认值 | 说明 |
|---|---:|---|---|
| `DATABASE_URL` | 是 | 无 | PostgreSQL 连接串，缺失时启动直接失败 |
| `PORT` | 否 | `5813` | HTTP 监听端口 |
| `BASE_URL` | 否 | `//127.0.0.1:5813/` | 生成链接、静态资源前缀使用的基础地址 |
| `SESSION_NAME` | 否 | `xust_admin` | 登录 Session 的 Cookie 名 |
| `PER_PAGE` | 否 | `18` | 列表默认每页条数 |
| `RUST_LOG` | 否 | `Info` | 日志级别 |

`.env` 包含数据库密码，不要提交到 Git。生产环境使用独立的最小权限数据库账号。

## 目录速览

```text
iqbk-admin/
├── src/
│   ├── main.rs          # 启动：配置、日志、数据库、状态、路由、优雅关闭
│   ├── lib.rs           # 模块树与 AppState / SharedState
│   ├── config.rs        # 环境变量 → AppConfig
│   ├── db.rs            # 连接池
│   ├── error.rs         # AppError → HTTP 响应
│   ├── template.rs      # Handlebars 注册与渲染
│   ├── common/          # 分页、响应包装、工具函数
│   ├── entities/        # SeaORM 实体（一表一文件）
│   ├── services/        # 业务逻辑与数据库读写
│   ├── pages/           # 服务端渲染页面（返回 HTML）
│   ├── controllers/     # JSON API（返回 JSON）
│   ├── middleware/      # Session、登录校验
│   └── routes/          # 路由汇总
├── views/               # Handlebars 模板
├── static/              # CSS / JS / 图片
├── migrations/          # SeaORM 迁移
└── docs/                # 教程文档
```

## 两套请求入口

后台同时支持两种访问方式，共用 `services` 与 `entities`：

```text
浏览器页面：GET /books/index
  → pages/book.rs → services/books.rs → entities → Handlebars 渲染 HTML

前端脚本： GET /api/books
  → controllers/books.rs → services/books.rs → entities → JSON
```

新增功能时先决定是“页面”还是“API”：

- 需要浏览器直接打开的界面 → 放 `pages/`，准备 Handlebars 模板；
- 需要 AJAX / 前端框架调用 → 放 `controllers/`，返回 JSON。

两者都不要直接写 SQL，业务和查询统一放 `services/`。

## 登录与权限

- 登录成功后，服务端把会话写入 Cookie，`middleware/session.rs` 负责编解码；
- `middleware/auth.rs` 和 `pages::require_session` 在进入页面前检查登录状态；
- 菜单权限来自 `menus` / `rights` / `roles` 表，页面与接口按需校验；
- 密码只保存哈希，不保存明文。

修改认证相关代码前，先确认不会把未登录用户放进管理页面，也不要把权限判断只写在前端。

## 评论审核

评论模块是前后台共用的数据：

- 前台（`iqbk-app`）发表评论，默认状态为“已发布”；
- 后台可按目标、状态、昵称、内容筛选，支持审核、置顶、编辑正文和软删除；
- 删除是软删除（`status = 3`），保留审计记录。

详见 [03-评论模块二次开发](docs/03-评论模块二次开发.md)。

## 数据库迁移

```bash
cargo run -p migration -- status
cargo run -p migration -- up
cargo run -p migration -- down -n 1   # 确认需要回滚时
```

已应用的迁移记录在 `seaql_migrations` 表。不要修改已经上线的迁移文件，需要变更时新增一个迁移。

## 安全约定

- 用户输入一律参数绑定，不拼接 SQL；
- 上传、导出等高风险功能要限制类型、大小和访问权限；
- 生产环境通过 Nginx 终止 TLS，后台不要直接暴露在公网；
- 不要把数据库连接串、Session 密钥写入日志或模板；
- 评论正文、昵称等用户内容输出到模板时保持 Handlebars 默认转义，避免 XSS。

## 验证

```bash
cargo fmt --all -- --check
cargo check --all-targets
cargo test --lib --bins
```

> 仓库中存在历史 doctest 失败，因此验证命令使用 `--lib --bins`；新增代码时请补充单元测试。
