//! 中华典藏爬虫与发布服务
//!
//! 本文件负责「从外站抓取书籍 → 存入爬虫表 → 审核后发布成正式书籍」的全流程，
//! 是后台唯一一个需要访问外部网络的模块。整体分三段：
//!
//! 1. **抓取**：`crawl` 用 reqwest 下载目录页与每章正文，用 select 解析 HTML，
//!    写入 `reptile_zhdc_books` / `reptile_zhdc_chapters`（中间表，可反复删除重抓）；
//! 2. **发布**：`publish_book` / `publish_chapter` 把中间表的数据搬进正式表
//!    `books` / `book_chapters` / `book_chapters_content`，并维护章节的上一章/下一章；
//! 3. **解析工具**：`parse_book` / `parse_chapter` 及一堆小函数，把 HTML 变成结构体。
//!
//! # 本文件用到的 Rust 概念
//!
//! - **`async fn` + 外部 crate**：网络 IO 用 `reqwest`（异步 HTTP），
//!   HTML 解析用 `select`（基于 CSS 选择器的 DOM 查询），路径拼接用 `url::Url`。
//! - **事务 `DatabaseTransaction`**：`db.begin()` 开始、`txn.commit()` 提交，
//!   中间所有查询都传 `&txn`，任一步 `?` 出错会提前返回并自动回滚（Drop 时）。
//! - **`Option` 组合子链**：`find_map`、`or_else`、`and_then`、`map`、`filter`、
//!   `then` / `then_some` —— 本文件大量使用「一层层试，拿不到就换下一个」的写法，
//!   全程不 `unwrap`，任何一环落空都会变成 `ok_or_else` 的错误。
//! - **`ok_or_else(|| ...)`**：把 `Option` 升级成 `Result`；`?` 再把它抛出去。
//! - **`map_err`**：把第三方库的错误类型（`reqwest::Error` / `url::ParseError`）
//!   转换成项目统一的 `AppError`，否则 `?` 无法跨类型转换。
//! - **结构体更新语法 `..Default::default()`**：SeaORM 的 `ActiveModel` 实现了
//!   `Default`，只需写出要赋值的列，其余列保持 `NotSet`，不会被写进 INSERT。
//! - **`exec_with_returning_keys` vs `exec_without_returning`**：前者在
//!   `INSERT ... RETURNING id` 里取回自增主键，后者只关心「插入成功」。
//! - **`Vec::with_capacity(n)`**：已知章节数量时预分配内存，避免反复扩容。
//! - **私有 `fn` / `async fn`（不写 `pub`）**：`publish_internal`、`parse_book`、
//!   `resolve_url` 等只在文件内部使用，不暴露给其它模块。
//! - **`#[cfg(test)] mod tests`**：单元测试模块，只有 `cargo test` 时才编译，
//!   可以直接测私有函数 `truncate_chars`。
//! - **`match` 表达式**：`meta_content` 里按 `name` 决定错误文案，
//!   每个分支都返回 `&str`，整个 `match` 的值作为参数传入。

use std::time::Duration;

use sea_orm::{
    ActiveValue::Set, ColumnTrait, DatabaseConnection, DatabaseTransaction, EntityTrait,
    PaginatorTrait, QueryFilter, QueryOrder, QuerySelect, TransactionTrait,
};
use select::document::Document;
use select::predicate::{Attr, Class, Name};
use url::Url;

use crate::common::pager::PageParams;
use crate::common::response::PagedData;
use crate::common::utils::now;
use crate::entities::{
    book_chapters, book_chapters_content, books, reptile_zhdc_books, reptile_zhdc_chapters,
};
use crate::error::{AppError, AppResult};

/// 中华典藏爬虫业务服务（无状态，方法均为关联函数）
pub struct ReptileZhdcService;

/// 爬虫书籍列表的筛选条件（由页面查询参数构造）
pub struct ZhdcListFilter {
    /// 书名模糊搜索关键字（`None` 或空串表示不过滤）
    pub book_name: Option<String>,
    /// 发布状态过滤：`Some(true)` 只看已发布，`None` 不限
    pub is_published: Option<bool>,
}

