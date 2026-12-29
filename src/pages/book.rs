//! 书籍管理页面
//!
//! 后台最复杂的一个页面：同时管理「书籍」与「章节」两类数据，而章节又有
//! 两个入口（从某本书的章节页进入 / 从全部章节列表进入），保存后的返回地址
//! 也因此不同，所以章节编辑被抽成 `render_chapter_edit` 复用。
//!
//! # 路径对照
//!
//! | 功能       | 旧项目路径              | 新项目路径               |
//! |------------|-------------------------|--------------------------|
//! | 列表       | GET /book/list          | GET /book/list           |
//! | 分页       | GET /book/list/{n}      | GET /book/list/{n}       |
//! | 章节列表   | GET /book/chapters/{id} | GET /book/chapters/{id}  |
//!
//! 注意: 书籍的"列表"路径是 `/book/list`，不是 `/book/index`。
//!
//! # 本文件用到的 Rust 概念
//!
//! - **`std::str::FromStr`**：`BigDecimal::from_str(s)` 需要这个 trait 在作用域内，
//!   这是「trait 必须被 `use` 才能调用其方法」的典型例子。
//! - **`Option` 作为错误边界的缓冲**：表单里的价格/分类/完结状态都是字符串，
//!   先解析成 `Option<T>`，非法值变 `None` 而不是直接报错。
//! - **`or` 组合两个 Option**：`query.publish.or(query.finish)`，
//!   前者有值就用前者，否则用后者（两个参数名都来自旧模板）。
//! - **`match` 带守卫（guard）**：`Ok(n) if n > 0 => ...`，按「删除行数」区分成功与失败。
//! - **`Err(AppError::NotFound(_))`**：枚举变体的模式匹配，`_` 表示不关心内部字符串。
//! - **`for raw in ...split(',')` + `continue`**：批量删除时跳过空片段。
//! - **`impl BookForm { fn price_decimal(&self) }`**：借用 `self` 的辅助方法，
//!   调用时机在字段被 `move` 之前，否则会借用已移动的值。
//! - **`resolve_category` 返回元组**：`AppResult<(Option<i32>, Option<String>)>`
//!   一次带回「ID」与「分类名」两个值。
//! - **`render_chapter_edit` 的多个参数**：同一渲染逻辑服务两个入口，
//!   用参数区分 `form_action` 与返回地址，避免复制粘贴两份 60 行代码。

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::response::{Html, IntoResponse, Redirect, Response};
use axum::{Form, Json, Router};
use serde::Deserialize;
use serde_json::{json, Map, Value};
use std::str::FromStr;
use std::sync::Arc;

use crate::common::pager::PageParams;
use crate::common::response::ApiResponse;
use crate::error::{AppError, AppResult};
use crate::middleware::session::{OptionalSession, Session};
use crate::pages::require_session;
use crate::services::book_category::BookCategoryService;
use crate::services::book_chapters::{BookChaptersService, ChapterListFilter, UpdateChapterInput};
use crate::services::books::{BookService, CreateBookInput, ListFilter, UpdateBookInput};
use crate::template::{render_page, render_single};
use crate::AppState;

/// 书籍页面路由
pub fn routes() -> Router<Arc<AppState>> {
    use axum::routing::{get, post};

    Router::new()
        .route("/book/list", get(list_first))
        .route("/book/list/{page}", get(list_page))
        .route("/book/new", get(create_page).post(do_create))
        .route("/book/edit/{id}", get(edit_page).post(do_edit))
        .route("/book/delete/{id}", get(do_delete))
        .route("/book/delete", post(do_batch_delete))
        .route("/book/chapters/list", get(chapter_list_first))
        .route("/book/chapters/list/{page}", get(chapter_list_page))
        .route("/book/chapters/content/{id}", get(chapter_content))
        .route("/book/chapters/{book_id}", get(chapters_page))
        // 章节编辑 (来自某本书的章节页，保存后跳回该书章节页)
        .route(
            "/chapters/edit/{id}",
            get(chapter_edit_from_book).post(do_chapter_edit_from_book),
        )
        .route("/chapters/delete/{id}", get(chapter_delete_from_book))
        // 章节编辑 (来自全部章节列表，保存后跳回章节列表)
        .route(
            "/book/chapters/edit/{id}",
            get(chapter_edit_from_list).post(do_chapter_edit_from_list),
        )
        .route("/book/chapters/delete/{id}", get(chapter_delete_from_list))
        .route("/book/chapters/delete", post(do_chapter_batch_delete))
}

