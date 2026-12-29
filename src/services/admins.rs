//! 管理员服务 —— 管理员的增删改查与登录校验
//!
//! 本文件是「用户体系」的核心：登录、创建账号、改密码、分配角色都走这里。
//! 只被 controllers（JSON API）和 pages（HTML 页面）调用，自身不涉及 HTTP。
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
//!
//! # 本文件用到的 Rust 概念
//!
//! - **`struct AdminService;` 空结构体 + 关联函数**：所有方法都写成
//!   `fn xxx(db: &DatabaseConnection, ...)`，不需要 `self`，因此不必实例化。
//! - **`AppResult<T>` 与 `?`**：函数签名统一 `AppResult<...>`，
//!   内部的数据库调用靠 `?` 自动把 `DbErr` 转成 `AppError::Database`。
//! - **`Option<Model>`**：`find_by_id` 返回 `Ok(None)` 表示「查了但没有」，
//!   与「查询失败（Err）」是两件不同的事，上层要区分处理。
//! - **`ActiveModel` 与 `Set` / `NotSet`**：更新时只给需要变的列赋值（`Set`），
//!   其余列保持 `NotSet`（不会被写进 UPDATE 语句）。
//! - **`IntoActiveModel` trait**：`model.into_active_model()` 把只读 Model
//!   转成可写 ActiveModel；trait 必须在作用域内（顶部 `use`）才能调用。
//! - **`#[derive(Deserialize)]` / `#[derive(Serialize)]`**：DTO 的双向边界 ——
//!   输入结构体从请求反序列化，输出结构体序列化成 JSON/模板数据。
//! - **`impl From<AdminModel> for AdminResponse`**：实现标准库的 `From`，
//!   于是可以用 `AdminResponse::from(admin)` 或 `admin.into()` 做脱敏转换。
//! - **`ok_or_else(|| ...)`**：把 `Option` 转成 `Result`，闭包保证错误信息
//!   只在真的需要时才拼字符串。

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
// SeaORM 的查询都是基于 Entity 的静态方法，不需要实例化。
// 所以 Service 用 struct + impl 组织方法，但方法都用 &db 参数；
// 这样更符合 Rust 的风格，也更灵活（无需考虑 Service 的生命周期）。

