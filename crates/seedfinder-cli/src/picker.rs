//! The terminal menu never joins a discovered host without confirmation.
use std::fmt;
use std::io::{self, IsTerminal as _};

use crate::Palette;
use dialoguer::{Input, Select, theme::Theme};
use shpd_seedfinder_cluster as cluster;

struct Menu(Palette);

impl Theme for Menu {
    fn format_select_prompt_item(
        &self,
        f: &mut dyn fmt::Write,
        text: &str,
        active: bool,
    ) -> fmt::Result {
        let Palette {
            title,
            shattered,
            reset,
            ..
        } = self.0;
        if active {
            write!(f, "{shattered}  ➜ {title}{text}{reset}")
        } else {
            write!(f, "    {text}")
        }
    }
}

/// A label and the address to join for each compatible host.
fn choices(hosts: Vec<cluster::DiscoveredHost>) -> Vec<(String, String)> {
    let mut entries = Vec::new();
    for host in hosts.into_iter().filter(|h| h.compatible) {
        let name = cluster::pool::sanitize_remote_text(&host.name, 40);
        let address = host.origin.trim_start_matches("http://");
        let via = if host.source == "tailnet" {
            "Tailnet"
        } else {
            "LAN"
        };
        entries.push((format!("Help {name} · {via} · {address}"), host.origin));
    }
    entries
}

fn other_devices() -> Vec<cluster::DiscoveredHost> {
    let local = if_addrs::get_if_addrs().unwrap_or_default();
    let mut hosts = cluster::discover();
    hosts.retain(|host| {
        let Some(address) = host.origin.strip_prefix("http://") else {
            return false;
        };
        let Ok(ip) = address
            .split(':')
            .next()
            .unwrap_or_default()
            .parse::<std::net::Ipv4Addr>()
        else {
            return false;
        };
        !ip.is_loopback() && !local.iter().any(|interface| interface.ip() == ip)
    });
    hosts
}

pub(super) fn terminal() -> bool {
    io::stdin().is_terminal() && io::stderr().is_terminal()
}

/// Ask which host to help. `None` means the user cancelled.
pub(super) fn pick() -> Result<Option<String>, String> {
    if !terminal() {
        return Err("--interactive needs a terminal. For SSH use ssh -t.".into());
    }
    let theme = Menu(Palette::stderr());
    let Palette {
        title,
        accent,
        label,
        shattered,
        reset,
        ..
    } = theme.0;
    let name = cluster::hub::default_host_name();
    eprintln!("\n{title}Seed Seeker · {name}{reset}");
    eprintln!(
        "To help another device, choose {shattered}Start hosting{reset} on it, then select it below.\n"
    );
    loop {
        eprintln!("Looking for hosts on {accent}LAN{reset} and {accent}Tailnet{reset}…");
        let mut entries = choices(other_devices());
        if entries.is_empty() {
            crate::terminal::warn(
                "No compatible hosts found. Choose Start hosting on your other device, then refresh.",
            );
        }
        let menu = entries
            .iter()
            .map(|(label, _)| label.as_str())
            .chain(["Help by entering a host address", "Refresh list"]);
        let selected = Select::with_theme(&theme)
            // Select hides the cursor, and Ctrl+C ends the process before it can
            // restore it. Show it again so the shell never inherits it hidden.
            .with_prompt(format!(
                "\x1b[?25h{title}↑/↓{reset} move · {title}Enter{reset} select · {label}Esc{reset} cancel"
            ))
            .items(menu)
            .default(0)
            .max_length(10)
            .report(false)
            .interact_opt()
            .map_err(|e| e.to_string())?;
        let Some(index) = selected else {
            return Ok(None);
        };
        if index < entries.len() {
            return Ok(Some(entries.swap_remove(index).1));
        }
        if index == entries.len() {
            let address: String = Input::new()
                .with_prompt(format!("{title}Host address{reset} (IP:port)"))
                .allow_empty(true)
                .interact_text()
                .map_err(|e| e.to_string())?;
            if !address.trim().is_empty() {
                return Ok(Some(address.trim().to_owned()));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn menu_lists_compatible_hosts_and_preserves_the_selected_address() {
        let host = cluster::DiscoveredHost {
            name: "Phone".into(),
            origin: "http://100.64.1.2:46003".into(),
            source: "tailnet".into(),
            compatible: true,
            peers: 0,
        };
        let mut old = host.clone();
        old.compatible = false;
        assert_eq!(
            choices(vec![old, host.clone()]),
            vec![(
                "Help Phone · Tailnet · 100.64.1.2:46003".into(),
                host.origin
            )]
        );
        let mut line = String::new();
        Menu(Palette::new(true))
            .format_select_prompt_item(&mut line, "Phone", true)
            .unwrap();
        assert!(line.contains("➜") && line.contains("\x1b[1;38;2;255;255;68mPhone"));
    }
}