// =============================================================================
// 书籍列表
// =============================================================================

/// 书籍列表查询参数
#[derive(Debug, Deserialize)]
pub struct BookQuery {
    /// 书名关键字
    pub book_name: Option<String>,
    /// 作者关键字
    pub book_author: Option<String>,
    /// 分类 ID
    pub category_id: Option<i32>,
    /// 是否完结（0/1）
    pub finish: Option<i8>,
}

/// GET /book/list - 列表第 1 页
pub async fn list_first(
    State(state): State<Arc<AppState>>,
    session: OptionalSession,
    Query(query): Query<BookQuery>,
) -> AppResult<Response> {
    list_impl(state, session, 1, query).await
}

/// GET /book/list/{page} - 列表第 N 页
pub async fn list_page(
    State(state): State<Arc<AppState>>,
    session: OptionalSession,
    Path(page): Path<u32>,
    Query(query): Query<BookQuery>,
) -> AppResult<Response> {
    list_impl(state, session, page, query).await
}

/// 书籍列表的公共实现
async fn list_impl(
    state: Arc<AppState>,
    session: OptionalSession,
    page: u32,
    query: BookQuery,
) -> AppResult<Response> {
    let session = require_session(session)?;

    let params = PageParams {
        page,
        per_page: state.config.per_page,
    };
    // 关键字需要 clone：回填模板时还要再用一次
    let filter = ListFilter {
        book_name: query.book_name.clone(),
        book_author: query.book_author.clone(),
        category_id: query.category_id,
        finish: query.finish,
    };
    let paged = BookService::list(&state.db, &params, Some(filter)).await?;

    let list: Vec<Value> = paged
        .items
        .iter()
        .map(|b| {
            json!({
                "id": b.id,
                "name": b.name,
                "author": b.author,
                "publisher": b.publisher,
                "price": b.price,
                "category_id": b.category_id,
                "category": b.category,
                "finish": b.finish,
                "seo_keywords": b.seo_keywords,
                "create_time": b.create_time,
            })
        })
        .collect();

    let mut data = Map::new();
    data.insert("list_len".to_string(), json!(paged.total));
    data.insert("list".to_string(), json!(list));
    data.insert(
        "pages".to_string(),
        json!(params.page_links(&state.config.base_url, "book/list", paged.total)),
    );
    // 回填筛选条件
    data.insert(
        "get".to_string(),
        json!({
            "book_name": query.book_name,
            "book_author": query.book_author,
            "category_id": query.category_id,
            "finish": query.finish,
        }),
    );

    let html = render_page(
        &state.db,
        "book/list.html",
        data,
        &session,
        &state.config.base_url,
    )
    .await?;
    Ok(Html(html).into_response())
}

// =============================================================================
// 章节列表
// =============================================================================

/// GET /book/chapters/{book_id} - 某本书的章节列表（带书籍信息）
pub async fn chapters_page(
    State(state): State<Arc<AppState>>,
    session: OptionalSession,
    Path(book_id): Path<i32>,
) -> AppResult<Response> {
    let session = require_session(session)?;

    // 书不存在时直接返回一句纯文本（这一页没有跳转的入口可回）
    let book = match BookService::find_by_id(&state.db, book_id).await? {
        Some(b) => b,
        None => {
            return Ok(Html("查无此书籍".to_string()).into_response());
        }
    };

    let chapters = BookChaptersService::get_by_book_id(&state.db, book_id).await?;

    let chapters_json: Vec<Value> = chapters
        .iter()
        .map(|c| {
            json!({
                "id": c.id,
                "book_id": c.book_id,
                "title": c.title,
                "previous": c.previous,
                "next": c.next,
                "publish": c.publish,
                "create": c.create,
                "last_time": c.last_time,
            })
        })
        .collect();

    let mut data = Map::new();
    // 章节管理页要展示书籍简介、完结状态等，这里直接序列化完整书籍记录
    data.insert("book".to_string(), serde_json::to_value(&book)?);
    data.insert("chapters".to_string(), json!(chapters_json));

    let html = render_page(
        &state.db,
        "book/chapters.html",
        data,
        &session,
        &state.config.base_url,
    )
    .await?;
    Ok(Html(html).into_response())
}

