use shpd_seedfinder_session::gpu;
use std::net::{IpAddr, Ipv4Addr};
use std::num::NonZeroUsize;

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct Options {
    pub(super) host: IpAddr,
    pub(super) port: u16,
    pub(super) workers: Option<NonZeroUsize>,
    pub(super) gpu: gpu::GpuMode,
    pub(super) cluster: Option<u16>,
}

pub(crate) fn parse(args: &[String]) -> Result<Options, String> {
    let mut options = Options {
        host: Ipv4Addr::LOCALHOST.into(),
        port: 46004,
        workers: None,
        gpu: gpu::GpuMode::Auto,
        cluster: None,
    };
    let mut args = args.iter().peekable();
    let mut seen = std::collections::HashSet::new();
    while let Some(flag) = args.next() {
        let key = if flag == "--lan" {
            "--host"
        } else {
            flag.as_str()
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
            "--lan" => options.host = Ipv4Addr::UNSPECIFIED.into(),
            "--host" => options.host = value()?.parse().map_err(|_| "expected an IP address")?,
            "--port" => options.port = value()?.parse().map_err(|_| "expected port 0–65535")?,
            "--workers" => options.workers = Some(crate::parse_worker_count(value()?)?),
            "--no-gpu" => options.gpu = gpu::GpuMode::Off,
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
    fn default_is_private_and_cluster_binding_is_independent() {
        let local = options(&[]).unwrap();
        assert!(local.host.is_loopback());
        assert_eq!(local.cluster, None);
        let cluster = options(&["--cluster", "--workers", "2"]).unwrap();
        assert_eq!(cluster.cluster, Some(46003));
        assert!(cluster.host.is_loopback());
        assert_eq!(
            options(&["--cluster", "46005"]).unwrap().cluster,
            Some(46005)
        );
        assert!(options(&["--lan"]).unwrap().host.is_unspecified());
        assert!(options(&["--lan", "--host", "127.0.0.1"]).is_err());
        assert!(options(&["--workers", "0"]).is_err());
        assert!(options(&["--cluster", "65536"]).is_err());
    }
}