/// 解析出的「一本书」（纯内存结构，尚未入库）
#[derive(Debug)]
struct ZhdcBook {
    /// 书名
    name: String,
    /// 作者
    author: String,
    /// 封面图地址（已转成绝对 URL）
    front_cover: String,
    /// 分类文本
    category: String,
    /// 简介
    description: String,
    /// SEO 标题（页面缺失时用书名兜底）
    seo_title: String,
    /// SEO 关键词
    seo_keywords: String,
    /// SEO 描述
    seo_description: String,
    /// 目录里的章节链接（先只存标题和 URL，正文稍后逐个抓）
    chapters: Vec<ZhdcChapterLink>,
}

/// 目录页里的一个章节链接（抓正文前的中间形态）
#[derive(Debug)]
struct ZhdcChapterLink {
    /// 章节标题
    title: String,
    /// 章节页绝对 URL
    url: String,
}

/// 解析出的「一章正文」（纯内存结构，尚未入库）
#[derive(Debug)]
struct ZhdcChapter {
    /// 章节标题
    title: String,
    /// 正文纯文本
    content: String,
    /// SEO 标题
    seo_title: String,
    /// SEO 关键词
    seo_keywords: String,
    /// SEO 描述
    seo_description: String,
}

impl ReptileZhdcService {
    /// 分页查询爬虫书籍（支持按书名模糊搜索、按发布状态过滤）
    ///
    /// 这里同时构造了两条查询：`query` 用来取当页数据，`count_query` 用来
    /// 统计总数。因为 `count()` 会消费掉查询对象，必须用两份相同的条件。
    pub async fn list(
        db: &DatabaseConnection,
        params: &PageParams,
        filter: ZhdcListFilter,
    ) -> AppResult<PagedData<reptile_zhdc_books::Model>> {
        // 两条查询各自叠加相同的过滤条件
        let mut query = reptile_zhdc_books::Entity::find();
        let mut count_query = reptile_zhdc_books::Entity::find();

        // 书名：`filter` 先过滤掉空串，避免生成 `LIKE '%%'` 这种无意义条件
        if let Some(name) = filter.book_name.filter(|value| !value.is_empty()) {
            let like = format!("%{}%", name);
            query = query.filter(reptile_zhdc_books::Column::Name.like(&like));
            count_query = count_query.filter(reptile_zhdc_books::Column::Name.like(&like));
        }
        // 发布状态：只有明确传了布尔值才过滤
        if let Some(published) = filter.is_published {
            query = query.filter(reptile_zhdc_books::Column::IsPublished.eq(published));
            count_query = count_query.filter(reptile_zhdc_books::Column::IsPublished.eq(published));
        }

        let total = count_query.count(db).await? as i64;
        let items = query
            .order_by_desc(reptile_zhdc_books::Column::Id)
            .limit(params.limit())
            .offset(params.offset())
            .all(db)
            .await?;
        Ok(PagedData::new(items, total, params.page, params.per_page))
    }

    /// 按主键查找爬虫书籍（详情页/发布前校验用）
    pub async fn find_book(
        db: &DatabaseConnection,
        id: i32,
    ) -> AppResult<Option<reptile_zhdc_books::Model>> {
        Ok(reptile_zhdc_books::Entity::find_by_id(id).one(db).await?)
    }

    /// 取某本爬虫书籍的全部章节，按 ID 升序（即抓取顺序）
    pub async fn chapters(
        db: &DatabaseConnection,
        book_id: i32,
    ) -> AppResult<Vec<reptile_zhdc_chapters::Model>> {
        Ok(reptile_zhdc_chapters::Entity::find()
            .filter(reptile_zhdc_chapters::Column::ZhdcBooksId.eq(book_id))
            .order_by_asc(reptile_zhdc_chapters::Column::Id)
            .all(db)
            .await?)
    }

