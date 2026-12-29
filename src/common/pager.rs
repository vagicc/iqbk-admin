//! 分页工具
//!
//! SeaORM 自带分页功能（`Paginator` trait），但后台列表页还需要
//! 「页码导航条」这种更贴近模板的东西，所以这里自己实现一套。
//!
//! # 三种分页方式
//!
//! 1. **Offset 分页**（最常用）— `LIMIT page_size OFFSET (page-1)*page_size`
//!    - 简单直接，适合数据量不大的表（几十万行以内）
//!    - 缺点: OFFSET 越大越慢（数据库必须先扫过前面那些行）
//!
//! 2. **Cursor 分页**（高性能）— `WHERE id > last_id ORDER BY id LIMIT n`
//!    - 适合无限滚动的列表
//!    - 缺点: 不支持跳转到任意页
//!
//! 3. **SeaORM 内置 Paginator** — `query.paginate(db, page_size)`
//!    - 本质就是 Offset 分页的封装
//!
//! 本项目目前用 Offset 分页（与旧项目保持一致）。
//! 若将来需要高性能分页，可以切换到 Cursor 分页。
//!
//! # 本文件用到的 Rust 概念
//!
//! - **结构体 + `#[derive(Deserialize)]`**：`PageParams` 从 URL query 反序列化，
//!   `?page=2&per_page=10` 会自动填进对应字段。
//! - **`#[serde(default = "函数名")]`**：字段缺失时调用指定函数取默认值，
//!   比 `Option<u32>` 再手动判断更省事。
//! - **`impl` 方法与 `&self`**：`offset(&self)` 这类方法只读字段，
//!   用不可变借用 `&self`，不会把结构体消耗掉。
//! - **`u32` / `u64` / `i64` 的取舍**：页码用 `u32`，传给数据库的 LIMIT/OFFSET
//!   用 `u64`（sqlx 的约定），总条数用 `i64`（COUNT(*) 返回 i64）。
//! - **`max` / `clamp`**：标准库提供的数值「限幅」方法，
//!   可以一行代码防住 `page=0`、`per_page=999999` 这类恶意参数。
//! - **格式化字符串**：`format!("{}{}", a, b)` 拼接 URL 与页码。

use serde::Deserialize;

/// 分页参数
///
/// 由 axum 的 `Query<PageParams>` 提取器自动从 URL 查询串解析，
/// 例如请求 `GET /api/admins?page=2&per_page=10`。
///
/// ```rust,no_run
/// use axum::extract::Query;
/// use crate::common::pager::PageParams;
///
/// async fn list(Query(params): Query<PageParams>) {
///     println!("第 {} 页，每页 {} 条", params.page, params.per_page);
/// }
/// ```
#[derive(Debug, Clone, Deserialize)]
pub struct PageParams {
    /// 页码（从 1 开始，默认 1）
    #[serde(default = "default_page")]
    pub page: u32,

    /// 每页条数（默认 18，与配置项 PER_PAGE 的默认值保持一致）
    #[serde(default = "default_per_page")]
    pub per_page: u32,
}

/// serde 默认值函数：页码从 1 开始
fn default_page() -> u32 {
    1
}

/// serde 默认值函数：每页 18 条
fn default_per_page() -> u32 {
    18
}

impl PageParams {
    /// 创建分页参数（带安全纠偏）
    ///
    /// 不信任前端传来的数字：`page` 至少为 1，`per_page` 限制在 1..=1000。
    pub fn new(page: u32, per_page: u32) -> Self {
        Self {
            // 防止 page=0（数据库 OFFSET 会算出负数/异常值）
            page: page.max(1),
            // 防止 per_page=0 和 per_page 过大
            // 上限 1000 是安全阈值，防止恶意请求一次拉全表打爆数据库
            per_page: per_page.clamp(1, 1000),
        }
    }

    /// 计算 OFFSET（要跳过多少行）
    ///
    /// 返回 `u64` 是因为 sqlx 的 `offset()` 参数类型是 `u64`。
    pub fn offset(&self) -> u64 {
        // (page - 1) * per_page
        // page 已在构造时保证 >= 1，所以这里不会出现 u32 下溢
        ((self.page - 1) * self.per_page) as u64
    }

    /// 计算 LIMIT（本次取多少行）
    ///
    /// 同样需要 `as u64` 转换以匹配 sqlx 的参数类型。
    pub fn limit(&self) -> u64 {
        self.per_page as u64
    }

    /// 生成后台列表的分页 `<li>` 片段（与旧项目 `pager::default_full` 输出一致）
    ///
    /// 模板中的 `{{{pages}}}`（三个大括号 = 不转义）会原样输出这段 HTML，
    /// 所以这里返回的是多个 `<li>` 元素；
    /// 调用方负责把它们放进 `<ul class="pagination">` 里。
    pub fn page_links(&self, base_url: &str, path: &str, total: i64) -> String {
        pagination_html(base_url, path, total, self.page, self.per_page)
    }
}

