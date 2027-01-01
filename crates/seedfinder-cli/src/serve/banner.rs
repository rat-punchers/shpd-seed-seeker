use std::fmt::Write as _;
use std::num::NonZeroUsize;

use super::{
    Options, gpu,
    network::{Endpoint, display_address},
};
use crate::Palette;

pub(super) fn render(
    options: &Options,
    workers: NonZeroUsize,
    helpers: Option<&str>,
    endpoints: &[Endpoint],
    token: u128,
    palette: Palette,
) -> String {
    let Palette {
        title,
        label,
        value,
        shattered,
        reset,
        ..
    } = palette;
    let version = env!("CARGO_PKG_VERSION");
    let arch = std::env::consts::ARCH;
    let os = match std::env::consts::OS {
        "macos" => "macOS",
        "linux" => "Linux",
        "windows" => "Windows",
        other => other,
    };
    let plural = if workers.get() == 1 { "" } else { "s" };
    // Keep GPU initialization lazy. Auto is a preference, not a probe result.
    let mode = match options.gpu {
        gpu::GpuMode::Off => "Off",
        gpu::GpuMode::Auto if cfg!(feature = "gpu") => "Auto",
        gpu::GpuMode::Auto => "Unavailable in this build",
    };
    let mut text = format!(
        "\n{title}Seed Seeker v{version}{reset}  {shattered}● Online{reset}\n\n  \
         {label}Engine{reset}    {value}{os} {arch} · {workers} native worker{plural}{reset}\n  \
         {label}GPU{reset}       {value}{mode}{reset}\n"
    );
    if let Some(origin) = helpers {
        let address = origin.strip_prefix("http://").unwrap_or(origin);
        let port = address.split_once(':').map_or("80", |(_, port)| port);
        let addresses = if options.host.is_none() && endpoints.len() > 1 {
            endpoints
                .iter()
                .filter(|e| !e.address.ip().is_loopback())
                .map(|e| format!("{} {}:{port}", e.label, e.address.ip()))
                .collect::<Vec<_>>()
                .join(" · ")
        } else {
            address.to_owned()
        };
        writeln!(text, "  {label}Helpers{reset}   {value}{addresses}{reset}").unwrap();
    }
    writeln!(text, "\n  {title}Private control center{reset}").unwrap();
    for endpoint in endpoints {
        let name = endpoint.label;
        let address = display_address(endpoint.address);
        writeln!(
            text,
            "  {label}{name:<10}{reset}{shattered}http://{address}/#{token:032x}{reset}"
        )
        .unwrap();
    }
    if endpoints.iter().any(|e| !e.address.ip().is_loopback()) {
        if options.host.is_none() {
            writeln!(
                text,
                "  Open LAN on the same network or Tailnet over Tailscale."
            )
            .unwrap();
        }
        writeln!(
            text,
            "  {label}Plain HTTP. Use only on a trusted network.{reset}"
        )
        .unwrap();
    }
    write!(
        text,
        "  Anyone with a private link can control the host.\n\n  {label}Ctrl+C{reset} to stop"
    )
    .unwrap();
    text
}

// Only the initial terminal-selected helper reports transitions here.
// Subsequent role changes are managed in the browser.
pub(super) async fn helper_status() {
    let Palette {
        shattered, reset, ..
    } = Palette::stderr();
    let mut previous = "connecting";
    loop {
        tokio::time::sleep(std::time::Duration::from_millis(300)).await;
        let snapshot = shpd_seedfinder_cluster::status();
        if snapshot.state == previous {
            continue;
        }
        previous = snapshot.state;
        match snapshot.state {
            "idle" => return,
            "ready" => {
                eprintln!(
                    "{shattered}● Ready to help{reset} · Start a search on the other device."
                );
            }
            "searching" => {
                eprintln!("{shattered}● Helping{reset} · Watch results on the other device.");
            }
            "error" => {
                crate::terminal::warn(format_args!(
                    "Could not help. {} Open the private link to try again.",
                    snapshot.error.as_deref().unwrap_or_default()
                ));
                return;
            }
            state => eprintln!("Helper · {}", Palette::stderr().state(state)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn terminal_and_log_output_have_the_same_copyable_link() {
        let options = super::super::parse(&["--lan".into(), "--no-gpu".into()]).unwrap();
        let link = "http://192.168.1.2:46004/#00000000000000000000000000000001";
        let render = |color| {
            super::render(
                &options,
                NonZeroUsize::MIN,
                Some("http://192.168.1.2:46003"),
                &[Endpoint {
                    label: "LAN",
                    address: "192.168.1.2:46004".parse().unwrap(),
                }],
                1,
                Palette::new(color),
            )
        };
        let plain = render(false);
        assert!(!plain.contains('\x1b'));
        assert!(plain.contains("1 native worker\n"));
        assert!(plain.contains("Plain HTTP"));
        assert!(plain.contains("192.168.1.2:46003"));
        assert_eq!(
            plain
                .lines()
                .find(|s| s.contains("http://"))
                .unwrap()
                .split_whitespace()
                .last()
                .unwrap(),
            link
        );
        let styled = render(true);
        assert!(styled.contains("\x1b[1;38;2;255;255;68mSeed Seeker"));
        assert!(styled.contains(&format!("\x1b[38;2;51;187;51m{link}\x1b[0m")));
        assert!(styled.contains("\x1b[1mCtrl+C\x1b[0m"));
    }
}
