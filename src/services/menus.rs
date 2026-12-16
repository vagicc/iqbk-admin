//! 菜单服务 - 后台左侧菜单的获取

use crate::entities::menus::{Column, Entity as MenuEntity, Model as MenuModel};
use crate::entities::rights::Entity as RightsEntity;
use crate::entities::roles::Entity as RoleEntity;
use crate::error::{AppError, AppResult};

use sea_orm::{
    ActiveModelTrait, ColumnTrait, EntityTrait, IntoActiveModel, ModelTrait, QueryFilter,
    QueryOrder, Set,
};
use serde::Serialize;

pub struct MenuService;

impl MenuService {
    /// 获取所有一级菜单 (level=1 且 is_show=true)
    pub async fn get_level1_menus(db: &sea_orm::DatabaseConnection) -> AppResult<Vec<MenuModel>> {
        Ok(MenuEntity::find()
            .filter(Column::Level.eq(1))
            .filter(Column::IsShow.eq(true))
            .order_by_asc(Column::OrderBy)
            .all(db)
            .await?)
    }

    /// 获取某一级菜单下的子菜单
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

    /// 根据 URL 路径查找菜单
    pub async fn find_by_path(
        db: &sea_orm::DatabaseConnection,
        path_full: &str,
    ) -> AppResult<Option<MenuModel>> {
        Ok(MenuEntity::find()
            .filter(Column::PathFull.eq(path_full))
            .one(db)
            .await?)
    }

    /// 构建带层级的菜单树 (LeftMenu 结构)
    ///
    /// 旧项目的 get_left_menus 函数会查出一级菜单，
    /// 再循环每个一级菜单查出子菜单
    /// 这里同样的逻辑，但用 .await 异步执行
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

        // 收集所有 path_full 对应的 right_id
        let mut result = Vec::new();
        for menu in level1 {
            // 一级菜单: 有些没有 path_full (只是分组)
            if let Some(path) = &menu.path_full {
                // 检查权限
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
                        filtered.push(child);
                    }
                }
                filtered
            };

            result.push(LeftMenu::with_children(menu, filtered_children));
        }

        Ok(result)
    }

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
                let _ = RightsEntity::insert(active).exec(db).await;
                Ok(false)
            }
        }
    }

    /// 检查用户是否有权访问某个路径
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

    /// 获取指定父菜单下的所有子菜单 (管理页用，不过滤 is_show)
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

    /// 根据 ID 查找菜单
    pub async fn find_by_id(
        db: &sea_orm::DatabaseConnection,
        id: i32,
    ) -> AppResult<Option<MenuModel>> {
        Ok(MenuEntity::find_by_id(id).one(db).await?)
    }

    /// 获取指定级别的菜单 (如 level=1 用于 department 下拉)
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

    /// 更新菜单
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

    /// 删除菜单
    pub async fn delete(db: &sea_orm::DatabaseConnection, id: i32) -> AppResult<u64> {
        let menu = MenuEntity::find_by_id(id)
            .one(db)
            .await?
            .ok_or_else(|| AppError::NotFound(format!("菜单 ID={} 不存在", id)))?;

        let result = menu.delete(db).await?;
        Ok(result.rows_affected)
    }
}

/// 菜单表单输入
#[derive(Debug)]
pub struct MenuInput {
    pub order_by: i16,
    pub path_full: Option<String>,
    pub name: String,
    pub level: Option<i16>,
    pub parent: Option<i32>,
    pub icon: Option<String>,
    pub department: Option<i32>,
    pub is_show: bool,
}

/// 规范化 URL 路径
/// 旧项目的 check_full_path 逻辑: 只保留前两段
fn normalize_path(full_path: &str) -> String {
    let trimmed = full_path.trim_matches('/');
    if trimmed.is_empty() {
        return "/".to_string();
    }
    let parts: Vec<&str> = trimmed.split('/').collect();
    if parts.len() < 2 {
        return parts[0].to_string();
    }
    format!("{}/{}", parts[0], parts[1])
}

/// 带 children 的菜单结构 (用于 JSON 序列化返回给前端)
#[derive(Debug, Serialize)]
pub struct LeftMenu {
    pub id: i32,
    pub order_by: i16,
    pub path_full: Option<String>,
    pub name: String,
    pub level: Option<i16>,
    pub parent: Option<i32>,
    pub icon: Option<String>,
    pub is_show: bool,
    pub child: Vec<MenuModel>,
}

impl LeftMenu {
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
