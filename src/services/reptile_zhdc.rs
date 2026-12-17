//! 中华典藏爬虫与发布服务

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

pub struct ReptileZhdcService;

pub struct ZhdcListFilter {
    pub book_name: Option<String>,
    pub is_published: Option<bool>,
}

#[derive(Debug)]
struct ZhdcBook {
    name: String,
    author: String,
    front_cover: String,
    category: String,
    description: String,
    seo_title: String,
    seo_keywords: String,
    seo_description: String,
    chapters: Vec<ZhdcChapterLink>,
}

#[derive(Debug)]
struct ZhdcChapterLink {
    title: String,
    url: String,
}

#[derive(Debug)]
struct ZhdcChapter {
    title: String,
    content: String,
    seo_title: String,
    seo_keywords: String,
    seo_description: String,
}

impl ReptileZhdcService {
    pub async fn list(
        db: &DatabaseConnection,
        params: &PageParams,
        filter: ZhdcListFilter,
    ) -> AppResult<PagedData<reptile_zhdc_books::Model>> {
        let mut query = reptile_zhdc_books::Entity::find();
        let mut count_query = reptile_zhdc_books::Entity::find();

        if let Some(name) = filter.book_name.filter(|value| !value.is_empty()) {
            let like = format!("%{}%", name);
            query = query.filter(reptile_zhdc_books::Column::Name.like(&like));
            count_query = count_query.filter(reptile_zhdc_books::Column::Name.like(&like));
        }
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

    pub async fn find_book(
        db: &DatabaseConnection,
        id: i32,
    ) -> AppResult<Option<reptile_zhdc_books::Model>> {
        Ok(reptile_zhdc_books::Entity::find_by_id(id).one(db).await?)
    }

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

    /// 抓取书籍目录及全部章节。已存在相同来源 URL 时返回 None。
    pub async fn crawl(db: &DatabaseConnection, url: &str) -> AppResult<Option<i32>> {
        let base = Url::parse(url.trim())
            .map_err(|_| AppError::Validation("请输入完整的 http/https URL".into()))?;
        if !matches!(base.scheme(), "http" | "https") || base.host_str().is_none() {
            return Err(AppError::Validation("请输入完整的 http/https URL".into()));
        }

        let exists = reptile_zhdc_books::Entity::find()
            .filter(reptile_zhdc_books::Column::ReptileUrl.eq(base.as_str()))
            .one(db)
            .await?;
        if exists.is_some() {
            return Ok(None);
        }

        let client = http_client()?;
        let html = fetch_html(&client, base.as_str()).await?;
        let book = parse_book(&html, &base)?;
        let mut crawled_chapters = Vec::with_capacity(book.chapters.len());
        for link in &book.chapters {
            tracing::debug!(chapter = %link.title, url = %link.url, "抓取中华典藏章节");
            let html = fetch_html(&client, &link.url).await?;
            crawled_chapters.push((link.url.clone(), parse_chapter(&html)?));
        }

        let txn = db.begin().await?;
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
        let book_id = keys
            .first()
            .copied()
            .ok_or_else(|| AppError::Database(sea_orm::DbErr::RecordNotInserted))?;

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

    /// 单章发布会先建立正式书籍及全部章节，仅将指定章节设为已发布。
    pub async fn publish_chapter(
        db: &DatabaseConnection,
        chapter_id: i32,
        admin_id: i32,
    ) -> AppResult<i32> {
        let chapter = reptile_zhdc_chapters::Entity::find_by_id(chapter_id)
            .one(db)
            .await?
            .ok_or_else(|| AppError::NotFound(format!("爬虫章节 ID={} 不存在", chapter_id)))?;
        let book = Self::find_book(db, chapter.zhdc_books_id)
            .await?
            .ok_or_else(|| AppError::NotFound("爬虫表查无此书籍".into()))?;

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

        publish_internal(db, book.id, false, Some(chapter_id), admin_id).await?;
        Ok(book.id)
    }

    /// 保留旧项目的解析测试入口，不写入数据库。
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

async fn publish_internal(
    db: &DatabaseConnection,
    book_id: i32,
    publish_all: bool,
    chapter_id: Option<i32>,
    admin_id: i32,
) -> AppResult<()> {
    let txn = db.begin().await?;
    let book = reptile_zhdc_books::Entity::find_by_id(book_id)
        .one(&txn)
        .await?
        .ok_or_else(|| AppError::NotFound(format!("爬虫书籍 ID={} 不存在", book_id)))?;
    if book.is_published.unwrap_or(false) {
        return Err(AppError::Validation("该书籍已发布，请勿重复发布".into()));
    }
    let chapters = reptile_zhdc_chapters::Entity::find()
        .filter(reptile_zhdc_chapters::Column::ZhdcBooksId.eq(book_id))
        .order_by_asc(reptile_zhdc_chapters::Column::Id)
        .all(&txn)
        .await?;

    let new_book_id = insert_formal_book(&txn, &book, publish_all, admin_id).await?;
    let mut previous = None;
    for chapter in chapters {
        let published = publish_all || chapter_id == Some(chapter.id);
        let keys = book_chapters::Entity::insert(book_chapters::ActiveModel {
            book_id: Set(new_book_id),
            book_name: Set(chapter.book_name.clone()),
            author: Set(book.author.clone()),
            title: Set(chapter.title.clone()),
            visit: Set(0),
            previous: Set(previous),
            next: Set(None),
            publish: Set(Some(published)),
            seo_title: Set(chapter.seo_title.clone()),
            seo_keywords: Set(chapter.seo_keywords.clone()),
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

        if let Some(content) = chapter.content.clone().filter(|value| !value.is_empty()) {
            book_chapters_content::Entity::insert(book_chapters_content::ActiveModel {
                chapter_id: Set(insert_id),
                content: Set(content),
                last_time: Set(Some(now())),
            })
            .exec_without_returning(&txn)
            .await?;
        }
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

fn http_client() -> AppResult<reqwest::Client> {
    reqwest::Client::builder()
        .user_agent("Mozilla/5.0 (compatible; admin-iqbk/1.0)")
        .timeout(Duration::from_secs(30))
        .build()
        .map_err(|error| AppError::Internal(format!("创建 HTTP 客户端失败: {}", error)))
}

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

fn parse_book(html: &str, base: &Url) -> AppResult<ZhdcBook> {
    let document = Document::from(html);
    let h1 = document
        .find(Name("h1"))
        .next()
        .ok_or_else(|| parse_error("书名 h1"))?;
    let heading = h1.text();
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
            (!tags.is_empty()).then(|| tags.join(" "))
        })
        .unwrap_or_default();
    // SEO 三项缺失时用已解析内容兜底，避免整本抓取因网站改版直接失败
    let seo_title = seo_title(&document).unwrap_or_else(|_| name.clone());
    let seo_keywords =
        meta_content(&document, "keywords").unwrap_or_else(|_| default_keywords(&name, &author));
    let seo_description =
        meta_content(&document, "description").unwrap_or_else(|_| summarize(&description));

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
    let seo_keywords = meta_content(&document, "keywords")
        .unwrap_or_else(|_| default_keywords(&title, ""));
    let seo_description = meta_content(&document, "description")
        .unwrap_or_else(|_| summarize(content.trim()));
    Ok(ZhdcChapter {
        title,
        content,
        seo_title,
        seo_keywords,
        seo_description,
    })
}

/// 取某个 class 下第一段非空且未被 display:none 隐藏的文本。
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
fn default_keywords(name: &str, author: &str) -> String {
    if author.is_empty() {
        format!("{name},{name}全文阅读,{name}在线阅读")
    } else {
        format!("{name},{author},{name}全文阅读,{name}在线阅读")
    }
}

/// 把正文或简介裁剪成适合作为 SEO 描述的定长摘要。
fn summarize(text: &str) -> String {
    text.chars()
        .filter(|c| !c.is_control())
        .take(150)
        .collect()
}

fn truncate_chars(value: &str, max_chars: usize) -> String {
    value.chars().take(max_chars).collect()
}

fn seo_title(document: &Document) -> AppResult<String> {
    document
        .find(Name("title"))
        .next()
        .map(|node| node.text().trim_end_matches("_中华典藏").to_string())
        .ok_or_else(|| parse_error("SEO 标题"))
}

fn meta_content(document: &Document, name: &str) -> AppResult<String> {
    document
        .find(Attr("name", name))
        .next()
        .and_then(|node| node.attr("content"))
        .map(str::to_string)
        .ok_or_else(|| {
            parse_error(match name {
                "keywords" => "SEO 关键词",
                _ => "SEO 描述",
            })
        })
}

fn resolve_url(base: &Url, href: &str) -> AppResult<String> {
    base.join(href)
        .map(|url| url.to_string())
        .map_err(|_| AppError::Validation(format!("章节 URL 无效: {}", href)))
}

fn parse_error(field: &str) -> AppError {
    AppError::Validation(format!("中华典藏页面解析失败，缺少{}", field))
}

#[cfg(test)]
mod tests {
    use super::truncate_chars;

    #[test]
    fn truncates_seo_description_to_database_character_limit() {
        let value = "书".repeat(161);

        assert_eq!(truncate_chars(&value, 160), "书".repeat(160));
    }

    #[test]
    fn leaves_short_seo_description_unchanged() {
        let value = "中华典藏";

        assert_eq!(truncate_chars(value, 160), value);
    }
}