    /// 抓取书籍目录及全部章节；若相同来源 URL 已抓过则返回 `None`
    ///
    /// 返回 `Some(book_id)` 表示新抓取的爬虫书籍主键；`None` 表示重复链接、跳过。
    ///
    /// # 流程
    ///
    /// 1. 校验 URL（必须是 http/https）并查重；
    /// 2. 抓目录页 → 解析出书名等信息与章节链接；
    /// 3. 逐章抓正文（一次抓完再入库，避免网络失败留下半本书）；
    /// 4. 开事务，插入书籍与全部章节，最后一起提交。
    pub async fn crawl(db: &DatabaseConnection, url: &str) -> AppResult<Option<i32>> {
        // 解析 URL：`map_err` 把 url 库的错误换成项目自己的「参数校验失败」
        let base = Url::parse(url.trim())
            .map_err(|_| AppError::Validation("请输入完整的 http/https URL".into()))?;
        // `matches!` 宏做多分支模式匹配，等价于 `match x { "http" | "https" => true, _ => false }`
        if !matches!(base.scheme(), "http" | "https") || base.host_str().is_none() {
            return Err(AppError::Validation("请输入完整的 http/https URL".into()));
        }

        // 查重：同一来源 URL 只允许抓一次
        let exists = reptile_zhdc_books::Entity::find()
            .filter(reptile_zhdc_books::Column::ReptileUrl.eq(base.as_str()))
            .one(db)
            .await?;
        if exists.is_some() {
            return Ok(None);
        }

        // 抓目录页并解析
        let client = http_client()?;
        let html = fetch_html(&client, base.as_str()).await?;
        let book = parse_book(&html, &base)?;
        // 逐章抓正文：先预分配容量，再把 (url, 解析结果) 收集起来
        let mut crawled_chapters = Vec::with_capacity(book.chapters.len());
        for link in &book.chapters {
            tracing::debug!(chapter = %link.title, url = %link.url, "抓取中华典藏章节");
            let html = fetch_html(&client, &link.url).await?;
            crawled_chapters.push((link.url.clone(), parse_chapter(&html)?));
        }

        // 开事务：书籍与章节要么全成功，要么全回滚
        let txn = db.begin().await?;
        // 插入书籍，只要主键（封面等列先留默认值）
        let keys = reptile_zhdc_books::Entity::insert(reptile_zhdc_books::ActiveModel {
            name: Set(book.name.clone()),
            author: Set(Some(book.author.clone())),
            front_cover: Set(Some(book.front_cover.clone())),
            front_cover_download: Set(Some(false)),
            category: Set(Some(book.category.clone())),
            description: Set(Some(book.description.clone())),
            finish: Set(Some(true)),
            seo_title: Set(Some(book.seo_title.clone())),
            seo_keywords: Set(Some(book.seo_keywords.clone())),
            seo_description: Set(Some(book.seo_description.clone())),
            reptile_url: Set(base.to_string()),
            is_published: Set(Some(false)),
            create_time: Set(Some(now())),
            ..Default::default()
        })
        .exec_with_returning_keys(&txn)
        .await?;
        // 取回自增主键；理论上必有，缺失说明插入异常
        let book_id = keys
            .first()
            .copied()
            .ok_or_else(|| AppError::Database(sea_orm::DbErr::RecordNotInserted))?;

        // 逐章插入（内容为大文本，用 exec_without_returning 不必回传主键）
        for (chapter_url, chapter) in crawled_chapters {
            reptile_zhdc_chapters::Entity::insert(reptile_zhdc_chapters::ActiveModel {
                zhdc_books_id: Set(book_id),
                book_name: Set(Some(book.name.clone())),
                title: Set(chapter.title),
                content: Set(Some(chapter.content)),
                publish: Set(Some(false)),
                seo_title: Set(Some(chapter.seo_title)),
                seo_keywords: Set(Some(chapter.seo_keywords)),
                seo_description: Set(Some(chapter.seo_description)),
                reptile_url: Set(chapter_url),
                create_time: Set(Some(now())),
                ..Default::default()
            })
            .exec_without_returning(&txn)
            .await?;
        }
        txn.commit().await?;
        Ok(Some(book_id))
    }

