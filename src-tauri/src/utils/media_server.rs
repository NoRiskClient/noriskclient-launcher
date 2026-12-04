use std::io::SeekFrom;
use std::path::{Path, PathBuf};

use axum::body::Body;
use axum::extract::{Query, State};
use axum::http::{header, HeaderMap, HeaderValue, Method, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::Router;
use serde::Deserialize;
use tokio::io::{AsyncReadExt, AsyncSeekExt};
use tokio::sync::OnceCell;
use tokio_util::io::ReaderStream;

use crate::config::{ProjectDirsExt, LAUNCHER_DIRECTORY};

const MEDIA_EXTENSIONS: &[&str] = &["mp4", "m4a", "mov", "webm", "gif", "wav", "aac", "opus", "ogg"];

static BASE_URL: OnceCell<Option<String>> = OnceCell::const_new();

#[derive(Clone)]
struct Access {
    token: String,
}

#[derive(Deserialize)]
struct MediaQuery {
    token: String,
    path: PathBuf,
}

pub async fn base_url() -> Option<String> {
    BASE_URL
        .get_or_init(|| async {
            match start().await {
                Ok(url) => Some(url),
                Err(error) => {
                    log::error!("Could not start the local clip media server: {error}");
                    None
                }
            }
        })
        .await
        .clone()
}

async fn start() -> std::io::Result<String> {
    let token = uuid::Uuid::new_v4().simple().to_string();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
    let address = listener.local_addr()?;
    let app = Router::new()
        .route("/media", get(serve).head(serve).options(preflight))
        .with_state(Access { token: token.clone() });
    tokio::spawn(async move {
        if let Err(error) = axum::serve(listener, app).await {
            log::error!("The local clip media server stopped: {error}");
        }
    });
    log::info!("Serving clip media to the webview on {address}");
    Ok(format!("http://{address}/media?token={token}"))
}

async fn preflight() -> Response {
    with_cors(StatusCode::NO_CONTENT.into_response())
}

fn with_cors(mut response: Response) -> Response {
    let headers = response.headers_mut();
    headers.insert(header::ACCESS_CONTROL_ALLOW_ORIGIN, HeaderValue::from_static("*"));
    headers.insert(header::ACCESS_CONTROL_ALLOW_HEADERS, HeaderValue::from_static("range"));
    headers.insert(
        header::ACCESS_CONTROL_EXPOSE_HEADERS,
        HeaderValue::from_static("content-range, content-length, accept-ranges"),
    );
    response
}

fn refuse(status: StatusCode) -> Response {
    with_cors(status.into_response())
}

async fn allowed_roots() -> Vec<PathBuf> {
    let mut roots = vec![LAUNCHER_DIRECTORY.root_dir(), std::env::temp_dir().join("nrc-clip-preview")];
    if let Ok(state) = crate::state::State::get().await {
        roots.push(state.config_manager.get_config().await.clips.resolved_output_dir());
    }
    roots.into_iter().filter_map(|root| root.canonicalize().ok()).collect()
}

async fn permitted(path: &Path) -> Option<PathBuf> {
    let extension = path.extension()?.to_str()?.to_ascii_lowercase();
    if !MEDIA_EXTENSIONS.contains(&extension.as_str()) {
        return None;
    }
    let resolved = path.canonicalize().ok()?;
    allowed_roots()
        .await
        .iter()
        .any(|root| resolved.starts_with(root))
        .then_some(resolved)
}

fn content_type(path: &Path) -> &'static str {
    match path.extension().and_then(|e| e.to_str()).map(str::to_ascii_lowercase).as_deref() {
        Some("mp4") => "video/mp4",
        Some("mov") => "video/quicktime",
        Some("webm") => "video/webm",
        Some("gif") => "image/gif",
        Some("m4a") | Some("aac") => "audio/mp4",
        Some("wav") => "audio/wav",
        Some("opus") | Some("ogg") => "audio/ogg",
        _ => "application/octet-stream",
    }
}

fn parse_range(value: &str, len: u64) -> Option<(u64, u64)> {
    let spec = value.strip_prefix("bytes=")?.split(',').next()?.trim();
    let (start, end) = spec.split_once('-')?;
    let (start, end) = match (start.trim(), end.trim()) {
        ("", suffix) => {
            let suffix: u64 = suffix.parse().ok()?;
            (len.saturating_sub(suffix), len.checked_sub(1)?)
        }
        (start, "") => (start.parse().ok()?, len.checked_sub(1)?),
        (start, end) => (start.parse().ok()?, end.parse::<u64>().ok()?.min(len.checked_sub(1)?)),
    };
    (start <= end && end < len).then_some((start, end))
}

async fn serve(
    State(access): State<Access>,
    method: Method,
    Query(query): Query<MediaQuery>,
    headers: HeaderMap,
) -> Response {
    if query.token != access.token {
        return refuse(StatusCode::FORBIDDEN);
    }
    let Some(path) = permitted(&query.path).await else {
        return refuse(StatusCode::NOT_FOUND);
    };
    let Ok(mut file) = tokio::fs::File::open(&path).await else {
        return refuse(StatusCode::NOT_FOUND);
    };
    let Ok(len) = file.metadata().await.map(|meta| meta.len()) else {
        return refuse(StatusCode::INTERNAL_SERVER_ERROR);
    };

    let range = headers
        .get(header::RANGE)
        .and_then(|value| value.to_str().ok())
        .map(|value| parse_range(value, len));
    let (status, start, end) = match range {
        Some(Some((start, end))) => (StatusCode::PARTIAL_CONTENT, start, end),
        Some(None) => {
            let mut response = refuse(StatusCode::RANGE_NOT_SATISFIABLE);
            if let Ok(value) = HeaderValue::from_str(&format!("bytes */{len}")) {
                response.headers_mut().insert(header::CONTENT_RANGE, value);
            }
            return response;
        }
        None => (StatusCode::OK, 0, len.saturating_sub(1)),
    };
    let length = if len == 0 { 0 } else { end - start + 1 };

    let body = if method == Method::HEAD || length == 0 {
        Body::empty()
    } else {
        if file.seek(SeekFrom::Start(start)).await.is_err() {
            return refuse(StatusCode::INTERNAL_SERVER_ERROR);
        }
        Body::from_stream(ReaderStream::new(file.take(length)))
    };

    let mut response = Response::new(body);
    *response.status_mut() = status;
    let headers = response.headers_mut();
    headers.insert(header::CONTENT_TYPE, HeaderValue::from_static(content_type(&path)));
    headers.insert(header::ACCEPT_RANGES, HeaderValue::from_static("bytes"));
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    if let Ok(value) = HeaderValue::from_str(&length.to_string()) {
        headers.insert(header::CONTENT_LENGTH, value);
    }
    if status == StatusCode::PARTIAL_CONTENT {
        if let Ok(value) = HeaderValue::from_str(&format!("bytes {start}-{end}/{len}")) {
            headers.insert(header::CONTENT_RANGE, value);
        }
    }
    with_cors(response)
}

#[cfg(test)]
mod tests {
    use super::parse_range;

    #[test]
    fn parses_ranges() {
        assert_eq!(parse_range("bytes=0-99", 1000), Some((0, 99)));
        assert_eq!(parse_range("bytes=900-", 1000), Some((900, 999)));
        assert_eq!(parse_range("bytes=-100", 1000), Some((900, 999)));
        assert_eq!(parse_range("bytes=0-5000", 1000), Some((0, 999)));
        assert_eq!(parse_range("bytes=1000-", 1000), None);
        assert_eq!(parse_range("bytes=5-2", 1000), None);
    }
}
