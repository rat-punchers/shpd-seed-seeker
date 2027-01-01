//! Terminal styling belongs at the output boundary. A file, a pipe and the
//! embedded web client must never inherit a terminal's escape sequences.
use std::fmt::{Display, Write as _};
use std::io::{self, IsTerminal};

#[derive(Clone, Copy, Default)]
pub(super) struct Palette {
    pub title: &'static str,
    pub label: &'static str,
    pub value: &'static str,
    pub shattered: &'static str,
    pub accent: &'static str,
    pub warning: &'static str,
    pub error: &'static str,
    pub reset: &'static str,
}

fn split_help_columns(indented: &str) -> (&str, &str) {
    match indented.find("  ") {
        Some(index) => indented.split_at(index),
        None => (indented, ""),
    }
}

fn supports_color(stream: &impl IsTerminal) -> bool {
    stream.is_terminal()
        && std::env::var_os("NO_COLOR").is_none_or(|value| value.is_empty())
        && !std::env::var("TERM").is_ok_and(|term| term == "dumb")
}

impl Palette {
    pub fn stdout() -> Self {
        Self::new(supports_color(&io::stdout()))
    }

    pub fn stderr() -> Self {
        Self::new(supports_color(&io::stderr()))
    }

    pub fn new(color: bool) -> Self {
        if !color {
            return Self::default();
        }
        Self {
            title: "\x1b[1;38;2;255;255;68m",
            label: "\x1b[1m",
            value: "\x1b[38;2;255;255;255m",
            shattered: "\x1b[38;2;51;187;51m",
            accent: "\x1b[38;2;109;211;255m",
            warning: "\x1b[38;2;255;184;86m",
            error: "\x1b[1;38;2;255;113;113m",
            reset: "\x1b[0m",
        }
    }

    pub fn paint(&self, style: &str, text: impl Display) -> String {
        format!("{style}{text}{}", self.reset)
    }

    pub fn state(&self, state: &str) -> String {
        let style = match state {
            "ready" | "online" | "working" | "searching" | "enabled" | "on" => self.shattered,
            "error" | "failed" => self.error,
            "offline"
            | "disabled"
            | "off"
            | "reconnecting"
            | "scheduled"
            | "waiting for workers" => self.warning,
            _ => self.accent,
        };
        self.paint(style, state)
    }

    pub fn progress(&self, rate: f64, tested: u64) -> String {
        let Self {
            accent,
            value,
            reset,
            ..
        } = *self;
        format!("{accent}{rate:.1} seeds/s{reset} · {value}{tested}{reset} tested")
    }

    pub fn totals(&self, rate: f64, tested: u64, matches: u64) -> String {
        let Self {
            shattered, reset, ..
        } = *self;
        let progress = self.progress(rate, tested);
        format!("{progress} · {shattered}{matches}{reset} matches")
    }

    pub fn version(&self) -> String {
        let Self {
            title,
            shattered,
            value,
            reset,
            ..
        } = *self;
        format!(
            "{title}seed-seeker{reset} {shattered}{}{reset} (Shattered Pixel Dungeon {value}{}{reset})",
            env!("CARGO_PKG_VERSION"),
            crate::SHPD_VERSION
        )
    }

    pub fn help(&self, text: &str) -> String {
        if self.reset.is_empty() {
            return text.to_owned();
        }
        let mut out = String::new();
        for line in text.lines() {
            if let Some(rest) = line.strip_prefix("Seed Seeker") {
                writeln!(out, "{}{rest}", self.paint(self.title, "Seed Seeker")).unwrap();
                continue;
            }
            if line.ends_with(':') {
                writeln!(out, "{}", self.paint(self.title, line)).unwrap();
                continue;
            }
            if let Some(indented) = line.strip_prefix("  ") {
                let (left, right) = split_help_columns(indented);
                out.push_str("  ");
                self.paint_help_tokens(&mut out, left);
                out.push_str(right);
                out.push('\n');
                continue;
            }
            if line.contains("Ctrl+C") {
                writeln!(
                    out,
                    "{}",
                    line.replacen("Ctrl+C", &self.paint(self.title, "Ctrl+C"), 1)
                )
                .unwrap();
                continue;
            }
            writeln!(out, "{line}").unwrap();
        }
        out
    }