// =============================================================================
// 全部章节列表与正文
// =============================================================================

/// 全部章节列表的查询参数
#[derive(Debug, Deserialize)]
pub struct ChapterQuery {
    /// 章节标题关键字
    pub title: Option<String>,
    /// 所属书籍 ID
    pub book_id: Option<i32>,
    /// 书名关键字
    pub book_name: Option<String>,
    /// 作者关键字
    pub book_author: Option<String>,
    /// 发布状态
    pub publish: Option<i8>,
    /// 完结状态（旧模板的字段名，语义同 publish）
    pub finish: Option<i8>,
}

/// GET /book/chapters/list - 全部章节第 1 页
async fn chapter_list_first(
    State(state): State<Arc<AppState>>,
    session: OptionalSession,
    Query(query): Query<ChapterQuery>,
) -> AppResult<Response> {
    chapter_list_impl(state, session, 1, query).await
}

/// GET /book/chapters/list/{page} - 全部章节第 N 页
async fn chapter_list_page(
    State(state): State<Arc<AppState>>,
    session: OptionalSession,
    Path(page): Path<u32>,
    Query(query): Query<ChapterQuery>,
) -> AppResult<Response> {
    chapter_list_impl(state, session, page, query).await
}

/// 全部章节列表的公共实现
async fn chapter_list_impl(
    state: Arc<AppState>,
    session: OptionalSession,
    page: u32,
    query: ChapterQuery,
) -> AppResult<Response> {
    let session = require_session(session)?;
    // 两个字段名指向同一个筛选条件，谁有值用谁
    let publish = query.publish.or(query.finish);
    let params = PageParams {
        page,
        per_page: state.config.per_page,
    };
    let paged = BookChaptersService::list(
        &state.db,
        &params,
        ChapterListFilter {
            title: query.title.clone(),
            book_id: query.book_id,
            book_name: query.book_name.clone(),
            book_author: query.book_author.clone(),
            publish,
        },
    )
    .await?;

    let mut data = Map::new();
    data.insert("list_len".into(), json!(paged.total));
    // 章节 Model 实现了 Serialize，直接整体转换
    data.insert("list".into(), serde_json::to_value(paged.items)?);
    data.insert(
        "pages".into(),
        json!(params.page_links(&state.config.base_url, "book/chapters/list", paged.total)),
    );
    // publish 与 finish 回填同一个值，兼容旧模板的两个下拉框
    data.insert(
        "get".into(),
        json!({
            "title": query.title,
            "book_id": query.book_id,
            "book_name": query.book_name,
            "book_author": query.book_author,
            "publish": publish,
            "finish": publish,
        }),
    );
    let html = render_page(
        &state.db,
        "chapters/list.html",
        data,
        &session,
        &state.config.base_url,
    )
    .await?;
    Ok(Html(html).into_response())
}

/// GET /book/chapters/content/{id} - 取章节正文（JSON，供前端懒加载）
///
/// 没找到正文时返回 204 No Content，而不是 404——这是旧接口的约定。
async fn chapter_content(
    State(state): State<Arc<AppState>>,
    session: OptionalSession,
    Path(id): Path<i32>,
) -> AppResult<Response> {
    require_session(session)?;
    match BookChaptersService::find_content(&state.db, id).await? {
        Some(content) => {
            Ok(ApiResponse::success_msg(content, "取得文章章节正文成功").into_response())
        }
        None => Ok((
            StatusCode::NO_CONTENT,
            Json(json!({ "status": 204, "message": "204查无数据" })),
        )
            .into_response()),
    }
}

// =============================================================================
// 新增书籍
// =============================================================================

