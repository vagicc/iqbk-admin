//! 菜单服务 —— 后台左侧菜单与权限判断
//!
//! 本文件同时承担两个职责，因为二者的数据来源是同一组表（`menus` / `rights` / `roles`）：
//!
//! 1. **左侧菜单**：按角色过滤出一棵两级菜单树（[`MenuService::build_left_menus`]）；
//! 2. **权限判断**：给定角色与路径，判断能否访问（[`MenuService::check_user_right`]）。
//!
//! # 权限模型速览
//!
//! ```text
//! admins.role ──► roles.id ──► roles.rights = [right_id, ...]
//!                                   ▲
//! menus.path_full ──► rights.path_full ──► rights.right_id
//! ```
//!
//! 也就是说：**路径 = 权限点**。角色拥有若干权限点，就能访问对应路径。
//!
//! # 本文件用到的 Rust 概念
//!
//! - **`LeftMenu` 自定义序列化结构**：数据库 Model 里没有 `child` 字段，
//!   所以另建一个带 `Vec<MenuModel>` 的结构体用于模板/JSON 输出。
//! - **`#[derive(Serialize)]`**：让 `LeftMenu` 能直接作为 Handlebars 上下文的一部分。
//! - **`role.rights.unwrap_or_default()`**：`Option<Vec<i32>>` → `Vec<i32>`，
//!   没配权限时得到空 Vec（`unwrap_or_default()` 利用了 `Vec` 的 `Default` 实现）。
//! - **`contains(&r.right_id)`**：切片上的线性查找，权限列表通常只有几十项，够用。
//! - **`match Option` 的「查不到就自动建一条」**：这是本项目的一个特殊行为 ——
//!   访问到未登记的新路径时自动补一条权限记录（默认谁都不允许），
//!   方便管理员之后在角色页勾选，而不是让页面直接 500。
//! - **`async fn check_path_right(...)`（私有方法）**：只在本模块内部使用的辅助函数，
//!   不写 `pub` 就是模块私有，外部看不见。
//!
//! # 注意
//!
//! `check_path_right` 里查的是 `menus` 表的列枚举（`Column::PathFull`）去匹配
//! `rights` 表 —— 两张表的列名恰好相同（`path_full`），所以这段代码能跑通；
//! 阅读时留意它其实是在跨表拼条件。

use crate::entities::menus::{Column, Entity as MenuEntity, Model as MenuModel};
use crate::entities::rights::Entity as RightsEntity;
use crate::entities::roles::Entity as RoleEntity;
use crate::error::{AppError, AppResult};

use sea_orm::{
    ActiveModelTrait, ColumnTrait, EntityTrait, IntoActiveModel, ModelTrait, QueryFilter,
    QueryOrder, Set,
};
use serde::Serialize;

/// 菜单与权限业务服务
pub struct MenuService;

impl MenuService {
    /// 获取所有一级菜单（`level=1` 且 `is_show=true`），按 `order_by` 升序
    pub async fn get_level1_menus(db: &sea_orm::DatabaseConnection) -> AppResult<Vec<MenuModel>> {
        Ok(MenuEntity::find()
            .filter(Column::Level.eq(1))
            .filter(Column::IsShow.eq(true))
            .order_by_asc(Column::OrderBy)
            .all(db)
            .await?)
    }

    /// 获取某一级菜单下的子菜单（同样只取 `is_show=true`）
    pub async fn get_children(
        db: &sea_orm::DatabaseConnection,
        parent_id: i32,
    ) -> AppResult<Vec<MenuModel>> {
        Ok(MenuEntity::find()
            .filter(Column::Parent.eq(parent_id))
            .filter(Column::IsShow.eq(true))
            .order_by_asc(Column::OrderBy)
            .all(db)
            .await?)
    }

    /// 根据 URL 路径查找菜单（用于左侧菜单高亮当前项）
    pub async fn find_by_path(
        db: &sea_orm::DatabaseConnection,
        path_full: &str,
    ) -> AppResult<Option<MenuModel>> {
        Ok(MenuEntity::find()
            .filter(Column::PathFull.eq(path_full))
            .one(db)
            .await?)
    }

