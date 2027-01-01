// Shared CSP adaptation and MIME lookup for embedded and `--web-dir` assets.

use std::path::Path;

pub(crate) fn adapt_csp(headers: &str) -> Option<String> {
    let mut in_wildcard = false;
    let mut raw_csp = None;
    for line in headers.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        if !line.starts_with([' ', '\t']) {
            in_wildcard = trimmed == "/*";
            continue;
        }
        if in_wildcard {
            if let Some(value) = trimmed.strip_prefix("Content-Security-Policy:") {
                raw_csp = Some(value.trim());
                break;
            }
        }
    }
    let directives: Vec<String> = raw_csp?
        .split(';')
        .filter_map(|part| {
            let mut tokens: Vec<&str> = part.split_whitespace().collect();
            let &name = tokens.first()?;
            if name == "connect-src" {
                return Some("connect-src 'self'".to_owned());
            }
            tokens.retain(|t| {
                *t != "https://static.cloudflareinsights.com"
                    && *t != "https://cloudflareinsights.com"
            });
            if name == "img-src" && !tokens.contains(&"blob:") {
                tokens.push("blob:");
            }
            Some(tokens.join(" "))
        })
        .collect();
    (!directives.is_empty()).then(|| directives.join("; "))
}

pub(crate) fn mime_type(path: &str) -> &'static str {
    match Path::new(path)
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
        .as_deref()
    {
        Some("html") => "text/html; charset=utf-8",
        Some("js" | "mjs") => "text/javascript; charset=utf-8",
        Some("css") => "text/css; charset=utf-8",
        Some("json") => "application/json; charset=utf-8",
        Some("wasm") => "application/wasm",
        Some("svg") => "image/svg+xml",
        Some("png") => "image/png",
        Some("webp") => "image/webp",
        Some("ico") => "image/x-icon",
        Some("woff2") => "font/woff2",
        Some("woff") => "font/woff",
        Some("ttf") => "font/ttf",
        Some("txt") => "text/plain; charset=utf-8",
        Some("md") => "text/markdown; charset=utf-8",
        _ => "application/octet-stream",
    }
}
