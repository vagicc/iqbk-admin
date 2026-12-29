//! 模板渲染（服务端渲染 HTML）
//!
//! 本项目后台页面不是前端框架渲染的，而是「后端拼 HTML」：
//! 处理函数把数据序列化成 JSON 值，Handlebars 模板负责把数据填进 HTML，
//! 最终返回完整页面给浏览器。这样首屏快、SEO 友好、也不需要前端构建工具。
//!
//! # 相比旧项目的两点改进
//!
//! 旧项目的 `template.rs` 每次渲染都重新读取模板文件并新建一个 Handlebars 实例，
//! 这里改成：
//!
//! 1. **只初始化一次**：用 `OnceLock` 保存 Handlebars 实例（进程内全局唯一），
//!    避免每个请求都读一遍磁盘上的几十个模板文件。
//! 2. **启动时全量注册**：第一次渲染时递归扫描 `views/` 目录，
//!    把所有模板按「相对路径」注册进去，例如 `admins/admins_list.html`。
//!
//! # 模板命名规则 (很重要)
//!
//! 模板名 = 相对 `views/` 的路径，**带 `.html` 后缀**。
//! 因为旧模板里写的是 `{{> (lookup this "parent")}}`，而 `parent` 的值是
//! `"frame_base.html"`，如果注册时把后缀去掉就会找不到这个 partial。
//!
//! # 页面模板是怎么拼起来的?
//!
//! 以 `admins/admins_list.html` 为例，它长这样：
//!
//! ```text
//! {{#*inline "child"}}  ...页面内容...  {{/inline}}
//! {{> (lookup this "parent")}}
//! ```
//!
//! 渲染时我们传入 `parent = "frame_base.html"`，于是最后一行等价于
//! `{{> frame_base.html}}`；而 `frame_base.html` 里又有 `{{> child}}`，
//! 于是页面内容就被塞进框架页的正文区域（顶部导航 + 左侧菜单）。
//!
//! # 本文件用到的 Rust 概念
//!
//! - **`static` + `OnceLock`**：`static` 是进程级全局变量；`OnceLock` 保证
//!   里面的值「只初始化一次」，之后 `get_or_init` 直接返回已有引用，
//!   且这个引用是 `&'static`（活得和进程一样久），可以安全地被任意线程共享。
//! - **闭包**：`ENGINE.get_or_init(|| { ... })` 中的 `|| {...}` 是闭包，
//!   只在第一次调用时执行，用来「懒初始化」模板引擎。
//! - **`&Map<String, Value>`（serde_json）**：Handlebars 的数据上下文就是
//!   「JSON 对象」的 Rust 表示；模板里的每个 `{{变量}}` 都从这个 Map 里取值。
//! - **`AppResult<T>` 与 `?`**：渲染失败统一转成 [`AppError::Internal`]，
//!   由上层 `?` 一路抛给 axum，最终变成 500 响应。
//! - **`if let Err(e) = ...`**：只关心失败分支的写法，成功分支无需命名变量。
//!
//! [`AppError::Internal`]: crate::error::AppError::Internal

use crate::error::{AppError, AppResult};
use crate::middleware::session::Session;

use handlebars::Handlebars;
use serde_json::{Map, Value};
use std::path::Path;
use std::sync::OnceLock;

/// 模板根目录（相对进程工作目录，所以必须在项目根目录启动程序）
const VIEWS_DIR: &str = "views";

/// 全局唯一的 Handlebars 实例
///
/// `'static` 生命周期参数表示引擎内部缓存的模板可以一直存活，无需担心借用关系。
static ENGINE: OnceLock<Handlebars<'static>> = OnceLock::new();

/// 获取模板引擎（第一次调用时初始化并注册所有模板）
///
/// 返回 `&'static Handlebars`，调用方拿到的是长期有效的共享引用，
/// 不需要也不允许修改它（模板已全部注册完毕，渲染是只读操作）。
pub fn engine() -> &'static Handlebars<'static> {
    ENGINE.get_or_init(|| {
        let mut hb = Handlebars::new();

        // 非严格模式: 模板里引用不存在的变量时渲染成空字符串, 而不是报错。
        // 旧模板里有大量可选字段，用严格模式会到处报错（模板得逐个改）。
        hb.set_strict_mode(false);

        let root = Path::new(VIEWS_DIR);
        if let Err(e) = register_dir(&mut hb, root, root) {
            // 这里不 panic: 万一模板目录暂时缺失，服务仍能启动，
            // 只是访问页面时会返回渲染错误（更容易在浏览器里看到问题）。
            tracing::error!("注册模板失败 ({}): {}", VIEWS_DIR, e);
        } else {
            tracing::info!("模板注册完成, 目录: {}", VIEWS_DIR);
        }

        hb
    })
}