    /// 删除爬虫书籍及其全部章节，返回受影响的总行数
    ///
    /// 先删子表（章节）再删主表（书籍），同一事务内完成，
    /// 避免出现「书没了但章节还在」的脏数据。
    pub async fn delete(db: &DatabaseConnection, id: i32) -> AppResult<u64> {
        let txn = db.begin().await?;
        let chapters = reptile_zhdc_chapters::Entity::delete_many()
            .filter(reptile_zhdc_chapters::Column::ZhdcBooksId.eq(id))
            .exec(&txn)
            .await?;
        let book = reptile_zhdc_books::Entity::delete_by_id(id)
            .exec(&txn)
            .await?;
        txn.commit().await?;
        Ok(chapters.rows_affected + book.rows_affected)
    }

    /// 整本发布：把爬虫书籍及其全部章节写入正式表
    ///
    /// 失败时只记日志、不吞错——`if let Err(error) = &result` 用引用匹配，
    /// 这样 `result` 还能原样返回给调用方。
    pub async fn publish_book(db: &DatabaseConnection, id: i32, admin_id: i32) -> AppResult<()> {
        let result = publish_internal(db, id, true, None, admin_id).await;
        if let Err(error) = &result {
            tracing::error!(
                source_book_id = id,
                admin_id,
                error = %error,
                "中华典藏整本发布失败"
            );
        }
        result
    }

    /// 单章发布：若整本尚未发布，会先建立正式书籍及全部章节，仅把指定章节标为已发布
    ///
    /// 若书籍早已发布过，则只需把爬虫章节表的 `publish` 置为 true，
    /// 避免重复生成一本新书。
    pub async fn publish_chapter(
        db: &DatabaseConnection,
        chapter_id: i32,
        admin_id: i32,
    ) -> AppResult<i32> {
        // 先确认章节存在
        let chapter = reptile_zhdc_chapters::Entity::find_by_id(chapter_id)
            .one(db)
            .await?
            .ok_or_else(|| AppError::NotFound(format!("爬虫章节 ID={} 不存在", chapter_id)))?;
        // 再取所属书籍
        let book = Self::find_book(db, chapter.zhdc_books_id)
            .await?
            .ok_or_else(|| AppError::NotFound("爬虫表查无此书籍".into()))?;

        // 书籍已发布过：原地把该章标记为已发布即可
        if book.is_published.unwrap_or(false) {
            reptile_zhdc_chapters::Entity::update(reptile_zhdc_chapters::ActiveModel {
                id: Set(chapter_id),
                publish: Set(Some(true)),
                ..Default::default()
            })
            .exec(db)
            .await?;
            return Ok(book.id);
        }

        // 整本还没发布：走通用流程，只发布这一章
        publish_internal(db, book.id, false, Some(chapter_id), admin_id).await?;
        Ok(book.id)
    }

    /// 保留旧项目的解析测试入口（抓一个固定章节页做解析），不写入数据库
    pub async fn test_chapter() -> AppResult<()> {
        let client = http_client()?;
        let html = fetch_html(
            &client,
            "https://www.zhonghuadiancang.com/xuanxuewushu/18783/344485.html",
        )
        .await?;
        parse_chapter(&html)?;
        Ok(())
    }
}

