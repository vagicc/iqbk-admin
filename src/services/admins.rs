//! 管理员服务 - 管理员的 CRUD 操作
//!
//! # 典型用法
//!
//! ```rust,no_run
//! use crate::services::admins::AdminService;
//! use crate::db::Database;
//!
//! let db: Database = /* 获取数据库连接 */;
//!
//! // 根据 ID 查找
//! let admin = AdminService::find_by_id(&db, 1).await;
//!
//! // 验证登录
//! let ok = AdminService::verify_login(&db, "admin", "123456").await;
//! ```

use crate::common::pager::PageParams;
use crate::common::response::PagedData;
use crate::common::utils::{gen_salt, now, sha1_encrypt};
use crate::entities::admins::{Column, Entity as AdminEntity, Model as AdminModel};
use crate::error::{AppError, AppResult};

use sea_orm::{
    ActiveModelTrait, ColumnTrait, EntityTrait, IntoActiveModel, ModelTrait, PaginatorTrait,
    QueryFilter, QueryOrder, QuerySelect, Set,
};
use serde::{Deserialize, Serialize};

// =============================================================================
// Service 结构体
// -----------------------------------------------------------------------------
// SeaORM 的查询都是基于 Entity 的静态方法，不需要实例化
// 所以 Service 用 struct + impl 组织方法，但方法都用 &db 参数
// 这样更符合 Rust 的风格，也更灵活

pub struct AdminService;

impl AdminService {
    // =========================================================================
    // 查询操作
    // =========================================================================

    /// 根据主键 ID 查找单个管理员
    ///
    /// # 参数
    ///
    /// - `db`: 数据库连接池
    /// - `id`: 管理员主键
    ///
    /// # 返回
    ///
    /// - `Ok(Some(AdminModel))`: 找到了
    /// - `Ok(None)`: 没找到
    /// - `Err(DbErr)`: 数据库错误
    pub async fn find_by_id(
        db: &sea_orm::DatabaseConnection,
        id: i32,
    ) -> AppResult<Option<AdminModel>> {
        let result = AdminEntity::find_by_id(id).one(db).await?;
        Ok(result)
    }

    /// 根据用户名查找
    ///
    /// 用于登录验证时查询用户
    pub async fn find_by_username(
        db: &sea_orm::DatabaseConnection,
        username: &str,
    ) -> AppResult<Option<AdminModel>> {
        let result = AdminEntity::find()
            .filter(Column::Username.eq(username))
            .one(db)
            .await?;
        Ok(result)
    }

    /// 分页获取管理员列表
    ///
    /// # SeaORM vs Diesel 分页
    ///
    /// Diesel 手动写 LIMIT/OFFSET:
    /// ```rust,no_run
    /// admins.order_by(id.desc()).limit(limit).offset(offset)
    /// ```
    ///
    /// SeaORM 同样可以:
    /// ```rust,no_run
    /// AdminEntity::find().order_by_desc(Column::Id).limit(limit).offset(offset).all(db).await
    /// ```
    ///
    /// SeaORM 还提供 paginate() 自动分页:
    /// ```rust,no_run
    /// AdminEntity::find().order_by_desc(Column::Id).paginate(db, 18).fetch_next().await
    /// ```
    pub async fn list(
        db: &sea_orm::DatabaseConnection,
        params: &PageParams,
    ) -> AppResult<PagedData<AdminModel>> {
        // 先查总数
        let total = AdminEntity::find().count(db).await? as i64;

        // 再查当前页数据
        let items = AdminEntity::find()
            .order_by_desc(Column::Id) // 按 ID 倒序 (最新的在前)
            .limit(params.limit()) // LIMIT
            .offset(params.offset()) // OFFSET
            .all(db)
            .await?;

        Ok(PagedData::new(items, total, params.page, params.per_page))
    }

    // =========================================================================
    // 登录验证
    // =========================================================================

    /// 验证用户名密码是否正确
    ///
    /// # 密码加密方式 (与旧项目保持一致)
    ///
    /// ```
    /// hash = sha1(password + "luck" + salt)
    /// ```
    ///
    /// 这个加密强度不高，生产环境建议换 bcrypt/argon2
    pub async fn verify_login(
        db: &sea_orm::DatabaseConnection,
        username: &str,
        password: &str,
    ) -> AppResult<Option<AdminModel>> {
        // 1. 根据用户名查询管理员
        let admin = match AdminEntity::find()
            .filter(Column::Username.eq(username))
            .one(db)
            .await?
        {
            Some(a) => a,
            None => return Ok(None), // 用户不存在
        };

        // 2. 检查用户状态 (0=正常, 1=冻结)
        if admin.status == Some(1) {
            return Err(AppError::AuthFailed);
        }

        // 3. 用相同的加密规则算出哈希，比对数据库里的密码
        let hash = sha1_encrypt(password, &admin.salt);
        if hash != admin.password {
            return Ok(None); // 密码不对
        }

        Ok(Some(admin))
    }

    /// 更新最后登录时间
    pub async fn update_last_login(
        db: &sea_orm::DatabaseConnection,
        admin_id: i32,
    ) -> AppResult<AdminModel> {
        let admin = AdminEntity::find_by_id(admin_id)
            .one(db)
            .await?
            .ok_or_else(|| AppError::NotFound(format!("管理员 ID={} 不存在", admin_id)))?;

        let mut active = admin.into_active_model();
        active.last_login = Set(Some(now()));

        let updated = active.update(db).await?;
        Ok(updated)
    }

    // =========================================================================
    // 新增
    // =========================================================================

