//! 杂项工具函数
//!
//! 这些函数在多个层都会用到（登录、管理员 CRUD、爬虫等），集中放在这里，
//! 避免各模块重复实现一份。
//!
//! # 本文件用到的 Rust 概念
//!
//! - **迭代器链式调用**：`sample_iter(..).take(len).map(char::from).collect()`
//!   是 Rust 的惯用风格 —— 惰性迭代器只有到最后 `collect()` 才真正干活，
//!   中间每一步都只是「描述怎么算」，因此没有中间变量、也没有额外分配。
//! - **`map` / `collect`**：`map` 转换每个元素，`collect` 把迭代器收成
//!   `String`（因为 `char` 可以收集成字符串）。
//! - **`duration_since(..).map(|d| d.as_secs()).unwrap_or(0)`**：
//!   `Result`/`Option` 上的转换与兜底；系统时间早于 1970 时返回错误，这里兜底为 0。
//! - **`use` 写在函数体内**：`use sha1::{Digest, Sha1};` 放在 `sha1_encrypt` 里，
//!   作用域仅限该函数，可减少文件顶部的导入噪音（本地化依赖）。
//! - **trait 方法的隐式导入**：`hasher.update(...)`、`hasher.finalize()` 来自
//!   `Digest` trait，必须把 trait 导入作用域才能调用（Rust 的显式依赖风格）。

use rand::distributions::Alphanumeric;
use rand::{thread_rng, Rng};

/// 生成随机字符串
///
/// 只包含字母和数字（A-Z, a-z, 0-9）。
///
/// # 参数
///
/// - `len`: 字符串长度
///
/// # 示例
///
/// ```rust
/// use crate::common::utils::random_key;
///
/// let s = random_key(32);
/// assert_eq!(s.len(), 32);
/// ```
pub fn random_key(len: usize) -> String {
    thread_rng()
        // 从字母数字分布中采样（每次 next() 得到一个 u8）
        .sample_iter(&Alphanumeric)
        // 只取前 len 个
        .take(len)
        // u8 → char（保证结果是合法 UTF-8 文本）
        .map(char::from)
        // 收集成 String
        .collect()
}

/// 生成密码盐（10 位随机字符串）
///
/// 与旧项目保持一致的盐长度，这样历史数据的校验逻辑无需改动。
pub fn gen_salt() -> String {
    random_key(10)
}

/// Unix 时间戳（秒）
///
/// 返回自 1970-01-01 00:00:00 UTC 以来的秒数。
/// 用于「只需要一个单调时间数字」的场合（如生成 token 的随机种子）。
pub fn unix_timestamp() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// 获取当前时间（`NaiveDateTime`）
///
/// 用于数据库字段 `create_time` / `update_time` 等。
/// `Naive` 表示「不带时区信息」，与 PostgreSQL 的 `timestamp`（非 timestamptz）对应。
pub fn now() -> chrono::NaiveDateTime {
    chrono::Local::now().naive_local()
}

/// SHA1 加密
///
/// 与旧项目的加密方式保持一致: `sha1("密码" + "luck" + 盐值)`。
///
/// 注意：SHA1 已经不适合做密码哈希（速度快、易被彩虹表攻破），
/// 这里保留只是为了兼容历史数据；新项目建议用 bcrypt / argon2。
///
/// # 示例
///
/// ```rust
/// use crate::common::utils::{gen_salt, sha1_encrypt};
///
/// let salt = gen_salt();
/// let hash = sha1_encrypt("123456", &salt);
/// println!("密码哈希: {}", hash);
/// ```
pub fn sha1_encrypt(password: &str, salt: &str) -> String {
    use sha1::{Digest, Sha1};

    // 中间插入固定字符串 "luck"，与旧系统算法完全一致
    let salted = format!("{}luck{}", password, salt);
    let mut hasher = Sha1::new();
    // 哈希函数处理的是字节，所以要先 as_bytes()
    hasher.update(salted.as_bytes());

    // finalize() 消耗 hasher 并返回 20 字节摘要。
    // `{:x}` 是「十六进制小写」格式化，GenericArray 实现了 LowerHex，
    // 于是可以直接 format 成 40 位十六进制字符串。
    let result = hasher.finalize();
    format!("{:x}", result)
}
