//! Display-name cleaning (Section 6.4) and WebGPU vendor fallback (Section 6.7).

/// Cleans a raw GPU adapter description for display:
/// strips `(TM)`, `(R)`, `(C)` in any case and a trailing parenthesised driver
/// name, then collapses whitespace.
#[must_use]
pub fn clean_device_name(raw: &str) -> Option<String> {
    let stripped_marks = strip_trademark_tokens(raw);
    let trimmed = stripped_marks.trim();
    let without_driver = strip_trailing_parens(trimmed);
    let collapsed = collapse_spaces(without_driver);
    if collapsed.is_empty() {
        None
    } else {
        Some(collapsed)
    }
}

/// Converts a WebGPU `adapter.info.vendor` identifier into a proper display
/// name plus `" GPU"` (e.g. `"apple"` -> `"Apple GPU"`, `"nvidia"` ->
/// `"NVIDIA GPU"`).
#[must_use]
pub fn vendor_display_name(raw_vendor: &str) -> Option<String> {
    let trimmed = raw_vendor.trim();
    if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("unknown") {
        return None;
    }
    let normalized = trimmed.to_ascii_lowercase();
    let proper = match normalized.as_str() {
        "apple" => "Apple".to_owned(),
        "nvidia" => "NVIDIA".to_owned(),
        "amd" | "ati" => "AMD".to_owned(),
        "intel" => "Intel".to_owned(),
        "qualcomm" => "Qualcomm".to_owned(),
        "arm" => "ARM".to_owned(),
        "imagination" | "imgtec" => "Imagination".to_owned(),
        "mesa" => "Mesa".to_owned(),
        "microsoft" => "Microsoft".to_owned(),
        "google" => "Google".to_owned(),
        "samsung" => "Samsung".to_owned(),
        "broadcom" => "Broadcom".to_owned(),
        "vivante" => "Vivante".to_owned(),
        "huawei" => "Huawei".to_owned(),
        "moore-threads" | "moore threads" => "Moore Threads".to_owned(),
        _ => title_case_vendor(trimmed),
    };
    if proper.is_empty() {
        return None;
    }
    if proper.to_ascii_lowercase().ends_with(" gpu") || proper.eq_ignore_ascii_case("gpu") {
        Some(proper)
    } else {
        Some(format!("{proper} GPU"))
    }
}

/// Resolves WebGPU `deviceName`: cleaned `adapter.info.description`, else
/// vendor proper name + `" GPU"`, else `None`.
#[must_use]
pub fn resolve_webgpu_device_name(description: &str, vendor: &str) -> Option<String> {
    clean_device_name(description).or_else(|| vendor_display_name(vendor))
}

fn strip_trademark_tokens(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = String::with_capacity(input.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'(' {
            if let Some(len) = match_mark_token(&bytes[i..]) {
                out.push(' ');
                i += len;
                continue;
            }
        }
        let ch = input[i..].chars().next().expect("valid UTF-8 boundary");
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

fn match_mark_token(slice: &[u8]) -> Option<usize> {
    if slice.len() >= 4
        && slice[0] == b'('
        && slice[1].eq_ignore_ascii_case(&b't')
        && slice[2].eq_ignore_ascii_case(&b'm')
        && slice[3] == b')'
    {
        return Some(4);
    }
    if slice.len() >= 3
        && slice[0] == b'('
        && (slice[1].eq_ignore_ascii_case(&b'r') || slice[1].eq_ignore_ascii_case(&b'c'))
        && slice[2] == b')'
    {
        return Some(3);
    }
    None
}

fn strip_trailing_parens(input: &str) -> &str {
    let trimmed = input.trim();
    if !trimmed.ends_with(')') {
        return trimmed;
    }
    let Some(open) = trimmed.rfind('(') else {
        return trimmed;
    };
    let prefix = trimmed[..open].trim_end();
    if prefix.is_empty() { trimmed } else { prefix }
}

fn collapse_spaces(input: &str) -> String {
    input.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn title_case_vendor(raw: &str) -> String {
    raw.split(|c: char| c.is_whitespace() || c == '-' || c == '_')
        .filter(|part| !part.is_empty())
        .map(|part| {
            let mut chars = part.chars();
            let Some(first) = chars.next() else {
                return String::new();
            };
            let mut word = String::new();
            for c in first.to_uppercase() {
                word.push(c);
            }
            word.push_str(chars.as_str());
            word
        })
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests {
    use super::{clean_device_name, resolve_webgpu_device_name, vendor_display_name};

    #[test]
    fn cleans_spec_examples_and_case_variants() {
        assert_eq!(
            clean_device_name("Adreno (TM) 640").as_deref(),
            Some("Adreno 640")
        );
        assert_eq!(
            clean_device_name("AMD Radeon RX 6600 (RADV NAVI23)").as_deref(),
            Some("AMD Radeon RX 6600")
        );
        assert_eq!(
            clean_device_name("Intel(r) Iris(tm) Xe Graphics (c)").as_deref(),
            Some("Intel Iris Xe Graphics")
        );
        assert_eq!(
            clean_device_name("  Apple   M4   Pro  ").as_deref(),
            Some("Apple M4 Pro")
        );
        assert_eq!(clean_device_name("   "), None);
        assert_eq!(clean_device_name("(TM)"), None);
    }

    #[test]
    fn resolves_webgpu_description_or_vendor_fallback() {
        assert_eq!(
            resolve_webgpu_device_name("AMD Radeon RX 6600 (RADV NAVI23)", "amd").as_deref(),
            Some("AMD Radeon RX 6600")
        );
        assert_eq!(
            resolve_webgpu_device_name("", "apple").as_deref(),
            Some("Apple GPU")
        );
        assert_eq!(
            resolve_webgpu_device_name("", "nvidia").as_deref(),
            Some("NVIDIA GPU")
        );
        assert_eq!(
            resolve_webgpu_device_name("", "qualcomm").as_deref(),
            Some("Qualcomm GPU")
        );
        assert_eq!(
            vendor_display_name("moore-threads").as_deref(),
            Some("Moore Threads GPU")
        );
        assert_eq!(
            vendor_display_name("custom-chip").as_deref(),
            Some("Custom Chip GPU")
        );
        assert_eq!(resolve_webgpu_device_name("", ""), None);
        assert_eq!(resolve_webgpu_device_name("", "unknown"), None);
    }
}