    fn paint_help_tokens(&self, out: &mut String, segment: &str) {
        for word in segment.split_inclusive(' ') {
            let token = word.trim_end().trim_matches(['[', ']', ',', '.', '(', ')']);
            let color = match token {
                "seed-seeker" | "serve" | "volunteer" | "update" => self.shattered,
                flag if flag.starts_with('-') => self.accent,
                arg if arg.chars().any(|c| c.is_ascii_uppercase())
                    && !arg.chars().any(|c| c.is_ascii_lowercase()) =>
                {
                    self.label
                }
                _ => {
                    out.push_str(word);
                    continue;
                }
            };
            out.push_str(&word.replacen(token, &self.paint(color, token), 1));
        }
    }

    // Both benchmark and GPU diagnostics are plain key/value reports. Keep
    // their machine-readable formatting independent of presentation.
    pub fn report(&self, text: &str) -> String {
        if self.reset.is_empty() {
            return text.to_owned();
        }
        let mut out = String::new();
        for (index, line) in text.split_inclusive('\n').enumerate() {
            let row = line.trim_end_matches('\n');
            if index == 0 || row.ends_with(':') {
                out.push_str(&self.paint(self.title, row));
            } else if row.starts_with("  ") {
                let style = if row.ends_with("[default]") {
                    self.shattered
                } else {
                    self.value
                };
                out.push_str(&self.paint(style, row));
            } else if let Some((key, value)) = row.split_once(": ") {
                let style = match key.trim() {
                    _ if value.starts_with("none (") || value.starts_with("disabled") => {
                        self.warning
                    }
                    "Throughput" | "Matches" | "Selected" => self.shattered,
                    "Preflight" | "Default batch" | "Workers" => self.accent,
                    _ => self.value,
                };
                write!(
                    out,
                    "{}: {}",
                    self.paint(self.label, key),
                    self.paint(style, value)
                )
                .unwrap();
            } else if !row.is_empty() {
                out.push_str(&self.paint(self.warning, row));
            }
            if line.ends_with('\n') {
                out.push('\n');
            }
        }
        out
    }
}

pub(super) fn error(message: impl Display) {
    let Palette {
        error,
        value,
        reset,
        ..
    } = Palette::stderr();
    eprintln!("{error}seed-seeker:{reset} {value}{message}{reset}");
}

pub(super) fn warn(message: impl Display) {
    let p = Palette::stderr();
    eprintln!("{}", p.paint(p.warning, message));
}

pub(super) fn preflight(summary: impl Display) {
    let Palette {
        label,
        accent,
        reset,
        ..
    } = Palette::stderr();
    eprintln!("{label}GPU preflight:{reset} {accent}{summary}{reset}");
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unstyled(text: &str) -> String {
        let mut plain = text.to_owned();
        while let Some(i) = plain.find("\x1b[") {
            let end = plain[i..].find('m').unwrap();
            plain.replace_range(i..=i + end, "");
        }
        plain
    }

    #[test]
    fn formatting_preserves_help_and_reports_including_final_newlines() {
        let colors = Palette::new(true);
        let plain = Palette::default();
        let help = crate::help();
        assert_eq!(plain.help(help), help);
        let styled = colors.help(help);
        assert!(styled.contains(&colors.paint(colors.accent, "--workers")));
        assert_eq!(unstyled(&styled), help);
        assert_eq!(unstyled(&colors.version()), plain.version());
        for report in [
            "Benchmark\nWorkers: 1\nMatches: 2\nThroughput: 12 seeds/s",
            "GPU diagnostics\nSelected    : Metal\n\nDetected adapters (1):\n  1. GPU [default]\n",
        ] {
            assert_eq!(plain.report(report), report);
            let styled = colors.report(report);
            assert!(styled.contains(colors.shattered));
            assert_eq!(unstyled(&styled), report);
        }
    }

    #[test]
    fn state_and_totals_are_readable_without_color() {
        let colors = Palette::new(true);
        for (phase, style) in [
            ("working", colors.shattered),
            ("standby", colors.accent),
            ("reconnecting", colors.warning),
            ("error", colors.error),
        ] {
            assert_eq!(colors.state(phase), format!("{style}{phase}\x1b[0m"));
            assert_eq!(Palette::default().state(phase), phase);
        }
        let text = colors.totals(10.25, 21, 2);
        assert!(text.contains(&colors.paint(colors.shattered, 2)));
        assert_eq!(unstyled(&text), Palette::default().totals(10.25, 21, 2));
    }
}