/// 书籍表单 (新增 / 修改共用)
#[derive(Debug, Deserialize)]
pub struct BookForm {
    /// 书名（必填）
    pub name: String,
    /// 作者
    #[serde(default)]
    pub author: String,
    /// 出版社
    #[serde(default)]
    pub publisher: String,
    /// 封面图地址
    #[serde(default)]
    pub front_cover: String,
    /// 价格（字符串形式，需要转成 BigDecimal）
    #[serde(default)]
    pub price: String,
    // 表单下拉框的“请选择”会提交空字符串，用 String 接收再解析，避免 Option<i32> 反序列化失败
    /// 分类 ID（字符串形式）
    #[serde(default)]
    pub category_id: String,
    /// 简介
    #[serde(default)]
    pub description: String,
    /// 是否完结（"1" 表示完结）
    #[serde(default)]
    pub finish: String,
    /// SEO 标题
    #[serde(default)]
    pub seo_title: String,
    /// SEO 关键词
    #[serde(default)]
    pub seo_keywords: String,
    /// SEO 描述
    #[serde(default)]
    pub seo_description: String,
}

impl BookForm {
    /// 价格字符串解析为 BigDecimal，非法则置空
    ///
    /// `BigDecimal::from_str` 来自 `std::str::FromStr`，所以文件顶部必须 `use` 它。
    fn price_decimal(&self) -> Option<bigdecimal::BigDecimal> {
        let s = self.price.trim();
        if s.is_empty() {
            None
        } else {
            bigdecimal::BigDecimal::from_str(s).ok()
        }
    }

    /// finish: "1" 表示完本 -> true，其余 -> false
    fn finish_bool(&self) -> Option<bool> {
        Some(self.finish.trim() == "1")
    }

    /// 分类 ID：空字符串 -> None
    fn category_id_opt(&self) -> Option<i32> {
        let s = self.category_id.trim();
        if s.is_empty() {
            None
        } else {
            s.parse().ok()
        }
    }
}
/// GET /book/new - 新增书籍表单
pub async fn create_page(
    State(state): State<Arc<AppState>>,
    session: OptionalSession,
) -> AppResult<Response> {
    let session = require_session(session)?;

    let mut data = Map::new();
    data.insert("categories".to_string(), categories_json(&state).await?);

    let html = render_page(
        &state.db,
        "book/create.html",
        data,
        &session,
        &state.config.base_url,
    )
    .await?;
    Ok(Html(html).into_response())
}

/// POST /book/new - 提交新增
pub async fn do_create(
    State(state): State<Arc<AppState>>,
    session: OptionalSession,
    Form(form): Form<BookForm>,
) -> AppResult<Response> {
    let session = require_session(session)?;
    // 先把借用 self 的方法结果取出，避免字段被 move 后再借用 form
    let price = form.price_decimal();
    let finish = form.finish_bool();
    // 选了分类就以其为准（分类名取自分类表），未选则不设分类
    let (category_id, category) = resolve_category(&state, form.category_id_opt()).await?;

    BookService::create(
        &state.db,
        CreateBookInput {
            name: form.name,
            author: non_empty(form.author),
            publisher: non_empty(form.publisher),
            front_cover: non_empty(form.front_cover),
            price,
            category_id,
            category,
            description: non_empty(form.description),
            finish,
            seo_title: non_empty(form.seo_title),
            seo_keywords: non_empty(form.seo_keywords),
            seo_description: non_empty(form.seo_description),
            // 创建人 = 当前登录管理员
            create_id: Some(session.admin.id),
        },
    )
    .await?;

    Ok(Redirect::to("/book/list").into_response())
}

// =============================================================================
// 修改书籍
// =============================================================================

/// GET /book/edit/{id} - 修改书籍表单
pub async fn edit_page(
    State(state): State<Arc<AppState>>,
    session: OptionalSession,
    Path(id): Path<i32>,
) -> AppResult<Response> {
    let session = require_session(session)?;

    // 书不存在 → 提示页并跳回列表
    let book = match BookService::find_by_id(&state.db, id).await? {
        Some(b) => b,
        None => return Ok(hint_page(&state, "/book/list", "查无此数据: books 表")),
    };

    let mut data = Map::new();
    data.insert("categories".to_string(), categories_json(&state).await?);
    data.insert("edit".to_string(), serde_json::to_value(&book)?);

    let html = render_page(
        &state.db,
        "book/edit.html",
        data,
        &session,
        &state.config.base_url,
    )
    .await?;
    Ok(Html(html).into_response())
}