/// 发布内部实现：`publish_all=true` 发布整本，否则只发布 `chapter_id` 指定的那一章
///
/// 整个过程包在一个事务里，步骤是：
/// 1. 读爬虫书籍与章节；
/// 2. 插入正式书籍（`books`），拿到新主键；
/// 3. 逐章插入正式章节（`book_chapters` + 正文表 `book_chapters_content`），
///    同时回填「上一章 / 下一章」的双向链接；
/// 4. 更新爬虫表的发布标记，提交事务。
async fn publish_internal(
    db: &DatabaseConnection,
    book_id: i32,
    publish_all: bool,
    chapter_id: Option<i32>,
    admin_id: i32,
) -> AppResult<()> {
    let txn = db.begin().await?;
    // 读爬虫书籍（在事务内读，保证与后续写入一致）
    let book = reptile_zhdc_books::Entity::find_by_id(book_id)
        .one(&txn)
        .await?
        .ok_or_else(|| AppError::NotFound(format!("爬虫书籍 ID={} 不存在", book_id)))?;
    // 已发布过就拒绝，防止生成重复的正式书籍
    if book.is_published.unwrap_or(false) {
        return Err(AppError::Validation("该书籍已发布，请勿重复发布".into()));
    }
    // 取全部章节，按 ID 升序（即原始顺序）
    let chapters = reptile_zhdc_chapters::Entity::find()
        .filter(reptile_zhdc_chapters::Column::ZhdcBooksId.eq(book_id))
        .order_by_asc(reptile_zhdc_chapters::Column::Id)
        .all(&txn)
        .await?;

    // 先建正式书籍，得到新的 book_id
    let new_book_id = insert_formal_book(&txn, &book, publish_all, admin_id).await?;
    // `previous` 保存上一章的新主键，用于把链表的 next 补上
    let mut previous = None;
    for chapter in chapters {
        // 整本发布时全部为 true；单章发布时只有选中的那一章为 true
        let published = publish_all || chapter_id == Some(chapter.id);
        let keys = book_chapters::Entity::insert(book_chapters::ActiveModel {
            book_id: Set(new_book_id),
            book_name: Set(chapter.book_name.clone()),
            author: Set(book.author.clone()),
            title: Set(chapter.title.clone()),
            visit: Set(0),
            previous: Set(previous),
            next: Set(None), // 下一章还不知道，等下一轮循环再回填
            publish: Set(Some(published)),
            seo_title: Set(chapter.seo_title.clone()),
            seo_keywords: Set(chapter.seo_keywords.clone()),
            // `as_deref()` 把 Option<String> 变成 Option<&str>，再按字符数截断到 160
            seo_description: Set(chapter
                .seo_description
                .as_deref()
                .map(|value| truncate_chars(value, 160))),
            create_id: Set(Some(admin_id)),
            create: Set(Some(chrono::Utc::now().timestamp())),
            last_time: Set(Some(now())),
            ..Default::default()
        })
        .exec_with_returning_keys(&txn)
        .await?;
        let insert_id = keys
            .first()
            .copied()
            .ok_or_else(|| AppError::Database(sea_orm::DbErr::RecordNotInserted))?;

        // 正文非空才写正文表，避免产生空行
        if let Some(content) = chapter.content.clone().filter(|value| !value.is_empty()) {
            book_chapters_content::Entity::insert(book_chapters_content::ActiveModel {
                chapter_id: Set(insert_id),
                content: Set(content),
                last_time: Set(Some(now())),
            })
            .exec_without_returning(&txn)
            .await?;
        }
        // 回填上一章的 next 指针（`Option<i32>` 可直接用于 `if let`）
        if let Some(previous_id) = previous {
            book_chapters::Entity::update(book_chapters::ActiveModel {
                id: Set(previous_id),
                next: Set(Some(insert_id)),
                ..Default::default()
            })
            .exec(&txn)
            .await?;
        }
        previous = Some(insert_id);
    }

    // 更新爬虫章节的发布标记：整本用 update_many 批量，单章则加 ID 过滤
    let mut chapter_update = reptile_zhdc_chapters::Entity::update_many()
        .filter(reptile_zhdc_chapters::Column::ZhdcBooksId.eq(book_id));
    if !publish_all {
        let selected =
            chapter_id.ok_or_else(|| AppError::Validation("单章发布缺少章节 ID".into()))?;
        chapter_update = chapter_update.filter(reptile_zhdc_chapters::Column::Id.eq(selected));
    }
    chapter_update
        .set(reptile_zhdc_chapters::ActiveModel {
            publish: Set(Some(true)),
            ..Default::default()
        })
        .exec(&txn)
        .await?;
    // 最后把爬虫书籍标记为已发布
    reptile_zhdc_books::Entity::update(reptile_zhdc_books::ActiveModel {
        id: Set(book_id),
        is_published: Set(Some(true)),
        ..Default::default()
    })
    .exec(&txn)
    .await?;
    txn.commit().await?;
    Ok(())
}

