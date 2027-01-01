//! One shared native search per host. Browsers are replaceable views of the job.
mod community;
mod job;
mod options;
pub(super) use options::{Options, parse};
mod relay;

use std::num::NonZeroUsize;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::extract::{DefaultBodyLimit, Path, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::Html;
use axum::routing::{get, post};
use axum::{Json, Router};
use serde_json::{Value, json};
use shpd_seedfinder_core::{catalog::ITEMS, json_query};
use shpd_seedfinder_session::{available_workers, gpu};

struct Host {
    authorization: String,
    workers: NonZeroUsize,
    job: Mutex<Option<job::Job>>,
    role: Mutex<community::Role>,
}

impl Host {
    fn dispatch(&self, action: &str, input: &str) -> Result<Value, String> {
        if action == "info" {
            return Ok(json!({
                "workers": self.workers, "arch": std::env::consts::ARCH,
                "os": std::env::consts::OS, "game": super::SHPD_VERSION,
                "items": ITEMS.iter().map(|i| (i.stable_id, i.display_name)).collect::<Vec<_>>(),
            }));
        }
        if action == "discover" {
            return Ok(json!(shpd_seedfinder_cluster::discover()));
        }
        if action == "lobby" {
            return relay::lobby();
        }
        let mut slot = self.job.lock().map_err(|_| "search unavailable")?;
        let mut role = self.role.lock().map_err(|_| "Community unavailable.")?;
        if action == "community" {
            return role.snapshot();
        }
        if action == "configure" {
            return role.configure(input);
        }
        if matches!(
            action,
            "assist" | "host" | "control" | "public" | "invite" | "join" | "leave" | "volunteer"
        ) {
            if slot.as_ref().is_some_and(job::Job::running) {
                return Err("Stop the search before switching rooms.".into());
            }
            return role.change(action, input, self.workers.get());
        }
        if matches!(
            action,
            "start-cluster" | "start" | "start-invite" | "start-public"
        ) {
            if slot.as_ref().is_some_and(job::Job::running) {
                return Err("Stop the current search first.".into());
            }
            let query = json_query::decode(input)?;
            let run = role.prepare(action)?;
            let job = job::Job::start(query, self.workers)?;
            role.started(run);
            let snapshot = job.snapshot();
            *slot = Some(job);
            return Ok(snapshot);
        }
        drop(role);
        if action == "scout" {
            let seed = super::scout::parse_seed(Some(input.trim()), false)?;
            let query = slot.as_ref().map(|job| job.query.clone());
            drop(slot);
            return super::scout::report(seed, query.as_ref()).map(Value::String);
        }
        let Some(job) = slot.as_mut() else {
            return Ok(Value::Null);
        };
        match action {
            "stop" => job.stop(),
            "export" => return Ok(Value::String(job.export())),
            "status" => (),
            _ => return Err("unknown action".into()),
        }
        Ok(job.snapshot())
    }
}

async fn api(
    State(host): State<Arc<Host>>,
    Path(action): Path<String>,
    headers: HeaderMap,
    input: String,
) -> Result<Json<Value>, (StatusCode, String)> {
    if headers
        .get(header::AUTHORIZATION)
        .is_none_or(|h| h != &host.authorization)
    {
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

async fn index() -> impl axum::response::IntoResponse {
    let policy = "default-src 'self'; frame-ancestors 'none'; base-uri 'none'; form-action 'none'";
    (
        [
            (header::CONTENT_SECURITY_POLICY, policy),
            (header::REFERRER_POLICY, "no-referrer"),
        ],
        Html(include_str!("serve/index.html")),
    )
}

fn routes(host: Arc<Host>) -> Router {
    Router::new()
        .route("/", get(index))
        .route(
            "/app.js",
            get(|| async {
                (
                    [(header::CONTENT_TYPE, "text/javascript")],
                    include_str!("serve/app.js"),
                )
            }),
        )
        .route(
            "/style.css",
            get(|| async {
                (
                    [(header::CONTENT_TYPE, "text/css")],
                    include_str!("serve/style.css"),
                )
            }),
        )
        .route(
            "/community.js",
            get(|| async {
                (
                    [(header::CONTENT_TYPE, "text/javascript")],
                    include_str!("serve/community.js"),
                )
            }),
        )
        .route("/api/{action}", post(api))
        .layer(DefaultBodyLimit::max(json_query::MAX_QUERY_JSON_BYTES))
        .with_state(host)
}

pub(super) fn run(options: Options) -> Result<(), String> {
    tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .max_blocking_threads(4)
        .enable_all()
        .build()
        .map_err(|e| e.to_string())?
        .block_on(listen(options))
        .map_err(|e| e.to_string())
}

async fn listen(options: Options) -> std::io::Result<()> {
    let listener = tokio::net::TcpListener::bind((options.host, options.port)).await?;
    let address = listener.local_addr()?;
    let mut bytes = [0; 16];
    getrandom::fill(&mut bytes).map_err(|e| std::io::Error::other(e.to_string()))?;
    let token = u128::from_le_bytes(bytes);
    let workers = NonZeroUsize::new(available_workers()).unwrap_or(NonZeroUsize::MIN);
    let host = Arc::new(Host {
        authorization: format!("Bearer {token:032x}"),
        workers: options.workers.map_or(workers, |n| n.min(workers)),
        job: Mutex::new(None),
        role: Mutex::default(),
    });
    gpu::configure(None, options.gpu);
    if let Some(port) = options.cluster {
        let address = json!({"host":"0.0.0.0","port":port});
        let view = host.dispatch("host", &address.to_string()).map_err(|e| {
            std::io::Error::other(format!(
                "{e} Cluster port {port}. Try --cluster 0 to pick a free port."
            ))
        })?;
        eprintln!(
            "LAN and Tailnet helpers: {}",
            view["stats"]["origin"].as_str().unwrap_or_default()
        );
    }
    if !options.host.is_loopback() {
        eprintln!(
            "Plain HTTP. Use only on a trusted network. Anyone with the link can control this host."
        );
    }
    let destination = display_address(address);
    eprintln!(
        "Seed Seeker · {} native workers · GPU {:?} · Ctrl+C to stop\nOpen this private link: http://{destination}/#{token:032x}",
        host.workers, options.gpu
    );
    let app = routes(Arc::clone(&host));
    // Keep draining bounded native result queues even with no browser connected.
    tokio::spawn(async move {
        loop {
            tokio::time::sleep(Duration::from_millis(250)).await;
            let host = Arc::clone(&host);
            let _ = tokio::task::spawn_blocking(move || {
                if let Ok(mut slot) = host.job.lock() {
                    let running = slot.as_ref().is_some_and(job::Job::running);
                    if let Some(job) = slot.as_mut() {
                        job.refresh();
                    }
                    if let Ok(mut role) = host.role.lock() {
                        role.tick(
                            slot.as_ref(),
                            running && !slot.as_ref().is_some_and(job::Job::running),
                        );
                    }
                }
            })
            .await;
        }
    });
    axum::serve(listener, app).await
}

// UDP connect asks the OS for the default route without sending a packet.
fn display_address(mut address: std::net::SocketAddr) -> String {
    if address.ip().is_unspecified() {
        let route = if address.is_ipv4() {
            "192.0.2.1:80"
        } else {
            "[2001:db8::1]:80"
        };
        let local = std::net::UdpSocket::bind((address.ip(), 0)).and_then(|socket| {
            socket.connect(route)?;
            socket.local_addr()
        });
        let Ok(local) = local else {
            return format!("HOST-IP:{}", address.port());
        };
        address.set_ip(local.ip());
    }
    address.to_string()
}
