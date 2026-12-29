//! multipart 文件上传示例页面，以及 Summernote 富文本图片上传接口
//!
//! 本文件包含两个独立功能：
//!
//! 1. `/upload/demo`：教学用的 multipart 演示，接收文件字段后只打印日志、不落盘；
//! 2. `/upload/summernote`：给富文本编辑器用的真实上传接口，把图片存到
//!    `static/upload/summernote/{年份}/` 并返回可直接访问的静态 URL。
//!
//! # 本文件用到的 Rust 概念
//!
//! - **`Multipart` 提取器 + 流式读取**：`multipart.next_field()` 逐个取字段，
//!   `field.chunk()` 逐块读内容——边读边累加，避免一次性把大文件读进内存。
//! - **`while let Some(x) = ...`**：流结束时返回 `None` 自动退出循环。
//! - **let-else**：`let Some(bytes) = image else { return ... };`
//!   是「解构失败就提前返回」的语法糖，比 `match` 更扁平。
//! - **`Option::is_some` 作为状态标记**：`image` 既是「是否已收到文件」的标志，
//!   又是内容容器，省掉一个额外布尔变量。
//! - **`b"\xFF\xD8\xFF"` 字节串字面量**：类型是 `&[u8; N]`，可直接与 `&[u8]`
//!   比较来识别图片格式（magic bytes），比信任扩展名安全。
//! - **`&bytes[8..12]`**：切片索引取字节区间，用于 WebP 的 `RIFF....WEBP` 判断。
//! - **`tokio::fs`**：异步文件 IO，与 axum 的异步运行时同一套；
//!   `create_dir_all` 可递归建目录，`OpenOptions::create_new` 保证不覆盖同名文件。
//! - **`AppError::Form(...)`**：把 multipart 的错误统一收敛成表单错误。
//! - **`StatusCode` 与 `Json` 组合**：错误时返回 `(状态码, JSON)`，前端按 `status`
//!   字段判断成败，这是 Summernote 约定的响应格式。

use axum::extract::{Multipart, State};
use axum::http::StatusCode;
use axum::response::{Html, IntoResponse, Response};
use axum::Json;
use axum::Router;
use rand::Rng;
use serde_json::Map;
use std::sync::Arc;

use crate::error::{AppError, AppResult};
use crate::middleware::session::OptionalSession;
use crate::pages::require_session;
use crate::template::render_page;
use crate::AppState;

/// 上传相关路由
pub fn routes() -> Router<Arc<AppState>> {
    use axum::routing::{get, post};
    Router::new()
        .route("/upload/demo", get(demo_page).post(upload_demo))
        // 旧项目的 Summernote 图片上传地址，编辑器和模板里分别写有带/不带尾斜杠两种
        .route("/upload/summernote", post(upload_summernote))
        .route("/upload/summernote/", post(upload_summernote))
}

/// GET /upload/demo - 显示上传演示页（需登录）
pub async fn demo_page(
    State(state): State<Arc<AppState>>,
    session: OptionalSession,
) -> AppResult<Response> {
    let session = require_session(session)?;
    let html = render_page(
        &state.db,
        "upload_demo.html",
        Map::new(),
        &session,
        &state.config.base_url,
    )
    .await?;
    Ok(Html(html).into_response())
}

/// POST /upload/demo - 接收 multipart 并打印每个字段的信息
///
/// 演示用：`mut multipart` 需要可变借用，因为每次 `next_field` 都会推进流。
pub async fn upload_demo(
    session: OptionalSession,
    mut multipart: Multipart,
) -> AppResult<Response> {
    require_session(session)?;

    // 逐个字段读取：普通文本字段没有文件名，文件字段才有 `file_name()`
    while let Some(field) = multipart
        .next_field()
        .await
        .map_err(|error| AppError::Form(error.to_string()))?
    {
        let field_name = field.name().unwrap_or_default().to_string();
        let filename = field.file_name().map(str::to_string);
        let bytes = field
            .bytes()
            .await
            .map_err(|error| AppError::Form(error.to_string()))?;
        tracing::info!(
            field = %field_name,
            filename,
            size = bytes.len(),
            "接收到上传字段"
        );
    }

    Ok(Html("文件上传成功!").into_response())
}