/// POST /book/edit/{id} - 提交修改
pub async fn do_edit(
    State(state): State<Arc<AppState>>,
    session: OptionalSession,
    Path(id): Path<i32>,
    Form(form): Form<BookForm>,
) -> AppResult<Response> {
    let _session = require_session(session)?;
    let price = form.price_decimal();
    let finish = form.finish_bool();
    let (category_id, category) = resolve_category(&state, form.category_id_opt()).await?;

    BookService::update(
        &state.db,
        id,
        UpdateBookInput {
            name: form.name,
            author: non_empty(form.author),
            publisher: non_empty(form.publisher),
            front_cover: non_empty(form.front_cover),
            price,
            category_id,
            category,
            description: non_empty(form.description),
            finish,
            seo_title: non_empty(form.seo_title),
            seo_keywords: non_empty(form.seo_keywords),
            seo_description: non_empty(form.seo_description),
        },
    )
    .await?;

    Ok(Redirect::to("/book/list").into_response())
}

// =============================================================================
// 删除 / 批量删除
// =============================================================================

/// GET /book/delete/{id} - 删除单本书，并用提示页告知成功/失败
pub async fn do_delete(
    State(state): State<Arc<AppState>>,
    session: OptionalSession,
    Path(id): Path<i32>,
) -> AppResult<Response> {
    let _session = require_session(session)?;
    // 分支覆盖三种情况：删掉了 / 没删到 / 出错（NotFound 单独美化文案）
    let message = match BookService::delete(&state.db, id).await {
        Ok(n) if n > 0 => "删除书籍成功！".to_string(),
        Ok(_) => format!("删除书籍失败：未找到 ID 为 {} 的书籍", id),
        // NotFound 的内部文案带“记录未找到”前缀，对用户不够友好，这里改写成简洁提示
        Err(AppError::NotFound(_)) => format!("删除书籍失败：该书籍不存在（ID {}）", id),
        Err(e) => format!("删除书籍失败：{}", e),
    };
    Ok(hint_page(&state, "/book/list", &message))
}

/// 批量删除表单 (del_ids 逗号分隔)
#[derive(Debug, Deserialize)]
pub struct BatchDeleteForm {
    /// 逗号分隔的书籍 ID
    #[serde(default)]
    pub del_ids: String,
}

/// POST /book/delete - 批量删除书籍，统计成功/失败数量后提示
pub async fn do_batch_delete(
    State(state): State<Arc<AppState>>,
    session: OptionalSession,
    Form(form): Form<BatchDeleteForm>,
) -> AppResult<Response> {
    let _session = require_session(session)?;
    let mut ok = 0usize;
    let mut fail = 0usize;
    for raw in form.del_ids.split(',') {
        let raw = raw.trim();
        if raw.is_empty() {
            continue; // 跳过空片段（如结尾多一个逗号）
        }
        // 嵌套 match：先看 ID 是否合法，再看删除结果
        match raw.parse::<i32>() {
            Ok(id) => match BookService::delete(&state.db, id).await {
                Ok(n) if n > 0 => ok += 1,
                _ => fail += 1,
            },
            Err(_) => fail += 1,
        }
    }
    // 根据成功/失败组合给出不同措辞
    let message = if fail == 0 {
        format!("批量删除成功！共删除 {} 本", ok)
    } else if ok == 0 {
        format!("批量删除失败：{} 条记录未找到或无法删除", fail)
    } else {
        format!("批量删除完成：成功 {} 本，失败 {} 条", ok, fail)
    };
    Ok(hint_page(&state, "/book/list", &message))
}

// =============================================================================
// 内部辅助
// =============================================================================

/// 解析书籍分类：分类名始终取自分类表，未选择下拉则为 None（不允许手填）
///
/// 返回 `(分类 ID, 分类名)`，写入书籍表时两个字段一起保存（冗余分类名）。
async fn resolve_category(
    state: &AppState,
    category_id: Option<i32>,
) -> AppResult<(Option<i32>, Option<String>)> {
    match category_id {
        Some(cid) => {
            // `map(|c| c.category)`：查不到分类时名字为 None（ID 仍保留）
            let name = BookCategoryService::find_by_id(&state.db, cid)
                .await?
                .map(|c| c.category);
            Ok((Some(cid), name))
        }
        None => Ok((None, None)),
    }
}

/// 书籍分类下拉数据
async fn categories_json(state: &AppState) -> AppResult<Value> {
    let cats = BookCategoryService::all(&state.db).await?;
    let list: Vec<Value> = cats
        .iter()
        .map(|c| json!({ "id": c.id, "category": c.category }))
        .collect();
    Ok(json!(list))
}

