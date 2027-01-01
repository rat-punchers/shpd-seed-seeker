//! One shared native search per host. Browsers are replaceable views of the job.
mod assets;
mod banner;
mod community;
mod engine;
mod guild_opts;
mod host;
mod job;
mod job_request;
mod network;
mod options;
pub(super) use options::{Options, parse};
mod relay;
mod web_meta;

use crate::picker::{self, Choice};
use std::io::Write as _;
use std::num::NonZeroUsize;
use std::sync::Arc;
use std::time::Duration;

use axum::body::Body;
use axum::extract::{DefaultBodyLimit, Path, State};
use axum::http::{HeaderMap, StatusCode, Uri, header};
use axum::response::{IntoResponse as _, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde_json::{Value, json};
use shpd_seedfinder_core::results_export;
use shpd_seedfinder_session::{available_workers, gpu};

use host::Host;

async fn api(
    State(host): State<Arc<Host>>,
    Path(action): Path<String>,
    headers: HeaderMap,
    input: String,
) -> Result<Json<Value>, (StatusCode, String)> {
    if !host.authorized(&headers) {
        return Err((
            StatusCode::UNAUTHORIZED,
            "Open the private link printed by seed-seeker.".into(),
        ));
    }
    tokio::task::spawn_blocking(move || host.dispatch(&action, &input))
        .await
        .map_err(|_| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                "Native request failed".into(),
            )
        })?
        .map(Json)
        .map_err(|error| (StatusCode::BAD_REQUEST, error))
}

async fn level_map_asset(
    State(host): State<Arc<Host>>,
    Path(id): Path<String>,
    headers: HeaderMap,
) -> Response {
    if !host.authorized(&headers) {
        return (
            StatusCode::UNAUTHORIZED,
            "Open the private link printed by seed-seeker.",
        )
            .into_response();
    }
    let Some(png) = engine::level_map_asset(&id) else {
        return (StatusCode::NOT_FOUND, "unknown level map asset").into_response();
    };
    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, "image/png")
        .header(header::CACHE_CONTROL, "public, max-age=31536000, immutable")
        .header(header::X_CONTENT_TYPE_OPTIONS, "nosniff")
        .body(Body::from(png))
        .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response())
}

async fn static_asset(State(host): State<Arc<Host>>, uri: Uri, headers: HeaderMap) -> Response {
    host.assets().serve(uri.path(), &headers)
}

fn routes(host: Arc<Host>) -> Router {
    Router::new()
        .route("/api/level-map-asset/{id}", get(level_map_asset))
        .route("/api/{action}", post(api))
        .route("/", get(static_asset))
        .fallback(get(static_asset))
        .layer(DefaultBodyLimit::max(results_export::MAX_FILE_BYTES))
        .with_state(host)
}

pub(super) fn run(mut options: Options) -> Result<(), String> {
    let guided = options.interactive.unwrap_or_else(picker::terminal);
    let choice = if guided {
        picker::pick(true, options.cluster != options::Cluster::Off)?
    } else {
        Choice::Serve
    };
    if choice == Choice::Cancel {
        return Ok(());
    }
    if choice == Choice::Solo {
        options.cluster = options::Cluster::Off;
    }
    tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .max_blocking_threads(16)
        .enable_all()
        .build()
        .map_err(|e| e.to_string())?
        .block_on(listen(options, choice, guided))
        .map_err(|e| e.to_string())
}

async fn listen(options: Options, choice: Choice, guided: bool) -> std::io::Result<()> {
    let (listeners, endpoints) = network::bind(options.host, options.port, guided).await?;
    let mut bytes = [0; 16];
    getrandom::fill(&mut bytes).map_err(|e| std::io::Error::other(e.to_string()))?;
    let token = u128::from_le_bytes(bytes);
    let available = NonZeroUsize::new(available_workers()).unwrap_or(NonZeroUsize::MIN);
    let workers = options.workers.map_or(available, |n| n.min(available));
    let host = Arc::new(Host::new(
        format!("Bearer {token:032x}"),
        workers,
        options.gpu,
        assets::Assets::new(options.web_dir.clone()),
    ));
    gpu::configure(None, options.gpu);
    let helpers = if let Choice::Help(address) = choice {
        let name = shpd_seedfinder_cluster::hub::default_host_name();
        let data = json!({"address": address, "name": name, "workers": host.workers()});
        host.dispatch("assist", &data.to_string())
            .map_err(std::io::Error::other)?;
        let p = crate::Palette::stderr();
        eprintln!("Connecting as {}…", p.paint(p.title, name));
        tokio::spawn(banner::helper_status());
        None
    } else {
        match options.cluster {
            options::Cluster::Auto if endpoints.len() > 1 => {
                let port = shpd_seedfinder_cluster::hub::DEFAULT_PORT;
                match start_cluster(&host, port) {
                    Ok(origin) => origin,
                    Err(error) => {
                        crate::terminal::warn(format_args!("Starting without helpers. {error}"));
                        None
                    }
                }
            }
            options::Cluster::Port(port) => start_cluster(&host, port)?,
            options::Cluster::Auto | options::Cluster::Off => None,
        }
    };
    let banner = banner::render(
        &options,
        host.workers(),
        helpers.as_deref(),
        &endpoints,
        token,
        crate::Palette::stderr(),
    );
    let _ = std::io::stderr().write_all(format!("{banner}\n").as_bytes());
    let app = routes(Arc::clone(&host));
    // Keep draining bounded native result queues even with no browser connected.
    tokio::spawn(async move {
        loop {
            tokio::time::sleep(Duration::from_millis(250)).await;
            let host = Arc::clone(&host);
            let _ = tokio::task::spawn_blocking(move || host.tick()).await;
        }
    });
    let mut servers = tokio::task::JoinSet::new();
    for listener in listeners {
        let app = app.clone();
        servers.spawn(async move { axum::serve(listener, app).await });
    }
    servers.join_next().await.expect("at least one listener")?
}

fn start_cluster(host: &Host, port: u16) -> std::io::Result<Option<String>> {
    let address = json!({"host": "0.0.0.0", "port": port});
    let view = host.dispatch("host", &address.to_string()).map_err(|e| {
        std::io::Error::other(format!(
            "{e} Cluster port {port}. Try --cluster 0 to pick a free port."
        ))
    })?;
    Ok(view["stats"]["origin"].as_str().map(str::to_owned))
}
