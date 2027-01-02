//! Serves embedded (or `--web-dir`) Seed Seeker web assets with SPA routing,
//! `<meta name="seed-native-host" content="1">` injection, and gzip negotiation.

use std::fs;
use std::io::Read as _;
use std::path::{Path, PathBuf};

use axum::body::Body;
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse as _, Response};
use flate2::read::GzDecoder;

use super::web_meta::{adapt_csp, mime_type};

mod embedded {
    include!(concat!(env!("OUT_DIR"), "/web_assets.rs"));
}

const NATIVE_META: &str = r#"<meta name="seed-native-host" content="1">"#;
const FALLBACK_HTML: &str = concat!(
    "<!doctype html><html lang=\"en\"><head>",
    r#"<meta name="seed-native-host" content="1">"#,
    "<meta charset=\"utf-8\"><title>Seed Seeker</title></head><body>",
    "<h1>Seed Seeker native host</h1>",
    "<p>Web assets are not embedded in this build. Run <code>bun run build</code> ",
    "or pass <code>--web-dir &lt;DIR&gt;</code> to serve the web app.</p>",
    "</body></html>"
);

pub(super) struct Assets {
    dir: Option<PathBuf>,
    csp: String,
}

impl Assets {
    pub(super) fn new(web_dir: Option<PathBuf>) -> Self {
        let dir = web_dir.or_else(|| {
            (!embedded::EMBEDDED && Path::new("web/dist/index.html").is_file())
                .then(|| PathBuf::from("web/dist"))
        });
        let csp = dir
            .as_deref()
            .and_then(|root| fs::read_to_string(root.join("_headers")).ok())
            .and_then(|raw| adapt_csp(&raw))
            .unwrap_or_else(|| embedded::CSP.to_owned());
        Self { dir, csp }
    }

    pub(super) fn serve(&self, path: &str, headers: &HeaderMap) -> Response {
        if path == "/api" || path.starts_with("/api/") {
            return StatusCode::NOT_FOUND.into_response();
        }
        if let Some(target) = shell_target(path) {
            let html = self
                .load_html(target)
                .or_else(|| {
                    (target != "/index.html")
                        .then(|| self.load_html("/index.html"))
                        .flatten()
                })
                .map_or_else(|| FALLBACK_HTML.to_owned(), |raw| inject_native_meta(&raw));
            return self.response(
                html.into_bytes(),
                "text/html; charset=utf-8",
                "no-store",
                false,
                false,
            );
        }
        if let Some(root) = &self.dir {
            return self.serve_disk(root, path);
        }
        self.serve_embedded(path, headers)
    }

    fn load_html(&self, route: &str) -> Option<String> {
        if let Some(root) = &self.dir {
            return fs::read_to_string(resolve_disk_path(root, route)?).ok();
        }
        let (_, _, gz) = find_embedded(route)?;
        String::from_utf8(gunzip(gz).ok()?).ok()
    }

    fn serve_disk(&self, root: &Path, path: &str) -> Response {
        let Some(file) = resolve_disk_path(root, path) else {
            return StatusCode::NOT_FOUND.into_response();
        };
        let Ok(bytes) = fs::read(&file) else {
            return StatusCode::NOT_FOUND.into_response();
        };
        let mime = mime_type(path);
        if mime.starts_with("text/html") {
            return match String::from_utf8(bytes) {
                Ok(html) => self.response(
                    inject_native_meta(&html).into_bytes(),
                    mime,
                    "no-store",
                    false,
                    false,
                ),
                Err(_) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
            };
        }
        self.response(bytes, mime, cache_control(path, mime), false, false)
    }

    fn serve_embedded(&self, path: &str, headers: &HeaderMap) -> Response {
        let Some((_, mime, gz)) = find_embedded(path) else {
            return StatusCode::NOT_FOUND.into_response();
        };
        if mime.starts_with("text/html") {
            let Some(html) = gunzip(gz).ok().and_then(|b| String::from_utf8(b).ok()) else {
                return StatusCode::INTERNAL_SERVER_ERROR.into_response();
            };
            return self.response(
                inject_native_meta(&html).into_bytes(),
                mime,
                "no-store",
                false,
                false,
            );
        }
        let cache = cache_control(path, mime);
        if accepts_gzip(headers) {
            return self.response(gz.to_vec(), mime, cache, true, true);
        }
        match gunzip(gz) {
            Ok(plain) => self.response(plain, mime, cache, false, true),
            Err(_) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
        }
    }

