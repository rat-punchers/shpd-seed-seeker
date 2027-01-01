use std::io::{self, BufRead as _, IsTerminal as _, Read as _};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, SyncSender};
use std::thread;

pub(super) enum Event {
    Line(io::Result<String>),
    Stop,
}

#[derive(Clone, Copy)]
pub(super) enum Role {
    Controller,
}

// Allow a CRLF after a maximum-length link. Read one extra byte to detect truncation.
const MAX_LINE_BYTES: usize = 4096 + 2;
const HIDDEN_INPUT_ERROR: &str = "could not hide input. Pipe the link on stdin instead";

pub(super) struct Input {
    pub events: Receiver<Event>,
    sender: SyncSender<Event>,
    stopped: Arc<AtomicBool>,
}

impl Input {
    pub(super) fn for_hosted() -> Result<Self, String> {
        let (sender, events) = mpsc::sync_channel(8);
        let stopped = Arc::new(AtomicBool::new(false));
        let stop = sender.clone();
        let stop_flag = Arc::clone(&stopped);
        ctrlc::set_handler(move || {
            signal_stop(&stop_flag, &stop);
        })
        .map_err(|error| format!("could not install shutdown handler: {error}"))?;
        Ok(Self {
            events,
            sender,
            stopped,
        })
    }

    #[cfg(test)]
    pub(super) fn for_test(
        events: Receiver<Event>,
        sender: SyncSender<Event>,
        stopped: Arc<AtomicBool>,
    ) -> Self {
        Self {
            events,
            sender,
            stopped,
        }
    }

    pub fn stopped(&self) -> bool {
        self.stopped.load(Ordering::Acquire)
    }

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

fn signal_stop(stopped: &AtomicBool, sender: &SyncSender<Event>) {
    stopped.store(true, Ordering::Release);
    let _ = sender.try_send(Event::Stop);
}

fn classify_prompt_event(
    event: Result<Event, mpsc::RecvError>,
    stopped: bool,
    expected: &str,
) -> Result<Option<String>, String> {
    if stopped {
        return Ok(None);
    }
    match event {
        Ok(Event::Stop) => Ok(None),
        Ok(Event::Line(Ok(line))) if !line.trim().is_empty() && line.len() <= MAX_LINE_BYTES => {
            Ok(Some(line))
        }
        Ok(Event::Line(Err(error))) if error.kind() == io::ErrorKind::Unsupported => {
            Err(HIDDEN_INPUT_ERROR.to_owned())
        }
        _ => Err(format!("expected a {expected} on stdin")),
    }
}

pub(super) fn prompt(role: Role) -> Result<Option<(String, Input)>, String> {
    let input = Input::for_hosted()?;
    let (label, expected) = match role {
        Role::Controller => ("Private controller link", "controller link"),
    };
    let terminal = io::stdin().is_terminal();
    #[cfg(unix)]
    let _echo = if terminal {
        Some(HiddenInput::start().map_err(|_| HIDDEN_INPUT_ERROR)?)
    } else {
        None
    };
    if terminal {
        let colors = crate::Palette::stderr();
        eprint!("{} (hidden): ", colors.paint(colors.title, label));
    }

    // A blocking read may be restarted on Ctrl+C. Keep the terminal guard on
    // the main thread so it is restored even if no line ever arrives.
    let send = input.sender.clone();
    thread::spawn(move || {
        let _ = send.send(Event::Line(read_link()));
    });
    let event = input.events.recv();
    if terminal {
        eprintln!();
    }
    let line = classify_prompt_event(event, input.stopped(), expected)?;
    Ok(line.map(|line| (line, input)))
}

pub(super) fn prompt_address(label: &str) -> Result<Option<(String, Input)>, String> {
    let input = Input::for_hosted()?;
    let terminal = io::stdin().is_terminal();
    if terminal {
        let colors = crate::Palette::stderr();
        eprint!("{}: ", colors.paint(colors.title, label));
    }
    let send = input.sender.clone();
    thread::spawn(move || {
        let _ = send.send(Event::Line(read_line()));
    });
    let event = input.events.recv();
    let line = classify_prompt_event(event, input.stopped(), "host address")?;
    Ok(line.map(|line| (line, input)))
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

#[cfg(any(windows, test))]
fn hidden_input_error() -> io::Error {
    io::Error::new(io::ErrorKind::Unsupported, HIDDEN_INPUT_ERROR)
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
        .output()
        .map_err(|_| hidden_input_error())?;
    if !output.status.success() {
        return Err(hidden_input_error());
    }
    String::from_utf8(output.stdout).map_err(|_| hidden_input_error())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hidden_console_failure_preserves_pipe_guidance() {
        assert_eq!(
            classify_prompt_event(
                Ok(Event::Line(Err(hidden_input_error()))),
                false,
                "controller link"
            ),
            Err(HIDDEN_INPUT_ERROR.to_owned())
        );
        assert_eq!(
            classify_prompt_event(
                Ok(Event::Line(Ok("   \n".to_owned()))),
                false,
                "controller link"
            ),
            Err("expected a controller link on stdin".to_owned())
        );
        assert_eq!(
            classify_prompt_event(
                Ok(Event::Line(Err(hidden_input_error()))),
                true,
                "controller link"
            ),
            Ok(None)
        );
    }

    #[test]
    fn signal_stop_sets_flag_without_blocking_full_channel() {
        let (sender, _events) = mpsc::sync_channel(1);
        sender
            .try_send(Event::Line(Ok("list\n".to_owned())))
            .unwrap();
        let stopped = AtomicBool::new(false);
        signal_stop(&stopped, &sender);
        assert!(stopped.load(Ordering::Acquire));
    }
}