/// 接收并保存 Summernote 富文本编辑器提交的一张图片。
///
/// 请求必须包含名为 `file` 的 multipart 文件字段，图片最多 10 MiB，支持 JPEG、PNG、
/// GIF 和 WebP。文件按“本地时间戳 + 三位随机数”命名，存入
/// `static/upload/summernote/{年份}/`；成功响应 JSON 中的 `image` 字段是对应静态 URL。
///
/// 注意本函数的返回类型是 `Response` 而不是 `AppResult<Response>`：
/// 编辑器期望的错误格式是 `{"status": false, "error": ...}`，
/// 所以所有失败都就地转成响应，不交给全局错误层。
pub async fn upload_summernote(session: OptionalSession, mut multipart: Multipart) -> Response {
    // 单张图片大小上限：10 MiB
    const MAX_IMAGE_SIZE: usize = 10 * 1024 * 1024;

    // 未登录直接 401（不做跳转，因为对方是 AJAX 请求）
    if require_session(session).is_err() {
        return upload_error(StatusCode::UNAUTHORIZED, "请先登录");
    }

    let mut image = None;
    loop {
        // 手动 match：读取失败要返回 JSON 错误，而不是抛 AppError
        let field = match multipart.next_field().await {
            Ok(Some(field)) => field,
            Ok(None) => break, // 字段读完
            Err(error) => {
                tracing::warn!("读取 Summernote 上传表单失败: {}", error);
                return upload_error(StatusCode::BAD_REQUEST, "无法读取上传文件");
            }
        };
        // 只关心名为 file 的字段，其余忽略
        if field.name() != Some("file") {
            continue;
        }
        // 已经收过一张图，说明请求里有多张，直接拒绝
        if image.is_some() {
            return upload_error(StatusCode::BAD_REQUEST, "一次只能上传一张图片");
        }
        if field.file_name().is_none() {
            return upload_error(StatusCode::BAD_REQUEST, "缺少 file 图片字段");
        }

        // 分块读取并累加；超过上限立刻中止，避免内存被耗尽
        let mut bytes = Vec::new();
        let mut field = field;
        loop {
            match field.chunk().await {
                Ok(Some(chunk)) => {
                    if bytes.len() + chunk.len() > MAX_IMAGE_SIZE {
                        return upload_error(StatusCode::BAD_REQUEST, "图片超过 10 MB");
                    }
                    bytes.extend_from_slice(&chunk);
                }
                Ok(None) => break,
                Err(error) => {
                    tracing::warn!("读取 Summernote 上传内容失败: {}", error);
                    return upload_error(StatusCode::BAD_REQUEST, "无法读取上传文件");
                }
            }
        }
        image = Some(bytes);
    }

    // let-else：没收到图片就提前返回
    let Some(bytes) = image else {
        return upload_error(StatusCode::BAD_REQUEST, "缺少 file 图片字段");
    };
    if bytes.is_empty() {
        return upload_error(StatusCode::BAD_REQUEST, "图片为空");
    }
    // 按文件头识别格式；识别不出说明不是受支持的图片
    let Some(extension) = image_extension(&bytes) else {
        return upload_error(
            StatusCode::BAD_REQUEST,
            "仅支持 JPEG、PNG、GIF 和 WebP 图片",
        );
    };

    // 目录按年份分桶，避免单目录文件过多
    let now = chrono::Local::now();
    let year = now.format("%Y").to_string();
    let relative_dir = format!("static/upload/summernote/{}", year);
    if let Err(error) = tokio::fs::create_dir_all(&relative_dir).await {
        tracing::error!("创建 Summernote 图片目录失败: {}", error);
        return upload_error(StatusCode::INTERNAL_SERVER_ERROR, "图片保存失败");
    }

    // 文件名 = 时间戳 + 3 位随机数 + 扩展名，降低同名冲突概率
    let timestamp = now.format("%Y%m%d%H%M%S");
    let random_suffix = rand::thread_rng().gen_range(0..1000);
    let filename = format!("{}{:03}.{}", timestamp, random_suffix, extension);
    let path = std::path::Path::new(&relative_dir).join(&filename);
    // create_new(true)：同名文件已存在则报错，绝不覆盖别人的图片
    let mut file = match tokio::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&path)
        .await
    {
        Ok(file) => file,
        Err(error) => {
            tracing::error!("创建 Summernote 图片文件失败: {}", error);
            return upload_error(StatusCode::INTERNAL_SERVER_ERROR, "图片保存失败");
        }
    };
    // 写入全部字节；显式写全路径是因为 `AsyncWriteExt` trait 未在顶部导入
    if let Err(error) = tokio::io::AsyncWriteExt::write_all(&mut file, &bytes).await {
        tracing::error!("写入 Summernote 图片失败: {}", error);
        return upload_error(StatusCode::INTERNAL_SERVER_ERROR, "图片保存失败");
    }

    // Summernote 约定的成功响应：image 为可访问的静态 URL
    Json(serde_json::json!({
        "status": true,
        "image": format!("/static/upload/summernote/{}/{}", year, filename)
    }))
    .into_response()
}

/// 构造 Summernote 期望的错误响应（`status=false` + 错误文案）
fn upload_error(status: StatusCode, message: &str) -> Response {
    (
        status,
        Json(serde_json::json!({
            "status": false,
            "error": message
        })),
    )
        .into_response()
}

/// 根据文件内容开头的 magic bytes 判断常见图片格式。
///
/// 返回 `Option<&'static str>`：类型是「可选的、生命周期为静态的字符串」，
/// 因为它只可能是编译期就存在的字面量。
fn image_extension(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(b"\xFF\xD8\xFF") {
        Some("jpg")
    } else if bytes.starts_with(b"\x89PNG\r\n\x1A\n") {
        Some("png")
    } else if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        Some("gif")
    } else if bytes.len() >= 12 && bytes.starts_with(b"RIFF") && &bytes[8..12] == b"WEBP" {
        Some("webp")
    } else {
        None
    }
}