    fn response(
        &self,
        body: Vec<u8>,
        content_type: &'static str,
        cache: &'static str,
        gzip: bool,
        vary: bool,
    ) -> Response {
        let mut builder = Response::builder()
            .status(StatusCode::OK)
            .header(header::CONTENT_TYPE, content_type)
            .header(header::CACHE_CONTROL, cache)
            .header(header::X_CONTENT_TYPE_OPTIONS, "nosniff")
            .header(header::REFERRER_POLICY, "no-referrer");
        if let Ok(csp) = HeaderValue::from_str(&self.csp) {
            builder = builder.header(header::CONTENT_SECURITY_POLICY, csp);
        }
        if gzip {
            builder = builder.header(header::CONTENT_ENCODING, "gzip");
        }
        if vary {
            builder = builder.header(header::VARY, "Accept-Encoding");
        }
        builder
            .body(Body::from(body))
            .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response())
    }
}

fn shell_target(path: &str) -> Option<&'static str> {
    match path.trim_end_matches('/') {
        "" | "/index.html" => Some("/index.html"),
        "/find" => Some("/find.html"),
        "/find/advanced" => Some("/find/advanced.html"),
        "/analyze" => Some("/analyze.html"),
        "/community" => Some("/community.html"),
        "/settings" => Some("/settings.html"),
        "/help" => Some("/help.html"),
        _ => None,
    }
}

fn find_embedded(path: &str) -> Option<(&'static str, &'static str, &'static [u8])> {
    embedded::FILES
        .binary_search_by_key(&path, |&(route, _, _)| route)
        .ok()
        .map(|idx| embedded::FILES[idx])
}

fn gunzip(data: &[u8]) -> std::io::Result<Vec<u8>> {
    let mut out = Vec::new();
    GzDecoder::new(data).read_to_end(&mut out)?;
    Ok(out)
}

fn inject_native_meta(html: &str) -> String {
    if let Some(pos) = html.to_ascii_lowercase().find("<head>") {
        let insert = pos + "<head>".len();
        let mut out = String::with_capacity(html.len() + NATIVE_META.len());
        out.push_str(&html[..insert]);
        out.push_str(NATIVE_META);
        out.push_str(&html[insert..]);
        return out;
    }
    format!("{NATIVE_META}{html}")
}

fn resolve_disk_path(root: &Path, request_path: &str) -> Option<PathBuf> {
    let rel = request_path.strip_prefix('/')?;
    if rel.is_empty()
        || rel.contains(['\0', '\\'])
        || matches!(rel, "_headers" | "altstore" | "altstore.json")
        || rel.starts_with("altstore/")
    {
        return None;
    }
    let mut candidate = root.to_path_buf();
    for seg in rel.split('/') {
        if seg.is_empty() || matches!(seg, "." | "..") || seg.contains(':') {
            return None;
        }
        candidate.push(seg);
    }
    let canonical_root = fs::canonicalize(root).ok()?;
    let canonical_file = fs::canonicalize(&candidate).ok()?;
    (canonical_file.starts_with(&canonical_root) && canonical_file.is_file())
        .then_some(canonical_file)
}

fn accepts_gzip(headers: &HeaderMap) -> bool {
    headers
        .get_all(header::ACCEPT_ENCODING)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(','))
        .any(|entry| {
            let mut parts = entry.split(';').map(str::trim);
            let enc = parts.next().unwrap_or_default();
            (enc.eq_ignore_ascii_case("gzip") || enc.eq_ignore_ascii_case("x-gzip"))
                && !parts.any(|p| {
                    p.strip_prefix("q=")
                        .or_else(|| p.strip_prefix("Q="))
                        .and_then(|q| q.trim().parse::<f32>().ok())
                        .is_some_and(|q| q <= 0.0)
                })
        })
}

fn cache_control(path: &str, mime: &str) -> &'static str {
    if mime.starts_with("text/html") {
        "no-store"
    } else if path.starts_with("/assets/") {
        "public, max-age=31536000, immutable"
    } else {
        "public, max-age=3600"
    }
}