    /// 创建新管理员
    ///
    /// 会自动生成密码盐和加密密码
    pub async fn create(
        db: &sea_orm::DatabaseConnection,
        input: CreateAdminInput,
    ) -> AppResult<AdminModel> {
        // 检查用户名是否已存在
        let exists = AdminEntity::find()
            .filter(Column::Username.eq(&input.username))
            .one(db)
            .await?;
        if exists.is_some() {
            return Err(AppError::Validation("用户名已存在".to_string()));
        }

        // 生成盐 + 加密密码
        let salt = gen_salt();
        let password_hash = sha1_encrypt(&input.password, &salt);

        // 构造 ActiveModel (SeaORM 的新增语法)
        let admin = AdminModel {
            id: 0, // 自增主键，insert 后数据库会生成
            username: input.username,
            password: password_hash,
            salt,
            email: input.email,
            mobile: input.mobile,
            role: Some(input.role),
            status: Some(0), // 默认正常
            create_time: Some(now()),
            last_login: None,
        };

        // 注意: Model::into_active_model() 会把主键也设成 Set(0)，
        // 直接 insert 会显式写入 id=0（破坏自增序列）。
        // 必须把主键改成 NotSet，让数据库自己生成自增 ID。
        let mut active = admin.into_active_model();
        active.id = sea_orm::ActiveValue::NotSet;

        // insert 会返回插入后的完整 Model (含自增主键)
        let inserted = AdminEntity::insert(active).exec_with_returning(db).await?;

        Ok(inserted)
    }

    // =========================================================================
    // 修改
    // =========================================================================

    pub async fn update(
        db: &sea_orm::DatabaseConnection,
        id: i32,
        input: UpdateAdminInput,
    ) -> AppResult<AdminModel> {
        // 先查是否存在
        let admin = AdminEntity::find_by_id(id)
            .one(db)
            .await?
            .ok_or_else(|| AppError::NotFound(format!("管理员 ID={} 不存在", id)))?;

        // 转成 ActiveModel 来更新
        let mut active = admin.into_active_model();
        active.username = Set(input.username);
        active.email = Set(input.email);
        active.mobile = Set(input.mobile);
        active.role = Set(Some(input.role));
        active.status = Set(Some(input.status));

        // 如果提供了新密码，则加密后更新
        if let Some(new_password) = input.password {
            let new_salt = gen_salt();
            let hash = sha1_encrypt(&new_password, &new_salt);
            active.password = Set(hash);
            active.salt = Set(new_salt);
        }

        let updated = active.update(db).await?;
        Ok(updated)
    }

    // =========================================================================
    // 删除
    // =========================================================================

    pub async fn delete(db: &sea_orm::DatabaseConnection, id: i32) -> AppResult<u64> {
        // check exists
        let admin = AdminEntity::find_by_id(id)
            .one(db)
            .await?
            .ok_or_else(|| AppError::NotFound(format!("管理员 ID={} 不存在", id)))?;

        // 用 exec 执行删除，返回受影响的行数
        let result = admin.delete(db).await?;
        Ok(result.rows_affected)
    }
}

// =============================================================================
// DTO (Data Transfer Object)
// -----------------------------------------------------------------------------
// DTO 是 Service 层和 Controller 层之间传递数据的结构体
// 它们可能与 Entity (数据库模型) 不同，因为:
// 1. Entity 有 id 自增字段，新增时不需要
// 2. Entity 有 password_hash，返回给前端时要隐藏
// 3. DTO 可以包含校验逻辑

/// 创建管理员的输入参数
#[derive(Debug, Deserialize)]
pub struct CreateAdminInput {
    pub username: String,
    pub password: String,
    pub email: Option<String>,
    pub mobile: Option<String>,
    pub role: i32,
}

impl CreateAdminInput {
    /// 校验输入
    pub fn validate(&self) -> AppResult<()> {
        if self.username.trim().is_empty() {
            return Err(AppError::Validation("用户名不能为空".to_string()));
        }
        if self.username.len() > 16 {
            return Err(AppError::Validation("用户名不能超过 16 个字符".to_string()));
        }
        if self.password.trim().is_empty() {
            return Err(AppError::Validation("密码不能为空".to_string()));
        }
        Ok(())
    }
}

/// 更新管理员的输入参数 (password 可选)
#[derive(Debug, Deserialize)]
pub struct UpdateAdminInput {
    pub username: String,
    pub password: Option<String>, // None 表示不修改密码
    pub email: Option<String>,
    pub mobile: Option<String>,
    pub role: i32,
    pub status: i64,
}

impl UpdateAdminInput {
    pub fn validate(&self) -> AppResult<()> {
        if self.username.trim().is_empty() {
            return Err(AppError::Validation("用户名不能为空".to_string()));
        }
        Ok(())
    }
}

/// 登录输入
#[derive(Debug, Deserialize)]
pub struct LoginInput {
    pub username: String,
    pub password: String,
}

/// 返回给前端的管理员信息 (脱敏，不返回密码)
#[derive(Debug, Serialize)]
pub struct AdminResponse {
    pub id: i32,
    pub username: String,
    pub email: Option<String>,
    pub mobile: Option<String>,
    pub role: Option<i32>,
    pub status: Option<i64>,
    pub create_time: Option<chrono::NaiveDateTime>,
}

impl From<AdminModel> for AdminResponse {
    fn from(admin: AdminModel) -> Self {
        Self {
            id: admin.id,
            username: admin.username,
            email: admin.email,
            mobile: admin.mobile,
            role: admin.role,
            status: admin.status,
            create_time: admin.create_time,
        }
    }
}