    /// 构建带层级的菜单树（`LeftMenu` 结构）
    ///
    /// 旧项目的 `get_left_menus` 会查出一级菜单，再循环每个一级菜单查子菜单；
    /// 这里逻辑相同，只是用 `.await` 异步执行。
    ///
    /// # 过滤规则
    ///
    /// - `role_id == 1`（超级管理员）：全部菜单，不做权限过滤；
    /// - 其它角色：一级菜单若有 `path_full` 就按权限判断是否展示；
    ///   若一级菜单只是「分组」（无 `path_full`），则逐个过滤它的子菜单。
    pub async fn build_left_menus(
        db: &sea_orm::DatabaseConnection,
        role_id: i32,
    ) -> AppResult<Vec<LeftMenu>> {
        let level1 = Self::get_level1_menus(db).await?;

        // 超级管理员 (role_id=1) 看所有菜单
        if role_id == 1 {
            let mut result = Vec::new();
            for menu in level1 {
                let children = Self::get_children(db, menu.id).await?;
                result.push(LeftMenu::with_children(menu, children));
            }
            return Ok(result);
        }

        // 非超级管理员需要根据角色权限过滤
        let role = RoleEntity::find_by_id(role_id)
            .one(db)
            .await?
            .ok_or_else(|| AppError::NotFound(format!("角色 ID={} 不存在", role_id)))?;

        // 角色拥有的权限 ID 列表 (数据库 int4[] 直接映射为 Vec<i32>)
        let role_rights: Vec<i32> = role.rights.unwrap_or_default();

        // 逐个一级菜单判断是否可见
        let mut result = Vec::new();
        for menu in level1 {
            // 一级菜单: 有些没有 path_full (只是分组，本身不对应页面)
            if let Some(path) = &menu.path_full {
                // 检查权限；无权限则跳过这一整组菜单
                if !Self::check_path_right(db, path, &role_rights).await? {
                    continue;
                }
            }

            let children = Self::get_children(db, menu.id).await?;
            let filtered_children = if menu.path_full.is_some() {
                // 一级已经有权限了，子菜单都展示
                children
            } else {
                // 一级是分组，过滤子菜单
                let mut filtered = Vec::new();
                for child in children {
                    if let Some(cpath) = &child.path_full {
                        if Self::check_path_right(db, cpath, &role_rights).await? {
                            filtered.push(child);
                        }
                    } else {
                        // 二级菜单也没有路径（纯占位），直接放行
                        filtered.push(child);
                    }
                }
                filtered
            };

            result.push(LeftMenu::with_children(menu, filtered_children));
        }

        Ok(result)
    }

    /// 判断某路径是否在角色权限内（左侧菜单用的私有版本）
    ///
    /// 若权限表里没有这条路径，会**自动插入**一条权限记录并返回 `false`
    /// —— 这样新页面上线后管理员能在角色页看到并授权，而不是「菜单点不开也查不到原因」。
    async fn check_path_right(
        db: &sea_orm::DatabaseConnection,
        path: &str,
        role_rights: &[i32],
    ) -> AppResult<bool> {
        let rights = RightsEntity::find()
            .filter(Column::PathFull.eq(path))
            .one(db)
            .await?;

        match rights {
            Some(r) => Ok(role_rights.contains(&r.right_id)),
            None => {
                // 权限记录不存在，自动创建并拒绝访问 (除非 role_id=1 超级管理员)
                // 主键必须为 NotSet，避免显式插入 right_id=0
                let mut active = crate::entities::rights::Model {
                    right_id: 0,
                    right_name: None,
                    path_full: path.to_string(),
                    right_detail: None,
                }
                .into_active_model();
                active.right_id = sea_orm::ActiveValue::NotSet;
                // 忽略插入结果：并发下可能已被别的请求插入，重复插入失败也不影响判断
                let _ = RightsEntity::insert(active).exec(db).await;
                Ok(false)
            }
        }
    }

