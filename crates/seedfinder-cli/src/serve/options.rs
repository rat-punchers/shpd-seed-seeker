use shpd_seedfinder_session::gpu;
use std::net::{IpAddr, Ipv4Addr};
use std::num::NonZeroUsize;
use std::path::PathBuf;

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct Options {
    pub(super) interactive: Option<bool>,
    pub(super) host: Option<IpAddr>,
    pub(super) port: Option<u16>,
    pub(super) workers: Option<NonZeroUsize>,
    pub(super) gpu: gpu::GpuMode,
    pub(super) cluster: Cluster,
    pub(super) web_dir: Option<PathBuf>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Cluster {
    Auto,
    Off,
    Port(u16),
}

pub(crate) fn parse(args: &[String]) -> Result<Options, String> {
    let mut options = Options {
        interactive: None,
        host: None,
        port: None,
        workers: None,
        gpu: gpu::GpuMode::Auto,
        cluster: Cluster::Auto,
        web_dir: None,
    };
    let mut args = args.iter().peekable();
    let mut seen = std::collections::HashSet::new();
    while let Some(flag) = args.next() {
        let key = match flag.as_str() {
            "-i" | "--non-interactive" => "--interactive",
            "--lan" | "--local" => "--host",
            "--no-cluster" => "--cluster",
            key => key,
        };
        if !seen.insert(key) {
            return Err(format!("Repeated or conflicting serve option {flag}"));
        }
        if flag == "--cluster" {
            options.cluster = Cluster::Port(if args.peek().is_some_and(|v| !v.starts_with('-')) {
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
            "-i" | "--interactive" => options.interactive = Some(true),
            "--non-interactive" => options.interactive = Some(false),
            "--local" => options.host = Some(Ipv4Addr::LOCALHOST.into()),
            "--no-cluster" => options.cluster = Cluster::Off,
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
    if options.host.is_some() && options.cluster == Cluster::Auto {
        options.cluster = Cluster::Off;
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
    fn automatic_by_default_and_explicit_binds_stay_scoped() {
        let auto = options(&[]).unwrap();
        assert_eq!(auto.host, None);
        assert_eq!(auto.interactive, None);
        assert_eq!(auto.web_dir, None);
        assert_eq!(options(&["-i"]).unwrap().interactive, Some(true));
        assert_eq!(
            options(&["--non-interactive"]).unwrap().interactive,
            Some(false)
        );
        assert!(options(&["-i", "--non-interactive"]).is_err());
        assert_eq!(auto.cluster, Cluster::Auto);
        let local = options(&["--local"]).unwrap();
        assert!(local.host.unwrap().is_loopback());
        assert_eq!(local.cluster, Cluster::Off);
        assert_eq!(
            options(&["--host", "10.0.0.1"]).unwrap().cluster,
            Cluster::Off
        );
        assert_eq!(options(&["--no-cluster"]).unwrap().cluster, Cluster::Off);
        let cluster = options(&["--cluster", "--workers", "2"]).unwrap();
        assert_eq!(cluster.cluster, Cluster::Port(46003));
        assert_eq!(
            options(&["--local", "--cluster", "46005"]).unwrap().cluster,
            Cluster::Port(46005)
        );
        assert_eq!(
            options(&["--web-dir", "/tmp/dist"]).unwrap().web_dir,
            Some(PathBuf::from("/tmp/dist"))
        );
        assert!(options(&["--web-dir"]).is_err());
        assert!(options(&["--lan"]).unwrap().host.unwrap().is_unspecified());
        assert!(options(&["--local", "--lan"]).is_err());
        assert!(options(&["--no-cluster", "--cluster"]).is_err());
        assert!(options(&["--lan", "--host", "127.0.0.1"]).is_err());
        assert!(options(&["--workers", "0"]).is_err());
        assert!(options(&["--cluster", "65536"]).is_err());
    }
}
