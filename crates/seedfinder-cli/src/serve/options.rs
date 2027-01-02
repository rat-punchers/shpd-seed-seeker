use shpd_seedfinder_session::gpu;
use std::net::{IpAddr, Ipv4Addr};
use std::num::NonZeroUsize;
use std::path::PathBuf;

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct Options {
    pub(super) host: Option<IpAddr>,
    pub(super) port: Option<u16>,
    pub(super) workers: Option<NonZeroUsize>,
    pub(super) gpu: gpu::GpuMode,
    /// Port of the LAN and Tailnet helper hub, when `--cluster` asks for one.
    pub(super) cluster: Option<u16>,
    pub(super) web_dir: Option<PathBuf>,
}

const NO_MENU: &str = "serve has no terminal menu. Run seed-seeker serve and choose \
    what to do in the browser. To help another device from the terminal, run \
    seed-seeker --cluster-worker -i";

pub(crate) fn parse(args: &[String]) -> Result<Options, String> {
    let mut options = Options {
        host: None,
        port: None,
        workers: None,
        gpu: gpu::GpuMode::Auto,
        cluster: None,
        web_dir: None,
    };
    let mut args = args.iter().peekable();
    let mut seen = std::collections::HashSet::new();
    while let Some(flag) = args.next() {
        let key = match flag.as_str() {
            "--lan" | "--local" => "--host",
            "--no-cluster" => "--cluster",
            key => key,
        };
        if !seen.insert(key) {
            return Err(format!("Repeated or conflicting serve option {flag}"));
        }
        if flag == "--cluster" {
            options.cluster = Some(if args.peek().is_some_and(|v| !v.starts_with('-')) {
                args.next()
                    .unwrap()
                    .parse()
                    .map_err(|_| "expected cluster port 0–65535")?
            } else {
                shpd_seedfinder_cluster::hub::DEFAULT_PORT
            });
            continue;
        }
        let mut value = || args.next().ok_or_else(|| format!("{flag} needs a value"));
        match flag.as_str() {
            "-i" | "--interactive" => return Err(NO_MENU.into()),
            // Accepted for existing scripts and SSH commands. The hub and the
            // menu these turned off no longer start by default.
            "--non-interactive" | "--no-cluster" => {}
            "--local" => options.host = Some(Ipv4Addr::LOCALHOST.into()),
            "--lan" => options.host = Some(Ipv4Addr::UNSPECIFIED.into()),
            "--host" => {
                options.host = Some(value()?.parse().map_err(|_| "expected an IP address")?);
            }
            "--port" => options.port = Some(value()?.parse().map_err(|_| "expected port 0–65535")?),
            "--workers" => options.workers = Some(crate::parse_worker_count(value()?)?),
            "--no-gpu" => options.gpu = gpu::GpuMode::Off,
            "--web-dir" => options.web_dir = Some(PathBuf::from(value()?)),
            _ => return Err(format!("unknown serve option {flag}")),
        }
    }
    Ok(options)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn options(args: &[&str]) -> Result<Options, String> {
        parse(&args.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>())
    }

    #[test]
    fn starts_in_the_local_role_unless_a_cluster_is_requested() {
        let defaults = options(&[]).unwrap();
        assert_eq!(defaults.host, None);
        assert_eq!(defaults.web_dir, None);
        assert_eq!(defaults.cluster, None);
        for flag in ["--non-interactive", "--no-cluster"] {
            assert_eq!(options(&[flag]).unwrap(), defaults);
        }
        assert_eq!(options(&["--cluster"]).unwrap().cluster, Some(46003));
        let cluster = options(&["--cluster", "--workers", "2"]).unwrap();
        assert_eq!(cluster.cluster, Some(46003));
        let ssh = ["--local", "--cluster", "46005", "--non-interactive"];
        assert_eq!(options(&ssh).unwrap().cluster, Some(46005));
        assert!(options(&["--no-cluster", "--cluster"]).is_err());
        assert!(options(&["--cluster", "65536"]).is_err());
    }

    #[test]
    fn interactive_points_to_the_browser_and_the_worker_picker() {
        for flag in ["-i", "--interactive"] {
            let error = options(&[flag]).unwrap_err();
            assert!(error.contains("browser") && error.contains("--cluster-worker -i"));
        }
    }

    #[test]
    fn explicit_binds_stay_scoped() {
        let local = options(&["--local"]).unwrap();
        assert!(local.host.unwrap().is_loopback());
        assert!(options(&["--lan"]).unwrap().host.unwrap().is_unspecified());
        assert!(options(&["--local", "--lan"]).is_err());
        assert!(options(&["--lan", "--host", "127.0.0.1"]).is_err());
        assert!(options(&["--workers", "0"]).is_err());
        assert!(options(&["--web-dir"]).is_err());
        assert_eq!(
            options(&["--web-dir", "/tmp/dist"]).unwrap().web_dir,
            Some(PathBuf::from("/tmp/dist"))
        );
    }
}