    /// 检查用户是否有权访问某个路径（对外公开的严格版本）
    ///
    /// 与私有版 [`Self::check_path_right`] 的区别：
    /// 这里会先规范化路径（只取前两段），并且超级管理员直接放行。
    /// `Session` 提取器就是用这个函数做每请求鉴权的。
    pub async fn check_user_right(
        db: &sea_orm::DatabaseConnection,
        role_id: i32,
        path: &str,
    ) -> AppResult<bool> {
        if role_id == 1 {
            return Ok(true); // 超级管理员
        }

        // 处理路径: 取前两段 (/admins/index/3 -> admins/index)
        let normalized = normalize_path(path);
        let role = RoleEntity::find_by_id(role_id)
            .one(db)
            .await?
            .ok_or_else(|| AppError::NotFound(format!("角色 ID={} 不存在", role_id)))?;

        let role_rights: Vec<i32> = role.rights.unwrap_or_default();

        // 查找 path 对应的权限
        match RightsEntity::find()
            .filter(Column::PathFull.eq(&normalized))
            .one(db)
            .await?
        {
            Some(r) => Ok(role_rights.contains(&r.right_id)),
            None => {
                // 新路径自动创建权限 (主键 NotSet，避免显式插入 right_id=0)
                let mut active = crate::entities::rights::Model {
                    right_id: 0,
                    right_name: None,
                    path_full: normalized,
                    right_detail: None,
                }
                .into_active_model();
                active.right_id = sea_orm::ActiveValue::NotSet;
                let _ = RightsEntity::insert(active).exec(db).await;
                Ok(false) // 新路径默认不允许访问
            }
        }
    }

    // =========================================================================
    // 菜单管理页面专用方法 (不过滤 is_show，因为管理页要显示所有菜单)
    // =========================================================================

    /// 获取指定父菜单下的所有子菜单（管理页用，不过滤 `is_show`）
    pub async fn get_parent_all(
        db: &sea_orm::DatabaseConnection,
        parent_id: i32,
    ) -> AppResult<Vec<MenuModel>> {
        Ok(MenuEntity::find()
            .filter(Column::Parent.eq(parent_id))
            .order_by_asc(Column::OrderBy)
            .all(db)
            .await?)
    }

    /// 根据 ID 查找菜单（编辑页回填）
    pub async fn find_by_id(
        db: &sea_orm::DatabaseConnection,
        id: i32,
    ) -> AppResult<Option<MenuModel>> {
        Ok(MenuEntity::find_by_id(id).one(db).await?)
    }

    /// 获取指定级别的菜单（如 `level=1` 用于「父菜单 / 部门」下拉框）
    pub async fn get_by_level(
        db: &sea_orm::DatabaseConnection,
        level: i16,
    ) -> AppResult<Vec<MenuModel>> {
        Ok(MenuEntity::find()
            .filter(Column::Level.eq(level))
            .order_by_asc(Column::OrderBy)
            .all(db)
            .await?)
    }

    /// 创建菜单
    ///
    /// 与其它表一样：`id` 先占位 0，转成 ActiveModel 后置为 `NotSet`，
    /// 由数据库自增生成。
    pub async fn create(
        db: &sea_orm::DatabaseConnection,
        input: MenuInput,
    ) -> AppResult<MenuModel> {
        let model = MenuModel {
            id: 0,
            order_by: input.order_by,
            path_full: input.path_full,
            name: input.name,
            level: input.level,
            parent: input.parent,
            icon: input.icon,
            department: input.department,
            is_show: input.is_show,
        };

        let mut active = model.into_active_model();
        active.id = sea_orm::ActiveValue::NotSet;

        Ok(MenuEntity::insert(active).exec_with_returning(db).await?)
    }