/// 空字符串转 None
fn non_empty(s: String) -> Option<String> {
    if s.trim().is_empty() {
        None
    } else {
        Some(s)
    }
}

/// 渲染提示页 (hint.html)
fn hint_page(state: &AppState, jump_url: &str, message: &str) -> Response {
    let mut data = Map::new();
    data.insert("jump_url".to_string(), Value::String(jump_url.to_string()));
    data.insert("message".to_string(), Value::String(message.to_string()));

    match render_single("hint.html", data, &state.config.base_url) {
        Ok(html) => Html(html).into_response(),
        Err(e) => e.into_response(),
    }
}

// =============================================================================
// 章节编辑 / 删除
// =============================================================================

/// 章节表单 (两个入口共用: /chapters/edit/{id} 与 /book/chapters/edit/{id})
#[derive(Debug, Deserialize)]
pub struct ChapterForm {
    /// 章节标题
    pub title: String,
    /// 书名（冗余字段）
    #[serde(default)]
    pub book_name: String,
    /// 作者（冗余字段）
    #[serde(default)]
    pub author: String,
    /// 发布状态（"1" 表示已发布）
    #[serde(default)]
    pub publish: String,
    /// 上一章 ID
    #[serde(default)]
    pub previous: Option<i32>,
    /// 下一章 ID
    #[serde(default)]
    pub next: Option<i32>,
    /// SEO 标题
    #[serde(default)]
    pub seo_title: String,
    /// SEO 关键词
    #[serde(default)]
    pub seo_keywords: String,
    /// SEO 描述
    #[serde(default)]
    pub seo_description: String,
    /// 正文
    #[serde(default)]
    pub content: String,
}

impl ChapterForm {
    /// "1" → true，其余 → false（表单的 checkbox/select 只会提交这两种值）
    fn publish_bool(&self) -> Option<bool> {
        Some(self.publish.trim() == "1")
    }

    /// 转成 service 层输入（消费 self，避免重复复制字符串）
    fn to_input(self) -> UpdateChapterInput {
        let publish = self.publish_bool();
        UpdateChapterInput {
            title: self.title,
            book_name: non_empty(self.book_name),
            author: non_empty(self.author),
            publish,
            seo_title: non_empty(self.seo_title),
            seo_keywords: non_empty(self.seo_keywords),
            seo_description: non_empty(self.seo_description),
            previous: self.previous,
            next: self.next,
            content: self.content,
        }
    }
}

/// 渲染章节编辑页 (两个入口共用，只 form_action / return_url / not_found_url 不同)
async fn render_chapter_edit(
    state: Arc<AppState>,
    session: Session,
    id: i32,
    form_action: String,
    return_url: &str,
    not_found_url: &str,
) -> AppResult<Response> {
    // 元组解构：章节元信息 + 正文（正文可能不存在）
    let (chapter, content) = match BookChaptersService::find_with_content(&state.db, id).await? {
        Some(v) => v,
        None => {
            return Ok(hint_page(
                &state,
                not_found_url,
                "查无此数据: book_chapters 表",
            ))
        }
    };

    // 模板用字符串广播状态（"1"/"0"），这里把 Option<bool> 摊平
    let publish_str = if chapter.publish.unwrap_or(false) {
        "1"
    } else {
        "0"
    };

    let mut data = Map::new();
    data.insert(
        "edit".to_string(),
        json!({
            "id": chapter.id,
            "book_id": chapter.book_id,
            "book_name": chapter.book_name,
            "author": chapter.author,
            "title": chapter.title,
            "publish": publish_str,
            "previous": chapter.previous,
            "next": chapter.next,
            "seo_title": chapter.seo_title,
            "seo_keywords": chapter.seo_keywords,
            "seo_description": chapter.seo_description,
            // 正文不存在时给空串，模板可以直接填进 textarea
            "content": content.map(|c| c.content).unwrap_or_default(),
        }),
    );
    // 这两个变量决定表单提交到哪个地址、取消后回哪一页
    data.insert("form_action".to_string(), Value::String(form_action));
    data.insert(
        "return_url".to_string(),
        Value::String(return_url.to_string()),
    );

    let html = render_page(
        &state.db,
        "chapters/edit.html",
        data,
        &session,
        &state.config.base_url,
    )
    .await?;
    Ok(Html(html).into_response())
}