/// 管理员业务服务（无状态，方法均为关联函数）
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
    /// - `Ok(None)`: 没找到（不是错误）
    /// - `Err(AppError::Database)`: 数据库错误
    pub async fn find_by_id(
        db: &sea_orm::DatabaseConnection,
        id: i32,
    ) -> AppResult<Option<AdminModel>> {
        let result = AdminEntity::find_by_id(id).one(db).await?;
        Ok(result)
    }

    /// 根据用户名查找
    ///
    /// 用于登录验证时查询用户（用户名在建表时是唯一的，所以最多一条）。
    pub async fn find_by_username(
        db: &sea_orm::DatabaseConnection,
        username: &str,
    ) -> AppResult<Option<AdminModel>> {
        let result = AdminEntity::find()
            // Column::Username 是宏生成的列枚举，.eq() 生成 WHERE username = ?
            .filter(Column::Username.eq(username))
            .one(db)
            .await?;
        Ok(result)
    }

    /// 分页获取管理员列表
    ///
    /// 先 `count` 出总数再取当前页数据：两次查询是 Offset 分页的标准做法。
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
    /// SeaORM 还提供 `paginate()` 自动分页:
    /// ```rust,no_run
    /// AdminEntity::find().order_by_desc(Column::Id).paginate(db, 18).fetch_next().await
    /// ```
    pub async fn list(
        db: &sea_orm::DatabaseConnection,
        params: &PageParams,
    ) -> AppResult<PagedData<AdminModel>> {
        // 先查总数（`as i64` 把 count 返回的 u64 转成与 PagedData 一致的类型）
        let total = AdminEntity::find().count(db).await? as i64;

        // 再查当前页数据
        let items = AdminEntity::find()
            .order_by_desc(Column::Id) // 按 ID 倒序 (最新的在前)
            .limit(params.limit()) // LIMIT：本页取多少条
            .offset(params.offset()) // OFFSET：跳过前面多少条
            .all(db)
            .await?;

        // PagedData::new 会顺便算出总页数
        Ok(PagedData::new(items, total, params.page, params.per_page))
    }

    // =========================================================================
    // 登录验证
    // =========================================================================

    /// 验证用户名密码是否正确
    ///
    /// # 密码加密方式 (与旧项目保持一致)
    ///
    /// ```text
    /// hash = sha1(password + "luck" + salt)
    /// ```
    ///
    /// 这个加密强度不高，生产环境建议换 bcrypt/argon2。
    ///
    /// # 返回
    ///
    /// - `Ok(Some(admin))`: 校验通过
    /// - `Ok(None)`: 用户不存在或密码错误（出于安全考虑不区分两者）
    /// - `Err(AppError::AuthFailed)`: 账号被冻结
    pub async fn verify_login(
        db: &sea_orm::DatabaseConnection,
        username: &str,
        password: &str,
    ) -> AppResult<Option<AdminModel>> {
        // 1. 根据用户名查询管理员。用 match 而不是 ?，因为「查不到」不是错误
        let admin = match AdminEntity::find()
            .filter(Column::Username.eq(username))
            .one(db)
            .await?
        {
            Some(a) => a,
            None => return Ok(None), // 用户不存在
        };

        // 2. 检查用户状态 (0=正常, 1=冻结)
        // `admin.status` 是 Option<i64>，与 Some(1) 比较只有在显式为 1 时成立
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
    ///
    /// 登录成功后调用；`ok_or_else` 把「查不到」转成 404 语义的错误，
    /// 闭包里的字符串只在出错时才构造。
    pub async fn update_last_login(
        db: &sea_orm::DatabaseConnection,
        admin_id: i32,
    ) -> AppResult<AdminModel> {
        let admin = AdminEntity::find_by_id(admin_id)
            .one(db)
            .await?
            .ok_or_else(|| AppError::NotFound(format!("管理员 ID={} 不存在", admin_id)))?;

        // 转成 ActiveModel 后只改 last_login 一列
        let mut active = admin.into_active_model();
        active.last_login = Set(Some(now()));

        // update 会执行 UPDATE 并返回最新行
        let updated = active.update(db).await?;
        Ok(updated)
    }

    // =========================================================================
    // 新增
    // =========================================================================

    /// 创建新管理员
    ///
    /// 会自动生成密码盐与加密密码；用户名已存在时返回校验错误。
    pub async fn create(
        db: &sea_orm::DatabaseConnection,
        input: CreateAdminInput,
    ) -> AppResult<AdminModel> {
        // 检查用户名是否已存在（数据库唯一索引会报错，但提前检查能给出更友好的提示）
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

        // 构造 Model（这里只是借用结构体当数据容器，随后会转成 ActiveModel）
        let admin = AdminModel {
            id: 0, // 占位，下面会被改成 NotSet 交给数据库自增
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

        // 注意: into_active_model() 会把主键也设成 Set(0)，
        // 直接 insert 会显式写入 id=0（破坏自增序列）。
        // 必须把主键改成 NotSet，让数据库自己生成自增 ID。
        let mut active = admin.into_active_model();
        active.id = sea_orm::ActiveValue::NotSet;

        // exec_with_returning: 插入后把数据库生成的行（含自增主键）返回
        let inserted = AdminEntity::insert(active).exec_with_returning(db).await?;

        Ok(inserted)
    }

    // =========================================================================
    // 修改
    // =========================================================================

    /// 更新管理员资料（密码为空时表示不修改密码）
    ///
    /// 所有字段都用 `Set(...)` 覆盖 —— 这是「整行更新」语义，
    /// 前端提交表单时必须带上完整字段，否则没用到的列会被写成空值。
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

        // 如果提供了新密码，则重新生成盐并加密后更新
        // 这里用 `if let Some(...)` 解包，None 时整段跳过（密码列保持 NotSet 之外的原值）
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

    /// 删除管理员
    ///
    /// # 返回
    ///
    /// 受影响的行数（正常情况下是 1）。返回 `u64` 便于调用方判断「到底删掉了没有」。
    pub async fn delete(db: &sea_orm::DatabaseConnection, id: i32) -> AppResult<u64> {
        // 先确认记录存在，避免「删了个不存在的 ID」却报成功
        let admin = AdminEntity::find_by_id(id)
            .one(db)
            .await?
            .ok_or_else(|| AppError::NotFound(format!("管理员 ID={} 不存在", id)))?;

        // Model::delete 会执行 DELETE，返回 DeleteResult
        let result = admin.delete(db).await?;
        Ok(result.rows_affected)
    }
}

// =============================================================================
// DTO (Data Transfer Object)
// -----------------------------------------------------------------------------
// DTO 是 Service 层和 Controller 层之间传递数据的结构体。
// 它们通常与 Entity（数据库模型）不同，因为:
// 1. Entity 有 id 自增字段，新增时不需要
// 2. Entity 里有 password / salt，返回给前端时要隐藏
// 3. DTO 可以承载校验逻辑（validate）

/// 创建管理员的输入参数
///
/// `#[derive(Deserialize)]` 让它能从 HTTP 请求（表单或 JSON）反序列化出来。
#[derive(Debug, Deserialize)]
pub struct CreateAdminInput {
    /// 登录名（唯一，≤16 字符）
    pub username: String,
    /// 明文密码（进库前会被 SHA1+盐 加密）
    pub password: String,
    /// 邮箱（可空）
    pub email: Option<String>,
    /// 手机号（可空）
    pub mobile: Option<String>,
    /// 所属角色 ID
    pub role: i32,
}

impl CreateAdminInput {
    /// 校验输入（业务规则集中在 DTO 上，避免散落在 handler 里）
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

/// 更新管理员的输入参数（`password` 为 `None` 表示不修改密码）
#[derive(Debug, Deserialize)]
pub struct UpdateAdminInput {
    /// 登录名
    pub username: String,
    /// 新密码；`None` 表示保持原密码不变
    pub password: Option<String>,
    /// 邮箱
    pub email: Option<String>,
    /// 手机号
    pub mobile: Option<String>,
    /// 所属角色 ID
    pub role: i32,
    /// 状态: 0=正常, 1=冻结
    pub status: i64,
}

impl UpdateAdminInput {
    /// 校验输入（更新时只强制要求用户名非空）
    pub fn validate(&self) -> AppResult<()> {
        if self.username.trim().is_empty() {
            return Err(AppError::Validation("用户名不能为空".to_string()));
        }
        Ok(())
    }
}

/// 登录输入（用户名 + 密码）
#[derive(Debug, Deserialize)]
pub struct LoginInput {
    /// 登录名
    pub username: String,
    /// 明文密码
    pub password: String,
}

/// 返回给前端的管理员信息（脱敏，不含 password / salt）
///
/// 与 `AdminModel` 分开定义的意义：**返回值里出现什么字段是由类型决定的**，
/// 只要 handler 返回 `AdminResponse`，就物理上不可能把密码哈希泄露出去。
#[derive(Debug, Serialize)]
pub struct AdminResponse {
    /// 管理员 ID
    pub id: i32,
    /// 登录名
    pub username: String,
    /// 邮箱
    pub email: Option<String>,
    /// 手机号
    pub mobile: Option<String>,
    /// 角色 ID
    pub role: Option<i32>,
    /// 状态: 0=正常, 1=冻结
    pub status: Option<i64>,
    /// 创建时间
    pub create_time: Option<chrono::NaiveDateTime>,
}

// 实现 From 后，`admin.into()` 或 `AdminResponse::from(admin)` 都能完成脱敏转换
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