/// 把爬虫书籍插入正式表 `books`，返回新主键
///
/// 复用已有的数据库事务，生成错误时统一转成 `AppError::Database`。
async fn insert_formal_book(
    txn: &DatabaseTransaction,
    book: &reptile_zhdc_books::Model,
    finished: bool,
    admin_id: i32,
) -> AppResult<i32> {
    // price 是 PostgreSQL money，保持 NotSet，且只 RETURNING 主键，避免 money 解码。
    let keys = books::Entity::insert(books::ActiveModel {
        name: Set(book.name.clone()),
        author: Set(book.author.clone()),
        publisher: Set(book.publishing.clone()),
        front_cover: Set(book.front_cover.clone()),
        category: Set(book.category.clone()),
        description: Set(book.description.clone()),
        finish: Set(Some(finished)),
        collect: Set(Some(0)),
        seo_title: Set(book.seo_title.clone()),
        seo_keywords: Set(book.seo_keywords.clone()),
        seo_description: Set(book.seo_description.clone()),
        create_id: Set(Some(admin_id)),
        create_time: Set(Some(now())),
        ..Default::default()
    })
    .exec_with_returning_keys(txn)
    .await?;
    keys.first()
        .copied()
        .ok_or_else(|| AppError::Database(sea_orm::DbErr::RecordNotInserted))
}

/// 构造带超时与 UA 的 HTTP 客户端（抓站方会拒绝默认 UA，所以要伪装成浏览器）
fn http_client() -> AppResult<reqwest::Client> {
    reqwest::Client::builder()
        .user_agent("Mozilla/5.0 (compatible; admin-iqbk/1.0)")
        .timeout(Duration::from_secs(30))
        .build()
        .map_err(|error| AppError::Internal(format!("创建 HTTP 客户端失败: {}", error)))
}

/// 下载网页并返回 HTML 文本
///
/// `and_then(error_for_status)` 会把 4xx/5xx 也当成错误，
/// 这样「页面被删」不会拿一段错误页去解析。
async fn fetch_html(client: &reqwest::Client, url: &str) -> AppResult<String> {
    client
        .get(url)
        .send()
        .await
        .and_then(|response| response.error_for_status())
        .map_err(|error| AppError::Internal(format!("抓取页面 {} 失败: {}", url, error)))?
        .text()
        .await
        .map_err(|error| AppError::Internal(format!("读取页面 {} 失败: {}", url, error)))
}