/// 生成分页导航 HTML
///
/// `path` 是列表基础路径（不含域名和页码），例如 `book/list`；
/// 生成的链接形如 `{base_url}{path}/{页码}`。
///
/// # 参数
///
/// - `total`: 总记录数；为 0 时直接返回空串（不显示分页条）
/// - `page`: 当前页（1-based）
/// - `per_page`: 每页条数
///
/// # 返回
///
/// 若干 `<li>` 组成的字符串（首页/上一页/页码/下一页/末页）。
pub fn pagination_html(base_url: &str, path: &str, total: i64, page: u32, per_page: u32) -> String {
    // 没有数据就不必显示分页条
    if total <= 0 || per_page == 0 {
        return String::new();
    }

    let page_url = format!("{}{}", base_url, path);
    // 向上取整得到总页数：ceil(total / per_page)，
    // 用浮点除法的原因是整数除法会把余数抹掉（7/5 = 1 页，其实需要 2 页）
    let total_pages = ((total as f64) / (per_page as f64)).ceil() as u32;

    let mut show_left = 2; // 左边显示的数字页数
    let mut show_right = 2; // 右边显示的数字页数
    let mut page_html = String::new();

    // 首页（«）：只有在「当前页离第一页足够远」时才显示
    if page > 2 && page - show_left > 0 {
        page_html = format!(
            r#"
        <li><a href="{}"
            data-ci-pagination-page="1" rel="start">«</a></li>
            "#,
            page_url
        );
    }

    // 上一页
    if page > 1 {
        // 注意 `{2}` 是「按位置引用第三个参数」(page - 1)，
        // 而 `{}` 依次对应 page_html 和 page_url
        page_html = format!(
            r#"{}
            <li class="pre-page">
                <a href="{}/{}"
                data-ci-pagination-page="{2}" rel="prev">上一页</a>
            </li>
            "#,
            page_html,
            page_url,
            page - 1
        );

        // 左边的页码数字；左边不够时把空出来的名额挪到右边
        if page - show_left <= 0 {
            show_right += show_left;
            show_left = page - 1;
            show_right -= show_left;
        }
        // 从最左侧数字开始，逐个向前插入（插入后整体更靠前）
        while show_left > 0 {
            page_html = format!(
                r#"
            {}
            <li>
                <a href="{}/{}" data-ci-pagination-page="{2}">{2}</a>
            </li>
            "#,
                page_html,
                page_url,
                page - show_left
            );
            show_left -= 1;
        }
    }

    // 当前页（不可点击）
    page_html = format!(
        r#"
    {}
    <li class="active"><a href="javascript:void(0)" class="paging">{}</a></li>
    "#,
        page_html, page
    );

    // 右侧页码数字 + 下一页
    if page < total_pages {
        let mut offset = 1;
        loop {
            // 靠近末页时压缩右侧显示数量，否则会「显示到页数之外」
            if page + show_right > total_pages {
                show_right = total_pages - page;
            }
            if offset > show_right {
                break;
            }
            page_html = format!(
                r#"
            {}
            <li>
                <a href="{}/{}" data-ci-pagination-page="{2}">{2}</a>
            </li>
            "#,
                page_html,
                page_url,
                page + offset
            );
            offset += 1;
        }

        page_html = format!(
            r#"{}
            <li class="next-page">
                <a href="{}/{}"
                    data-ci-pagination-page="{2}" rel="next">下一页</a>
            </li>
            "#,
            page_html,
            page_url,
            page + 1
        );
    }

    // 末页（»）
    if page + show_right < total_pages {
        page_html = format!(
            r#"{}
            <li>
            <a href="{}/{}"
                        data-ci-pagination-page="{2}">»</a>
            </li>
            "#,
            page_html, page_url, total_pages
        );
    }

    page_html
}

// =============================================================================
// 分页结果结构
// -----------------------------------------------------------------------------

/// 分页计算后得到的页面信息（用于给模板/前端展示分页状态）
///
/// 与 [`PageParams`] 不同，这里是「只读结果」：
/// 由「参数 + 总条数」推导出来，再序列化给 Handlebars 或 JSON API 使用。
#[derive(Debug, Clone, serde::Serialize)]
pub struct PageInfo {
    /// 当前页码（1-based）
    pub page: u32,
    /// 每页条数
    pub per_page: u32,
    /// 总条数
    pub total: i64,
    /// 总页数
    pub total_pages: u32,
    /// 是否有上一页（模板里用来判断要不要渲染「上一页」按钮）
    pub has_prev: bool,
    /// 是否有下一页
    pub has_next: bool,
}

impl PageInfo {
    /// 根据总条数和分页参数计算页面信息
    ///
    /// 注意这里**没有**再对 `per_page` 做 0 检查：
    /// `PageParams` 要么由 `new()` 构造、要么由 serde 默认值兜底，
    /// 都不会是 0（内部代码依赖这个不变量，无需重复防御）。
    pub fn from_params(params: &PageParams, total: i64) -> Self {
        let total_pages = if total <= 0 {
            0
        } else {
            ((total as f64) / (params.per_page as f64)).ceil() as u32
        };

        Self {
            page: params.page,
            per_page: params.per_page,
            total,
            total_pages,
            has_prev: params.page > 1,
            has_next: params.page < total_pages,
        }
    }
}
