//! 分页工具模块
//!
//! SeaORM 自带了分页功能 (Paginator trait)，但有时候我们需要更灵活的分页方式。
//! 这里的工具函数既可以和 SeaORM 的内置分页配合，也可以独立使用。
//!
//! # 三种分页方式
//!
//! 1. **Offset 分页** (最常用) - `LIMIT page_size OFFSET (page-1)*page_size`
//!    - 简单直接，适合数据量不大的表 (几十万行以内)
//!    - 缺点: OFFSET 越大越慢 (数据库需要扫描前面的行才能定位)
//!
//! 2. **Cursor 分页** (高性能) - `WHERE id > last_id ORDER BY id LIMIT n`
//!    - 适合无限滚动的列表
//!    - 缺点: 不支持跳转到任意页
//!
//! 3. **SeaORM 内置 Paginator**
//!    - `query.paginate(db, page_size)`
//!    - 本质就是 Offset 分页的封装
//!
//! 本项目目前用 Offset 分页 (与旧项目保持一致)。
//! 如果将来需要高性能分页，可以切换到 Cursor 分页。

use serde::Deserialize;

/// 分页参数
///
/// axum 会自动把 URL query 参数解析到这个结构体里。
/// 比如请求 `GET /api/admins?page=2&per_page=10`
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
    /// 页码 (从 1 开始，默认 1)
    #[serde(default = "default_page")]
    pub page: u32,

    /// 每页条数 (默认 18，与常量 PER_PAGE 保持一致)
    #[serde(default = "default_per_page")]
    pub per_page: u32,
}

fn default_page() -> u32 {
    1
}
fn default_per_page() -> u32 {
    18
}

impl PageParams {
    /// 创建分页参数 (带默认值)
    pub fn new(page: u32, per_page: u32) -> Self {
        Self {
            // 防止 page=0 (数据库 OFFSET 会出问题)
            page: page.max(1),
            // 防止 per_page=0 和 per_page 过大
            // 上限 1000 是安全阈值，防止恶意请求打爆数据库
            per_page: per_page.clamp(1, 1000),
        }
    }

    /// 计算 OFFSET (传给数据库的 OFFSET 值)
    pub fn offset(&self) -> u64 {
        // (page - 1) * per_page
        // 注意 page 已经保证 >= 1，所以不会有 u32 下溢
        ((self.page - 1) * self.per_page) as u64
    }

    /// 计算 LIMIT (传给数据库的 LIMIT 值)
    pub fn limit(&self) -> u64 {
        self.per_page as u64
    }

    /// 生成后台列表的分页 `<li>` 片段 (与旧项目 pager::default_full 输出一致)
    ///
    /// 模板中的 `{{{pages}}}` 会原样输出这段 HTML，所以这里返回的是多个 `<li>` 元素，
    /// 调用方负责放在 `<ul class="pagination">` 里。
    pub fn page_links(&self, base_url: &str, path: &str, total: i64) -> String {
        pagination_html(base_url, path, total, self.page, self.per_page)
    }
}

/// 生成分页导航 HTML
///
/// `path` 是列表基础路径 (不含域名和页码)，例如 `book/list`；
/// 生成的链接形如 `{base_url}{path}/{页码}`。
pub fn pagination_html(base_url: &str, path: &str, total: i64, page: u32, per_page: u32) -> String {
    if total <= 0 || per_page == 0 {
        return String::new();
    }

    let page_url = format!("{}{}", base_url, path);
    let total_pages = ((total as f64) / (per_page as f64)).ceil() as u32;

    let mut show_left = 2; // 左边显示的数字数
    let mut show_right = 2; // 右边显示的数字数
    let mut page_html = String::new();

    // 首页
    if page > 2 && page - show_left > 0 {
        page_html = format!(
            r#"
        <li><a href="{}/"
            data-ci-pagination-page="1" rel="start">«</a></li>
            "#,
            page_url
        );
    }

    // 上一页
    if page > 1 {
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

        // 左边的页数数字, 左边不够时在右边补
        if page - show_left <= 0 {
            show_right += show_left;
            show_left = page - 1;
            show_right -= show_left;
        }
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

    // 当前页
    page_html = format!(
        r#"
    {}
    <li class="active"><a href="javascript:void(0)" class="paging">{}</a></li>
    "#,
        page_html, page
    );

    // 下一页及右边数字
    if page < total_pages {
        let mut offset = 1;
        loop {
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

    // 末页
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

/// 分页计算后得到的页面信息 (用于生成分页导航)
#[derive(Debug, Clone, serde::Serialize)]
pub struct PageInfo {
    /// 当前页码 (1-based)
    pub page: u32,
    /// 每页条数
    pub per_page: u32,
    /// 总条数
    pub total: i64,
    /// 总页数
    pub total_pages: u32,
    /// 是否有上一页
    pub has_prev: bool,
    /// 是否有下一页
    pub has_next: bool,
}

impl PageInfo {
    /// 根据总条数和分页参数计算页面信息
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
