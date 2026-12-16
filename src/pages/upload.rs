//! multipart 文件上传示例页面，以及 Summernote 富文本图片上传接口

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

pub fn routes() -> Router<Arc<AppState>> {
    use axum::routing::{get, post};
    Router::new()
        .route("/upload/demo", get(demo_page).post(upload_demo))
        // 旧项目的 Summernote 图片上传地址，编辑器和模板里分别写有带/不带尾斜杠两种
        .route("/upload/summernote", post(upload_summernote))
        .route("/upload/summernote/", post(upload_summernote))
}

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

pub async fn upload_demo(
    session: OptionalSession,
    mut multipart: Multipart,
) -> AppResult<Response> {
    require_session(session)?;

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
pub async fn upload_summernote(
    session: OptionalSession,
    mut multipart: Multipart,
) -> Response {
    const MAX_IMAGE_SIZE: usize = 10 * 1024 * 1024;

    if require_session(session).is_err() {
        return upload_error(StatusCode::UNAUTHORIZED, "请先登录");
    }

    let mut image = None;
    loop {
        let field = match multipart.next_field().await {
            Ok(Some(field)) => field,
            Ok(None) => break,
            Err(error) => {
                tracing::warn!("读取 Summernote 上传表单失败: {}", error);
                return upload_error(StatusCode::BAD_REQUEST, "无法读取上传文件");
            }
        };
        if field.name() != Some("file") {
            continue;
        }
        if image.is_some() {
            return upload_error(StatusCode::BAD_REQUEST, "一次只能上传一张图片");
        }
        if field.file_name().is_none() {
            return upload_error(StatusCode::BAD_REQUEST, "缺少 file 图片字段");
        }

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

    let Some(bytes) = image else {
        return upload_error(StatusCode::BAD_REQUEST, "缺少 file 图片字段");
    };
    if bytes.is_empty() {
        return upload_error(StatusCode::BAD_REQUEST, "图片为空");
    }
    let Some(extension) = image_extension(&bytes) else {
        return upload_error(StatusCode::BAD_REQUEST, "仅支持 JPEG、PNG、GIF 和 WebP 图片");
    };

    let now = chrono::Local::now();
    let year = now.format("%Y").to_string();
    let relative_dir = format!("static/upload/summernote/{}", year);
    if let Err(error) = tokio::fs::create_dir_all(&relative_dir).await {
        tracing::error!("创建 Summernote 图片目录失败: {}", error);
        return upload_error(StatusCode::INTERNAL_SERVER_ERROR, "图片保存失败");
    }

    let timestamp = now.format("%Y%m%d%H%M%S");
    let random_suffix = rand::thread_rng().gen_range(0..1000);
    let filename = format!("{}{:03}.{}", timestamp, random_suffix, extension);
    let path = std::path::Path::new(&relative_dir).join(&filename);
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
    if let Err(error) = tokio::io::AsyncWriteExt::write_all(&mut file, &bytes).await {
        tracing::error!("写入 Summernote 图片失败: {}", error);
        return upload_error(StatusCode::INTERNAL_SERVER_ERROR, "图片保存失败");
    }

    Json(serde_json::json!({
        "status": true,
        "image": format!("/static/upload/summernote/{}/{}", year, filename)
    }))
    .into_response()
}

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