/// 解析书籍目录页，得到书名、作者、封面、简介、分类、SEO 与章节链接列表
///
/// 该网站存在新旧两套页面模板，所以很多字段都用「先试旧选择器，再试新选择器」的写法。
/// 所有字段都用 `Option` 组合子逐个尝试，最后任一必需字段缺失才报解析错误。
fn parse_book(html: &str, base: &Url) -> AppResult<ZhdcBook> {
    // select 的 Document 会把 HTML 解析成可查询的 DOM 树
    let document = Document::from(html);
    let h1 = document
        .find(Name("h1"))
        .next()
        .ok_or_else(|| parse_error("书名 h1"))?;
    let heading = h1.text();
    // 书名：h1 文本里 "作者" 之前的部分
    let name = heading
        .split("作者")
        .next()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| parse_error("书名"))?
        .to_string();
    // 作者：旧版页面写作 <h1>书名 <small>作者:<a>..</a></small></h1>；
    // 新版页面把作者放在与 h1 同级的 <span class="zuozhe">作者：<a>..</a></span>。
    let author = h1
        .find(Name("a"))
        .next()
        .or_else(|| {
            document
                .find(Class("zuozhe"))
                .next()
                .and_then(|node| node.find(Name("a")).next())
        })
        .map(|node| node.text().trim().to_string())
        .filter(|value| !value.is_empty())
        .ok_or_else(|| parse_error("作者"))?;
    // 封面：旧版 .fmpic img；新版 .fmtab_img img（src 可能是相对路径）
    let front_cover = ["fmpic", "fmtab_img"]
        .into_iter()
        .find_map(|class| document.find(Class(class)).next())
        .and_then(|node| node.find(Name("img")).next())
        .and_then(|node| node.attr("src"))
        .map(|src| resolve_url(base, src.trim()))
        // `transpose` 把 Option<Result<T>> 翻成 Result<Option<T>>，让 `?` 能用在中间
        .transpose()?
        .ok_or_else(|| parse_error("封面图"))?;
    // 简介：旧版 .m-summary（会先用 display:none 塞一条隐藏文本）；新版 .fmtab_text
    let description = visible_text(&document, "m-summary")
        .or_else(|| visible_text(&document, "fmtab_text"))
        .ok_or_else(|| parse_error("书籍简介"))?;
    // 分类：旧版 .alert 文本；新版 .table_fmtags 下的标签链接
    let category = visible_text(&document, "alert")
        .or_else(|| {
            let tags: Vec<String> = document
                .find(Class("table_fmtags"))
                .next()
                .map(|node| {
                    node.find(Name("a"))
                        .map(|link| link.text().trim().to_string())
                        .filter(|text| !text.is_empty())
                        .collect()
                })
                .unwrap_or_default();
            // `bool::then`：条件成立才产出 Some
            (!tags.is_empty()).then(|| tags.join(" "))
        })
        .unwrap_or_default();
    // SEO 三项缺失时用已解析内容兜底，避免整本抓取因网站改版直接失败
    let seo_title = seo_title(&document).unwrap_or_else(|_| name.clone());
    let seo_keywords =
        meta_content(&document, "keywords").unwrap_or_else(|_| default_keywords(&name, &author));
    let seo_description =
        meta_content(&document, "description").unwrap_or_else(|_| summarize(&description));

    // 章节链接：旧版 #booklist 里的 li > a；新版 .m-cover 下每个 ul 一节
    let mut chapters = Vec::new();
    if let Some(booklist) = document.find(Attr("id", "booklist")).next() {
        for item in booklist.find(Name("li")) {
            if let Some(link) = item.find(Name("a")).next() {
                let title = link.text().trim().to_string();
                if let Some(href) = link.attr("href") {
                    chapters.push(ZhdcChapterLink {
                        title,
                        url: resolve_url(base, href)?,
                    });
                }
            }
        }
    } else if let Some(cover) = document.find(Class("m-cover")).next() {
        let mut lists = cover.find(Name("ul"));
        for heading in cover.find(Name("h3")) {
            let chapter_title = heading.text().trim().to_string();
            // 每个 h3 后配一个 ul；`lists.next()` 逐个取，耗尽时为 None
            if let Some(list) = lists.next() {
                for item in list.find(Name("li")) {
                    if let Some(link) = item.find(Name("a")).next() {
                        if let Some(href) = link.attr("href") {
                            chapters.push(ZhdcChapterLink {
                                title: format!("{} {}", chapter_title, link.text().trim()),
                                url: resolve_url(base, href)?,
                            });
                        }
                    }
                }
            }
        }
    }

    Ok(ZhdcBook {
        name,
        author,
        front_cover,
        category,
        description,
        seo_title,
        seo_keywords,
        seo_description,
        chapters,
    })
}

/// 解析单章页面，得到标题、正文与 SEO 三项
fn parse_chapter(html: &str) -> AppResult<ZhdcChapter> {
    let document = Document::from(html);
    let title = document
        .find(Name("h1"))
        .next()
        .map(|node| node.text().trim().to_string())
        .filter(|value| !value.is_empty())
        .ok_or_else(|| parse_error("章节标题"))?;
    // 正文：旧版 #content；新版 #pageview 或 .panel_body
    let content = ["content", "pageview"]
        .into_iter()
        .find_map(|id| document.find(Attr("id", id)).next())
        .or_else(|| document.find(Class("panel_body")).next())
        .map(|node| node.text())
        .filter(|text| !text.trim().is_empty())
        .ok_or_else(|| parse_error("章节正文"))?;
    let seo_title = seo_title(&document).unwrap_or_else(|_| title.clone());
    let seo_keywords =
        meta_content(&document, "keywords").unwrap_or_else(|_| default_keywords(&title, ""));
    let seo_description =
        meta_content(&document, "description").unwrap_or_else(|_| summarize(content.trim()));
    Ok(ZhdcChapter {
        title,
        content,
        seo_title,
        seo_keywords,
        seo_description,
    })
}

