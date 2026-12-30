//! Argument parsing for `--cluster-controller`.

use std::path::PathBuf;

use shpd_seedfinder_cluster::hub::DEFAULT_PORT;
use shpd_seedfinder_core::search::SearchOptions;
use shpd_seedfinder_core::seed::TOTAL_SEEDS;

use crate::{parse_flag, parse_worker_count};

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct Options {
    pub(super) items: PathBuf,
    pub(super) workers: usize,
    pub(super) seeds: u64,
    pub(super) remote_only: bool,
    pub(super) host: Option<String>,
    pub(super) port: u16,
}

pub(crate) fn parse(arguments: &[String]) -> Result<Options, String> {
    let mut args = arguments.iter().map(String::as_str);
    let mut controller = false;
    let mut items = None;
    let mut workers = None;
    let mut seeds = None;
    let mut remote_only = false;
    let mut host = None;
    let mut port = None;
    while let Some(arg) = args.next() {
        match arg {
            "--cluster-controller" => parse_flag(&mut controller, arg)?,
            "--remote-only" => parse_flag(&mut remote_only, arg)?,
            "--items" | "-i" if items.is_none() => {
                let path = args
                    .next()
                    .filter(|s| !s.is_empty() && !s.starts_with('-'))
                    .ok_or("--items requires a JSON file path")?;
                items = Some(PathBuf::from(path));
            }
            "--workers" if workers.is_none() => {
                workers = Some(parse_worker_count(args.next().unwrap_or_default())?);
            }
            "--seeds" if seeds.is_none() => {
                seeds = Some(
                    args.next()
                        .filter(|s| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()))
                        .and_then(|s| s.parse().ok())
                        .filter(|n| (1..=TOTAL_SEEDS).contains(n))
                        .ok_or_else(|| format!("--seeds must be between 1 and {TOTAL_SEEDS}"))?,
                );
            }
            "--host" if host.is_none() => {
                let value = args
                    .next()
                    .map(str::trim)
                    .filter(|s| !s.is_empty() && !s.starts_with('-'))
                    .ok_or("--host requires an IPv4 address")?;
                host = Some(value.to_owned());
            }
            "--port" if port.is_none() => {
                port = Some(
                    args.next()
                        .filter(|s| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()))
                        .and_then(|s| s.parse::<u16>().ok())
                        .ok_or("--port must be an integer between 0 and 65535")?,
                );
            }
            _ => {
                return Err(
                    "--cluster-controller accepts --items, --workers, --seeds, --remote-only, --host and --port once each"
                        .to_owned(),
                );
            }
        }
    }
    if port.is_some() && host.is_none() {
        return Err("--port requires --host".to_owned());
    }
    Ok(Options {
        items: items.ok_or("--cluster-controller requires --items FILE")?,
        workers: workers
            .unwrap_or_else(SearchOptions::available_parallelism)
            .get(),
        seeds: seeds.unwrap_or(TOTAL_SEEDS),
        remote_only,
        host,
        port: port.unwrap_or(DEFAULT_PORT),
    })
}

#[cfg(test)]
mod tests {
    use super::{DEFAULT_PORT, Options, SearchOptions, TOTAL_SEEDS};
    use crate::{Command, help, parse_args};

    fn parse(args: &[&str]) -> Result<Command, String> {
        parse_args(args.iter().copied().map(str::to_owned))
    }

