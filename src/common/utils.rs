//! 杂项工具函数
//!
//! 这些函数在多个地方都会用到，集中放在这里。

use rand::distributions::Alphanumeric;
use rand::{thread_rng, Rng};

/// 生成随机字符串
///
/// 只包含字母和数字 (A-Z, a-z, 0-9)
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
        .sample_iter(&Alphanumeric)
        .take(len)
        .map(char::from)
        .collect()
}

/// 生成密码盐 (10 位随机字符串)
///
/// 与旧项目保持一致的盐长度
pub fn gen_salt() -> String {
    random_key(10)
}

/// Unix 时间戳 (秒)
///
/// 返回自 1970-01-01 00:00:00 UTC 以来的秒数
pub fn unix_timestamp() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// 获取当前时间 (NaiveDateTime)
///
/// 用于数据库字段 create_time, update_time 等
pub fn now() -> chrono::NaiveDateTime {
    chrono::Local::now().naive_local()
}

/// SHA1 加密
///
/// 与旧项目的加密方式保持一致: `sha1("密码luck盐值")`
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

    let salted = format!("{}luck{}", password, salt);
    let mut hasher = Sha1::new();
    hasher.update(salted.as_bytes());

    // 把哈希值转为小写十六进制字符串
    // Digest trait 有 finalize() 方法返回 GenericArray
    let result = hasher.finalize();
    format!("{:x}", result)
}
