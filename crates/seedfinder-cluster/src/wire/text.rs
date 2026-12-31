//! Validation shared by the room and volunteer protocols.

pub(crate) fn valid_identifier(value: &str) -> bool {
    (1..=64).contains(&value.len())
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
}

pub(crate) fn valid_name(name: &str) -> bool {
    !name.trim().is_empty()
        && name.encode_utf16().count() <= 40
        && !name.chars().any(unsafe_for_display)
}

fn unsafe_for_display(c: char) -> bool {
    // Unicode Cc, Zl, Zp and Cf (including bidi controls and tag characters).
    c.is_control()
        || matches!(
            c,
            '\u{ad}' | '\u{600}'..='\u{605}' | '\u{61c}' | '\u{6dd}' | '\u{70f}'
            | '\u{890}'..='\u{891}' | '\u{8e2}' | '\u{180e}' | '\u{200b}'..='\u{200f}'
            | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{2064}' | '\u{2066}'..='\u{206f}'
            | '\u{feff}' | '\u{fff9}'..='\u{fffb}' | '\u{110bd}' | '\u{110cd}'
            | '\u{13430}'..='\u{1343f}' | '\u{1bca0}'..='\u{1bca3}'
            | '\u{1d173}'..='\u{1d17a}' | '\u{e0001}' | '\u{e0020}'..='\u{e007f}'
        )
}

/// Return at most `max_chars` Unicode scalars on one terminal-safe line.
#[must_use]
pub fn sanitize_remote_text(s: &str, max_chars: usize) -> String {
    let mut chars = s.chars();
    let mut result = String::new();
    let mut remaining = max_chars;
    while remaining > 0 {
        let Some(c) = chars.next() else { break };
        // Recognize both the 7-bit ESC prefix and its 8-bit C1 equivalents.
        let control = if c == '\x1b' {
            let Some(next) = chars.next() else { break };
            match next {
                '@'..='_' => char::from(next as u8 + 0x40),
                _ => continue,
            }
        } else {
            c
        };
        match control {
            '\u{9b}' => {
                // CSI parameters and intermediates end at the first final byte.
                chars.find(|c| ('@'..='~').contains(c));
            }
            '\u{90}' | '\u{98}' | '\u{9d}'..='\u{9f}' => {
                // DCS, SOS, OSC, PM and APC strings terminate at ST or BEL.
                let mut escaped = false;
                for ch in chars.by_ref() {
                    if matches!(ch, '\x07' | '\u{9c}') || (escaped && ch == '\\') {
                        break;
                    }
                    escaped = ch == '\x1b';
                }
            }
            _ if unsafe_for_display(control) => {}
            _ => {
                result.push(control);
                remaining -= 1;
            }
        }
    }
    result
}