    #[test]
    fn controller_is_a_distinct_search_mode() {
        let base = ["--cluster-controller", "--items", "q.json"];
        let workers = SearchOptions::available_parallelism().get();
        assert_eq!(
            parse(&base),
            Ok(Command::ClusterController(Options {
                items: "q.json".into(),
                workers,
                seeds: TOTAL_SEEDS,
                remote_only: false,
                host: None,
                port: DEFAULT_PORT,
            }))
        );
        assert_eq!(
            parse(&[
                "--seeds",
                "8",
                "-i",
                "q.json",
                "--remote-only",
                "--cluster-controller",
                "--workers",
                "2",
            ]),
            Ok(Command::ClusterController(Options {
                items: "q.json".into(),
                workers: 2,
                seeds: 8,
                remote_only: true,
                host: None,
                port: DEFAULT_PORT,
            }))
        );
        assert!(help().contains("--cluster-controller --items FILE"));
        assert!(
            help().contains("--cluster-controller --host <IPv4> [--port <PORT>] --items <FILE>")
        );
        for extra in [
            &["--cluster-worker"][..],
            &["--cluster-controller"],
            &["--name", "Desk"],
            &["--benchmark"],
            &["--scout", "AAA-AAA-AAA"],
            &["--gpu"],
            &["--no-gpu"],
            &["--daily"],
            &["--random-start"],
            &["--json"],
            &["-o", "out"],
            &["-i", "q"],
            &["--workers", "0"],
            &["--workers", "1", "--workers", "2"],
            &["--workers"],
            &["--seeds", "0"],
            &["--seeds", "+8"],
            &["--seeds", &(TOTAL_SEEDS + 1).to_string()],
            &["--seeds", "1", "--seeds", "1"],
            &["--seeds"],
            &["--remote-only", "--remote-only"],
        ] {
            assert!(parse(&[&base[..], extra].concat()).is_err(), "{extra:?}");
        }
        for args in [
            &["--cluster-controller"][..],
            &["--cluster-controller", "-i", "--remote-only"],
            &["--items", "q", "--remote-only"],
            &["--items", "q", "--seeds", "2"],
        ] {
            assert!(parse(args).is_err(), "{args:?}");
        }
    }

    #[test]
    fn hosted_controller_options_validate_host_and_port() {
        let base = ["--cluster-controller", "--items", "q.json"];
        let workers = SearchOptions::available_parallelism().get();
        assert_eq!(
            parse(&[
                "--cluster-controller",
                "--host",
                "127.0.0.1",
                "-i",
                "q.json"
            ]),
            Ok(Command::ClusterController(Options {
                items: "q.json".into(),
                workers,
                seeds: TOTAL_SEEDS,
                remote_only: false,
                host: Some("127.0.0.1".to_owned()),
                port: DEFAULT_PORT,
            }))
        );
        assert_eq!(
            parse(&[
                "--cluster-controller",
                "--port",
                "0",
                "--host",
                "127.0.0.1",
                "--remote-only",
                "--seeds",
                "64",
                "--items",
                "q.json",
            ]),
            Ok(Command::ClusterController(Options {
                items: "q.json".into(),
                workers,
                seeds: 64,
                remote_only: true,
                host: Some("127.0.0.1".to_owned()),
                port: 0,
            }))
        );
        assert_eq!(
            parse(&["--cluster-controller", "-i", "q.json", "--port", "46003"]),
            Err("--port requires --host".to_owned())
        );
        for extra in [
            &["--port", "46003"][..],
            &["--host"],
            &["--host", ""],
            &["--host", "--remote-only"],
            &["--host", "127.0.0.1", "--host", "127.0.0.1"],
            &["--host", "127.0.0.1", "--port"],
            &["--host", "127.0.0.1", "--port", "+46003"],
            &["--host", "127.0.0.1", "--port", "-1"],
            &["--host", "127.0.0.1", "--port", "70000"],
            &["--host", "127.0.0.1", "--port", "1", "--port", "2"],
        ] {
            assert!(parse(&[&base[..], extra].concat()).is_err(), "{extra:?}");
        }
        for args in [
            &["--items", "q", "--host", "127.0.0.1"][..],
            &["--items", "q", "--port", "46003"],
        ] {
            assert!(parse(args).is_err(), "{args:?}");
        }
    }

    #[test]
    fn misplaced_controller_links_are_never_quoted() {
        let link = "http://127.0.0.1/#host=private";
        for args in [
            &[link][..],
            &["--cluster-worker", "--name", link],
            &["--cluster-controller=private"],
            &["--cluster-controller", "--items", link],
            &["--cluster-controller", "--seeds", link],
            &["--cluster-controller", "--host", link],
        ] {
            assert!(!parse(args).unwrap_err().contains("private"));
        }
    }
}