/// 取某个 class 下第一段非空且未被 display:none 隐藏的文本。
///
/// `find_map` 会遍历所有匹配节点，闭包返回 `Some` 就停止并产出该值。
fn visible_text(document: &Document, class: &str) -> Option<String> {
    document.find(Class(class)).find_map(|node| {
        let hidden = node
            .attr("style")
            .map(|style| style.contains("display:none"))
            .unwrap_or(false);
        let text = node.text().trim().to_string();
        (!hidden && !text.is_empty()).then_some(text)
    })
}

/// 网站没有提供 meta keywords 时，用书名和作者生成关键词。
///
/// 用的是 Rust 的格式化字符串简写：`{name}` 会直接引用同名变量。
fn default_keywords(name: &str, author: &str) -> String {
    if author.is_empty() {
        format!("{name},{name}全文阅读,{name}在线阅读")
    } else {
        format!("{name},{author},{name}全文阅读,{name}在线阅读")
    }
}

/// 把正文或简介裁剪成适合作为 SEO 描述的定长摘要（按字符数，不是字节数）。
fn summarize(text: &str) -> String {
    text.chars().filter(|c| !c.is_control()).take(150).collect()
}

/// 按字符截断字符串到 `max_chars` 个字符（中文 1 字算 1 个，避免切坏 UTF-8）。
fn truncate_chars(value: &str, max_chars: usize) -> String {
    value.chars().take(max_chars).collect()
}

/// 取 `<title>` 文本并去掉站点后缀「_中华典藏」
fn seo_title(document: &Document) -> AppResult<String> {
    document
        .find(Name("title"))
        .next()
        .map(|node| node.text().trim_end_matches("_中华典藏").to_string())
        .ok_or_else(|| parse_error("SEO 标题"))
}

/// 取 `<meta name="..." content="...">` 的 `content` 值
fn meta_content(document: &Document, name: &str) -> AppResult<String> {
    document
        .find(Attr("name", name))
        .next()
        .and_then(|node| node.attr("content"))
        .map(str::to_string)
        .ok_or_else(|| {
            // match 作为参数传入：按 name 决定错误文案
            parse_error(match name {
                "keywords" => "SEO 关键词",
                _ => "SEO 描述",
            })
        })
}

/// 把相对链接拼成绝对 URL（爬到的 href 多为 `/xxx/1.html` 形式）
fn resolve_url(base: &Url, href: &str) -> AppResult<String> {
    base.join(href)
        .map(|url| url.to_string())
        .map_err(|_| AppError::Validation(format!("章节 URL 无效: {}", href)))
}

/// 统一的「页面解析失败」错误构造器，带上缺失的字段名便于排查
fn parse_error(field: &str) -> AppError {
    AppError::Validation(format!("中华典藏页面解析失败，缺少{}", field))
}

/// 单元测试：只测纯函数 `truncate_chars`，不触网、不连库
#[cfg(test)]
mod tests {
    use super::truncate_chars;

    /// SEO 描述必须按字符截断到 160，避免超出数据库列长度
    #[test]
    fn truncates_seo_description_to_database_character_limit() {
        let value = "书".repeat(161);

        assert_eq!(truncate_chars(&value, 160), "书".repeat(160));
    }

    /// 不足 160 字符时原样返回
    #[test]
    fn leaves_short_seo_description_unchanged() {
        let value = "中华典藏";

        assert_eq!(truncate_chars(value, 160), value);
    }
}
