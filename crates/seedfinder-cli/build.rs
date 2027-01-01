//! Embeds the Vite-built Seed Seeker web app (`web/dist`) into `seed-seeker`
//! as gzip-compressed static assets when present.

use std::env;
use std::fmt::Write as _;
use std::fs;
use std::io::Write as _;
use std::path::{Path, PathBuf};

use flate2::{Compression, GzBuilder};

mod web_meta {
    include!("src/serve/web_meta.rs");
}

const DEFAULT_CSP: &str = "default-src 'self'; script-src 'self' 'wasm-unsafe-eval'; connect-src 'self'; worker-src 'self'; img-src 'self' data: blob:; style-src 'self' 'unsafe-inline'; font-src 'self'; object-src 'none'; base-uri 'self'; form-action 'self'; frame-ancestors 'none'";

fn main() {
    println!("cargo:rerun-if-env-changed=SEED_SEEKER_WEB_DIST");
    println!("cargo:rerun-if-env-changed=SEED_SEEKER_REQUIRE_WEB_DIST");
    println!("cargo:rerun-if-changed=src/serve/web_meta.rs");

    let dist = resolve_dist();
    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR"));
    let generated = out_dir.join("web_assets.rs");

    if !dist.join("index.html").is_file() {
        let required = env::var("SEED_SEEKER_REQUIRE_WEB_DIST")
            .is_ok_and(|v| v == "1" || v.eq_ignore_ascii_case("true"));
        assert!(
            !required,
            "SEED_SEEKER_REQUIRE_WEB_DIST is set, but {} was not found. \
             Run `bun run build` or set SEED_SEEKER_WEB_DIST.",
            dist.join("index.html").display()
        );
        let stub = format!(
            "pub const EMBEDDED: bool = false;\n\
             pub const CSP: &str = {DEFAULT_CSP:?};\n\
             pub const FILES: &[(&str, &str, &[u8])] = &[];\n"
        );
        fs::write(&generated, stub).expect("write stub web_assets.rs");
        return;
    }

    println!("cargo:rerun-if-changed={}", dist.display());
    let mut files = Vec::new();
    walk_dist(&dist, &dist, &mut files);
    files.sort_by(|a, b| a.0.cmp(&b.0));

    let csp = fs::read_to_string(dist.join("_headers"))
        .ok()
        .and_then(|raw| web_meta::adapt_csp(&raw))
        .unwrap_or_else(|| DEFAULT_CSP.to_owned());

    let asset_dir = out_dir.join("web_assets");
    fs::create_dir_all(&asset_dir).expect("create web_assets dir");

    let mut code = format!(
        "pub const EMBEDDED: bool = true;\n\
         pub const CSP: &str = {csp:?};\n\
         pub const FILES: &[(&str, &str, &[u8])] = &[\n"
    );
    for (idx, (rel, path)) in files.iter().enumerate() {
        let raw = fs::read(path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()));
        let mut encoder = GzBuilder::new()
            .mtime(0)
            .write(Vec::new(), Compression::best());
        encoder.write_all(&raw).expect("gzip write");
        let compressed = encoder.finish().expect("gzip finish");
        let gz_path = asset_dir.join(format!("{idx}.gz"));
        fs::write(&gz_path, compressed).expect("write compressed asset");

        let route = format!("/{rel}");
        let mime = web_meta::mime_type(rel);
        writeln!(
            code,
            "    ({route:?}, {mime:?}, include_bytes!(concat!(env!(\"OUT_DIR\"), \"/web_assets/{idx}.gz\"))),"
        )
        .expect("format asset entry");
    }
    code.push_str("];\n");
    fs::write(&generated, code).expect("write web_assets.rs");
}

fn resolve_dist() -> PathBuf {
    if let Some(custom) = env::var_os("SEED_SEEKER_WEB_DIST").filter(|v| !v.is_empty()) {
        return PathBuf::from(custom);
    }
    PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"))
        .join("../../web/dist")
}

fn walk_dist(root: &Path, dir: &Path, out: &mut Vec<(String, PathBuf)>) {
    let mut entries: Vec<_> = fs::read_dir(dir)
        .unwrap_or_else(|e| panic!("read_dir {}: {e}", dir.display()))
        .map(|entry| entry.expect("dir entry"))
        .collect();
    entries.sort_by_key(fs::DirEntry::file_name);

    for entry in entries {
        let path = entry.path();
        let rel = path
            .strip_prefix(root)
            .expect("strip prefix")
            .components()
            .map(|c| c.as_os_str().to_string_lossy())
            .collect::<Vec<_>>()
            .join("/");
        if rel == "altstore" || rel.starts_with("altstore/") || rel == "altstore.json" {
            continue;
        }
        println!("cargo:rerun-if-changed={}", path.display());
        let file_type = entry.file_type().expect("file type");
        if file_type.is_dir() {
            walk_dist(root, &path, out);
        } else if file_type.is_file() && !is_excluded(&rel) {
            out.push((rel, path));
        }
    }
}

fn is_excluded(rel: &str) -> bool {
    let is_wasm = Path::new(rel)
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("wasm"));
    rel == "_headers"
        || (is_wasm
            && (rel.starts_with("assets/seedfinder_bg-")
                || rel.starts_with("assets/seedfinder_gpu_bg-")))
}