/// GET /chapters/edit/{id} - 从某本书的章节页进入
pub async fn chapter_edit_from_book(
    State(state): State<Arc<AppState>>,
    session: OptionalSession,
    Path(id): Path<i32>,
) -> AppResult<Response> {
    let session = require_session(session)?;
    // 先取章节以拿到 book_id，构造正确的返回地址
    let return_url = match BookChaptersService::find_with_content(&state.db, id).await? {
        Some((c, _)) => format!("/book/chapters/{}", c.book_id),
        None => "/book/list".to_string(),
    };
    render_chapter_edit(
        state,
        session,
        id,
        format!("/chapters/edit/{}", id),
        &return_url,
        "/book/list",
    )
    .await
}

/// POST /chapters/edit/{id} - 保存后跳回该书章节页
pub async fn do_chapter_edit_from_book(
    State(state): State<Arc<AppState>>,
    session: OptionalSession,
    Path(id): Path<i32>,
    Form(form): Form<ChapterForm>,
) -> AppResult<Response> {
    let _session = require_session(session)?;
    // update 会返回更新后的行，用它的 book_id 决定跳转目标
    let updated = BookChaptersService::update(&state.db, id, form.to_input()).await?;
    Ok(Redirect::to(&format!("/book/chapters/{}", updated.book_id)).into_response())
}

/// GET /chapters/delete/{id} - 删除后跳回该书章节页
pub async fn chapter_delete_from_book(
    State(state): State<Arc<AppState>>,
    session: OptionalSession,
    Path(id): Path<i32>,
) -> AppResult<Response> {
    let _session = require_session(session)?;
    // 先查 book_id 才能知道往哪跳；查不到就回书籍列表
    let redirect = match BookChaptersService::find_with_content(&state.db, id).await? {
        Some((c, _)) => format!("/book/chapters/{}", c.book_id),
        None => "/book/list".to_string(),
    };
    let _ = BookChaptersService::delete(&state.db, id).await;
    Ok(Redirect::to(&redirect).into_response())
}

/// GET /book/chapters/edit/{id} - 从全部章节列表进入
pub async fn chapter_edit_from_list(
    State(state): State<Arc<AppState>>,
    session: OptionalSession,
    Path(id): Path<i32>,
) -> AppResult<Response> {
    let session = require_session(session)?;
    render_chapter_edit(
        state,
        session,
        id,
        format!("/book/chapters/edit/{}", id),
        "/book/chapters/list",
        "/book/chapters/list",
    )
    .await
}

/// POST /book/chapters/edit/{id} - 保存后跳回全部章节列表
pub async fn do_chapter_edit_from_list(
    State(state): State<Arc<AppState>>,
    session: OptionalSession,
    Path(id): Path<i32>,
    Form(form): Form<ChapterForm>,
) -> AppResult<Response> {
    let _session = require_session(session)?;
    BookChaptersService::update(&state.db, id, form.to_input()).await?;
    Ok(Redirect::to("/book/chapters/list").into_response())
}

/// GET /book/chapters/delete/{id} - 删除后跳回全部章节列表
pub async fn chapter_delete_from_list(
    State(state): State<Arc<AppState>>,
    session: OptionalSession,
    Path(id): Path<i32>,
) -> AppResult<Response> {
    let _session = require_session(session)?;
    let _ = BookChaptersService::delete(&state.db, id).await;
    Ok(Redirect::to("/book/chapters/list").into_response())
}

/// POST /book/chapters/delete - 批量删除章节
pub async fn do_chapter_batch_delete(
    State(state): State<Arc<AppState>>,
    session: OptionalSession,
    Form(form): Form<BatchDeleteForm>,
) -> AppResult<Response> {
    let _session = require_session(session)?;
    // 与书籍批量删除不同，这里非法 ID 直接跳过、不计数
    for raw in form.del_ids.split(',') {
        if let Ok(id) = raw.trim().parse::<i32>() {
            let _ = BookChaptersService::delete(&state.db, id).await;
        }
    }
    Ok(Redirect::to("/book/chapters/list").into_response())
}
