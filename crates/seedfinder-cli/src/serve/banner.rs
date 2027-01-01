use std::fmt::Write as _;
use std::num::NonZeroUsize;

use super::{Options, gpu};
use crate::Palette;

pub(super) fn render(
    options: &Options,
    workers: NonZeroUsize,
    helpers: Option<&str>,
    link: &str,
    color: bool,
) -> String {
    let Palette {
        title,
        label,
        value,
        shattered,
        reset,
    } = Palette::new(color);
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
        writeln!(
            text,
            "  {label}Helpers{reset}   {value}{address}{reset} · LAN + Tailnet"
        )
        .unwrap();
    }
    // Keep the URL intact for terminal link detection and plain-text consumers.
    write!(
        text,
        "\n  {title}Private control center{reset}\n  {shattered}{link}{reset}\n"
    )
    .unwrap();
    if !options.host.is_loopback() {
        writeln!(
            text,
            "  {label}Plain HTTP. Use only on a trusted network.{reset}"
        )
        .unwrap();
    }
    write!(
        text,
        "  Anyone with this link can control the host.\n\n  {label}Ctrl+C{reset} to stop"
    )
    .unwrap();
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn terminal_and_log_output_have_the_same_copyable_link() {
        let options = super::super::parse(&["--lan".into(), "--no-gpu".into()]).unwrap();
        let link = "http://192.168.1.2:46004/#example";
        let render = |color| {
            super::render(
                &options,
                NonZeroUsize::MIN,
                Some("http://192.168.1.2:46003"),
                link,
                color,
            )
        };
        let plain = render(false);
        assert!(!plain.contains('\x1b'));
        assert!(plain.contains("1 native worker\n"));
        assert!(plain.contains("Plain HTTP"));
        assert!(plain.contains("192.168.1.2:46003 · LAN + Tailnet"));
        assert_eq!(
            plain
                .lines()
                .find(|s| s.contains("http://"))
                .unwrap()
                .trim(),
            link
        );
        let styled = render(true);
        assert!(styled.contains("\x1b[1;38;2;255;255;68mSeed Seeker"));
        assert!(styled.contains(&format!("\x1b[38;2;51;187;51m{link}\x1b[0m")));
        assert!(styled.contains("\x1b[1mCtrl+C\x1b[0m"));
    }
}