/// 递归扫描目录，把每个 `.html` 文件注册成模板
///
/// # 参数
///
/// - `root`: 模板根目录 `views/`，用来计算模板名（相对路径）
/// - `dir`: 当前正在扫描的目录，递归时会变成子目录
///
/// # 返回
///
/// `std::io::Result<()>`：读目录失败时把 IO 错误交给调用方。
fn register_dir(hb: &mut Handlebars<'static>, root: &Path, dir: &Path) -> std::io::Result<()> {
    for entry in std::fs::read_dir(dir)? {
        let path = entry?.path();
        if path.is_dir() {
            // 递归进入子目录；`?` 会把深层错误直接往上抛
            register_dir(hb, root, &path)?;
        } else if path.extension().and_then(|e| e.to_str()) == Some("html") {
            // 只注册 .html 文件。
            // `extension()` 返回 Option<&OsStr>，`and_then(|e| e.to_str())`
            // 尝试转成 &str，整个过程只要有一步是 None 就整体为 None，
            // 所以这里不会 panic。
            //
            // 相对路径统一用 "/" 分隔，保证 Windows/Linux 下模板名一致
            let name = path
                .strip_prefix(root)
                // 理论上一定成功（path 是扫描 root 得到的），失败时退回原路径
                .unwrap_or(&path)
                .to_string_lossy()
                .replace('\\', "/");

            // map_err: 把 handlebars 的错误类型转成 io::Error，
            // 这样整个函数的错误类型保持单一（io::Error），调用方更好处理
            hb.register_template_file(&name, &path)
                .map_err(|e| std::io::Error::other(format!("注册模板 {} 失败: {}", name, e)))?;
        }
    }
    Ok(())
}

/// 渲染模板（调用方自己准备好全部数据）
///
/// # 参数
///
/// - `name`: 模板名，相对 `views/` 的路径（含 `.html`），如 `"login.html"`
/// - `data`: 模板上下文，模板里的变量都从这里取
///
/// # 返回
///
/// 渲染好的 HTML 字符串；失败包装为 [`AppError::Internal`]。
pub fn render(name: &str, data: &Map<String, Value>) -> AppResult<String> {
    engine()
        .render(name, data)
        .map_err(|e| AppError::Internal(format!("模板渲染失败 ({}): {}", name, e)))
}

/// 渲染「单页模板」（不需要左侧菜单，如登录页、提示页）
///
/// 会自动补上 `base_url` 变量，模板里的 `<base href="{{base_url}}static/...">` 依赖它。
///
/// # 参数
///
/// 这里 `mut data` 是**按值**接收（不是引用）：
/// 因为要在函数内部插入 `base_url` 再交给 `render`，
/// 按值接收可以避免影响调用方的 Map，也省去一次 clone。
pub fn render_single(
    name: &str,
    mut data: Map<String, Value>,
    base_url: &str,
) -> AppResult<String> {
    data.insert("base_url".to_string(), Value::String(base_url.to_string()));
    render(name, &data)
}

/// 渲染「框架页模板」（带顶部导航 + 左侧菜单，如首页、各业务列表页）
///
/// 旧项目 `template::view()` 的等价实现，会自动补全模板需要的公共变量:
/// - `parent`      : 父模板名（固定 `frame_base.html`）
/// - `base_url`    : 网站基础地址
/// - `current`     : 当前路径对应的菜单行（用于左侧菜单高亮）
/// - `left_menus`  : 当前角色可见的左侧菜单树
/// - `admin`       : 当前登录管理员（已去掉密码等敏感字段）
///
/// # 为什么是 `async fn`?
///
/// 因为要查数据库（当前菜单、左侧菜单），而数据库访问是异步的。
/// 这也是本文件唯一需要 `db` 参数与 `.await` 的函数。
pub async fn render_page(
    db: &sea_orm::DatabaseConnection,
    name: &str,
    mut data: Map<String, Value>,
    session: &Session,
    base_url: &str,
) -> AppResult<String> {
    use crate::services::menus::MenuService;

    // 父模板: 所有业务页都继承 frame_base.html
    data.insert(
        "parent".to_string(),
        Value::String("frame_base.html".to_string()),
    );
    data.insert("base_url".to_string(), Value::String(base_url.to_string()));

    // 当前菜单（按请求路径匹配 menus.path_full），用于高亮左侧菜单项
    let current = MenuService::find_by_path(db, &session.url_path).await?;
    // serde_json::to_value 把实现了 Serialize 的结构体转成 Value（模板可用的通用格式）。
    // 理论上不会失败，这里仍然用 map_err + ? 保持「不 panic」的原则。
    data.insert(
        "current".to_string(),
        serde_json::to_value(current).map_err(AppError::from)?,
    );

    // 左侧菜单: 按角色过滤。`unwrap_or(1)` 表示角色为空时按「超级管理员」处理
    let role_id = session.admin.role.unwrap_or(1);
    let menus = MenuService::build_left_menus(db, role_id).await?;
    data.insert(
        "left_menus".to_string(),
        serde_json::to_value(menus).map_err(AppError::from)?,
    );

    // 只暴露前端需要的字段，不要把 password / salt 塞进 HTML
    // （模板数据会原样变成页面文字，泄露密码哈希等于泄露账号）
    let admin = serde_json::json!({
        "id": session.admin.id,
        "username": session.admin.username,
        "email": session.admin.email,
        "mobile": session.admin.mobile,
        "role": session.admin.role,
        "status": session.admin.status,
    });
    data.insert("admin".to_string(), admin);

    render(name, &data)
}
