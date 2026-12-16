//! 模板渲染模块 (服务端渲染 HTML)
//!
//! 旧项目的 `template.rs` 每次渲染都会重新读取模板文件并新建一个 Handlebars 实例，
//! 这里做了两点改进，新手可以先记住结论再看代码：
//!
//! 1. **只初始化一次**：用 `OnceLock` 保存 Handlebars 实例 (进程内全局唯一)，
//!    避免每个请求都读一遍磁盘上的 40 个模板文件。
//! 2. **启动时全量注册**：启动后第一次渲染时递归扫描 `views/` 目录，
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
//! 于是页面内容就被塞进框架页的正文区域。

use crate::error::{AppError, AppResult};
use crate::middleware::session::Session;

use handlebars::Handlebars;
use serde_json::{Map, Value};
use std::path::Path;
use std::sync::OnceLock;

/// 模板根目录 (相对进程工作目录)
const VIEWS_DIR: &str = "views";

/// 全局唯一的 Handlebars 实例
static ENGINE: OnceLock<Handlebars<'static>> = OnceLock::new();

/// 获取模板引擎 (第一次调用时初始化并注册所有模板)
pub fn engine() -> &'static Handlebars<'static> {
    ENGINE.get_or_init(|| {
        let mut hb = Handlebars::new();

        // 非严格模式: 模板里引用不存在的变量时渲染成空字符串, 而不是报错。
        // 旧模板里有大量可选字段, 用严格模式会到处报错。
        hb.set_strict_mode(false);

        let root = Path::new(VIEWS_DIR);
        if let Err(e) = register_dir(&mut hb, root, root) {
            // 这里不 panic: 万一模板目录暂时缺失, 服务仍能启动,
            // 只是访问页面时会返回渲染错误。
            tracing::error!("注册模板失败 ({}): {}", VIEWS_DIR, e);
        } else {
            tracing::info!("模板注册完成, 目录: {}", VIEWS_DIR);
        }

        hb
    })
}

/// 递归扫描目录, 把每个 .html 文件注册成模板
fn register_dir(hb: &mut Handlebars<'static>, root: &Path, dir: &Path) -> std::io::Result<()> {
    for entry in std::fs::read_dir(dir)? {
        let path = entry?.path();
        if path.is_dir() {
            register_dir(hb, root, &path)?;
        } else if path.extension().and_then(|e| e.to_str()) == Some("html") {
            // 相对路径统一用 "/" 分隔, 保证 Windows/Linux 下模板名一致
            let name = path
                .strip_prefix(root)
                .unwrap_or(&path)
                .to_string_lossy()
                .replace('\\', "/");

            hb.register_template_file(&name, &path)
                .map_err(|e| std::io::Error::other(format!("注册模板 {} 失败: {}", name, e)))?;
        }
    }
    Ok(())
}

/// 渲染模板 (调用方自己准备好全部数据)
pub fn render(name: &str, data: &Map<String, Value>) -> AppResult<String> {
    engine()
        .render(name, data)
        .map_err(|e| AppError::Internal(format!("模板渲染失败 ({}): {}", name, e)))
}

/// 渲染「单页模板」(不需要左侧菜单, 如登录页、提示页)
///
/// 会自动补上 `base_url` 变量, 模板里的 `<base href="{{base_url}}static/...">` 依赖它。
pub fn render_single(
    name: &str,
    mut data: Map<String, Value>,
    base_url: &str,
) -> AppResult<String> {
    data.insert("base_url".to_string(), Value::String(base_url.to_string()));
    render(name, &data)
}

/// 渲染「框架页模板」(带顶部导航 + 左侧菜单, 如首页、各业务列表页)
///
/// 旧项目 `template::view()` 的等价实现，会自动补全:
/// - `parent`      : 父模板名 (固定 frame_base.html)
/// - `base_url`    : 网站基础地址
/// - `current`     : 当前路径对应的菜单行 (用于高亮)
/// - `left_menus`  : 当前角色可见的左侧菜单树
/// - `admin`       : 当前登录管理员 (已去掉密码等敏感字段)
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

    // 当前菜单 (按请求路径匹配 menus.path_full)
    let current = MenuService::find_by_path(db, &session.url_path).await?;
    data.insert(
        "current".to_string(),
        serde_json::to_value(current).map_err(AppError::from)?,
    );

    // 左侧菜单: 按角色过滤
    let role_id = session.admin.role.unwrap_or(1);
    let menus = MenuService::build_left_menus(db, role_id).await?;
    data.insert(
        "left_menus".to_string(),
        serde_json::to_value(menus).map_err(AppError::from)?,
    );

    // 只暴露前端需要的字段, 不要把 password / salt 塞进 HTML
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
