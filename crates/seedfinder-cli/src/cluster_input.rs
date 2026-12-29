use std::io::{self, BufRead as _, IsTerminal as _, Read as _};
use std::process::{Command, Stdio};
use std::sync::mpsc::{self, Receiver, SyncSender};
use std::thread;

pub(super) enum Event {
    Line(io::Result<String>),
    Stop,
}

#[derive(Clone, Copy)]
pub(super) enum Role {
    Controller,
    Helper,
}

// Allow a CRLF after a maximum-length link. Read one extra byte to detect truncation.
const MAX_LINE_BYTES: usize = 4096 + 2;

pub(super) struct Input {
    pub events: Receiver<Event>,
    sender: SyncSender<Event>,
}

impl Input {
    pub fn read_commands(&self) {
        let sender = self.sender.clone();
        thread::spawn(move || {
            loop {
                let line = read_line();
                if matches!(&line, Ok(line) if line.is_empty()) {
                    let _ = sender.send(Event::Stop);
                    break;
                }
                let failed = line.is_err();
                if sender.send(Event::Line(line)).is_err() || failed {
                    break;
                }
            }
        });
    }
}

pub(super) fn prompt(role: Role) -> Result<Option<(String, Input)>, String> {
    let (sender, events) = mpsc::sync_channel(8);
    let stop = sender.clone();
    ctrlc::set_handler(move || {
        let _ = stop.send(Event::Stop);
    })
    .map_err(|error| format!("could not install shutdown handler: {error}"))?;
    let (label, expected) = match role {
        Role::Controller => ("Private controller link", "controller link"),
        Role::Helper => (
            "Pairing link from Environments",
            "one-time helper link from Environments",
        ),
    };
    let terminal = io::stdin().is_terminal();
    #[cfg(unix)]
    let _echo = if terminal {
        Some(
            HiddenInput::start()
                .map_err(|_| "could not hide input. Pipe the link on stdin instead")?,
        )
    } else {
        None
    };
    if terminal {
        eprint!("{label} (hidden): ");
    }

    // A blocking read may be restarted on Ctrl+C. Keep the terminal guard on
    // the main thread so it is restored even if no line ever arrives.
    let send = sender.clone();
    thread::spawn(move || {
        let _ = send.send(Event::Line(read_link()));
    });
    let event = events.recv();
    if terminal {
        eprintln!();
    }
    match event {
        Ok(Event::Stop) => Ok(None),
        Ok(Event::Line(Ok(line))) if !line.trim().is_empty() && line.len() <= MAX_LINE_BYTES => {
            Ok(Some((line, Input { events, sender })))
        }
        _ => Err(format!("expected a {expected} on stdin")),
    }
}

fn read_link() -> io::Result<String> {
    #[cfg(windows)]
    if io::stdin().is_terminal() {
        return read_console();
    }
    read_line()
}

fn read_line() -> io::Result<String> {
    let mut line = String::new();
    io::stdin()
        .lock()
        .take(MAX_LINE_BYTES as u64 + 1)
        .read_line(&mut line)?;
    if line.len() > MAX_LINE_BYTES {
        return Err(io::Error::other("input line too long"));
    }
    Ok(line)
}

#[cfg(unix)]
struct HiddenInput(String);

#[cfg(unix)]
impl HiddenInput {
    fn start() -> io::Result<Self> {
        let mode = Command::new("stty")
            .arg("-g")
            .stdin(Stdio::inherit())
            .output()?;
        if !mode.status.success() || !Command::new("stty").arg("-echo").status()?.success() {
            return Err(io::Error::other("cannot disable echo"));
        }
        Ok(Self(
            String::from_utf8_lossy(&mode.stdout).trim().to_owned(),
        ))
    }
}

#[cfg(unix)]
impl Drop for HiddenInput {
    fn drop(&mut self) {
        let _ = Command::new("stty").arg(&self.0).status();
    }
}

#[cfg(windows)]
fn read_console() -> io::Result<String> {
    // ReadKey(true) suppresses echo. Only a fixed script is passed in argv.
    let output = Command::new("powershell.exe")
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            r"
            $line = ''
            do {
                $key = [Console]::ReadKey($true)
                if ($key.Key -eq 'Enter') { break }
                if ($key.Key -eq 'Backspace') {
                    if ($line.Length) { $line = $line.Substring(0, $line.Length - 1) }
                } elseif (![char]::IsControl($key.KeyChar)) {
                    $line += $key.KeyChar
                }
            } while ($line.Length -le 4096)
            [Console]::Write($line)
        ",
        ])
        .stdin(Stdio::inherit())
        .output()?;
    if !output.status.success() {
        return Err(io::Error::other("cannot read console"));
    }
    String::from_utf8(output.stdout).map_err(io::Error::other)
}