    /// 更新菜单（整行覆盖）
    pub async fn update(
        db: &sea_orm::DatabaseConnection,
        id: i32,
        input: MenuInput,
    ) -> AppResult<MenuModel> {
        let menu = MenuEntity::find_by_id(id)
            .one(db)
            .await?
            .ok_or_else(|| AppError::NotFound(format!("菜单 ID={} 不存在", id)))?;

        let mut active = menu.into_active_model();
        active.order_by = Set(input.order_by);
        active.path_full = Set(input.path_full);
        active.name = Set(input.name);
        active.level = Set(input.level);
        active.parent = Set(input.parent);
        active.icon = Set(input.icon);
        active.department = Set(input.department);
        active.is_show = Set(input.is_show);

        Ok(active.update(db).await?)
    }

    /// 删除菜单（子菜单不会自动删除，需要业务层注意）
    pub async fn delete(db: &sea_orm::DatabaseConnection, id: i32) -> AppResult<u64> {
        let menu = MenuEntity::find_by_id(id)
            .one(db)
            .await?
            .ok_or_else(|| AppError::NotFound(format!("菜单 ID={} 不存在", id)))?;

        let result = menu.delete(db).await?;
        Ok(result.rows_affected)
    }
}

/// 菜单表单输入（新增 / 更新共用）
///
/// 只有 `Debug` 派生，因为它由页面 handler 手工构造，不从请求直接反序列化
/// （表单字段需要额外转换，例如 `is_show` 是复选框字符串）。
#[derive(Debug)]
pub struct MenuInput {
    /// 排序权重（越小越靠前）
    pub order_by: i16,
    /// 完整路径（分组型一级菜单为 `None`）
    pub path_full: Option<String>,
    /// 菜单名
    pub name: String,
    /// 层级: 1=一级, 2=二级
    pub level: Option<i16>,
    /// 父菜单 ID
    pub parent: Option<i32>,
    /// 图标类名
    pub icon: Option<String>,
    /// 部门分组
    pub department: Option<i32>,
    /// 是否显示
    pub is_show: bool,
}

/// 规范化 URL 路径
///
/// 旧项目的 `check_full_path` 逻辑：只保留前两段（`/admins/index/3` → `admins/index`）。
/// 与 `middleware::session::normalize_url_path` 是同一套规则的两份实现。
fn normalize_path(full_path: &str) -> String {
    let trimmed = full_path.trim_matches('/');
    if trimmed.is_empty() {
        return "/".to_string();
    }
    let parts: Vec<&str> = trimmed.split('/').collect();
    // 只有一段（如 /login）时直接返回该段
    if parts.len() < 2 {
        return parts[0].to_string();
    }
    format!("{}/{}", parts[0], parts[1])
}

/// 带子菜单的菜单结构（用于序列化后交给模板渲染左侧菜单）
///
/// 为什么不直接用 `MenuModel` 加字段？因为 `MenuModel` 是数据库映射类型，
/// 增删字段要跟着改表结构；这里另建一个「视图模型」，让展示需求与存储解耦。
#[derive(Debug, Serialize)]
pub struct LeftMenu {
    /// 菜单 ID
    pub id: i32,
    /// 排序权重
    pub order_by: i16,
    /// 菜单路径
    pub path_full: Option<String>,
    /// 菜单名
    pub name: String,
    /// 层级: 1=一级, 2=二级
    pub level: Option<i16>,
    /// 父菜单 ID
    pub parent: Option<i32>,
    /// 图标类名
    pub icon: Option<String>,
    /// 是否显示
    pub is_show: bool,
    /// 子菜单列表（模板里用 `{{#each child}}` 遍历）
    pub child: Vec<MenuModel>,
}

impl LeftMenu {
    /// 用「菜单行 + 子菜单列表」构造视图模型
    ///
    /// 这里按值接收两个参数并逐字段搬运：`menu` 被拆开后不会再使用，
    /// 直接移动字段（而不是 clone 字符串）可以省一次内存分配。
    pub fn with_children(menu: MenuModel, child: Vec<MenuModel>) -> Self {
        Self {
            id: menu.id,
            order_by: menu.order_by,
            path_full: menu.path_full,
            name: menu.name,
            level: menu.level,
            parent: menu.parent,
            icon: menu.icon,
            is_show: menu.is_show,
            child,
        }
    }
}
