//! SHPD's window title (#FFFF44), white and SHPX green (#33BB33).
#[derive(Default)]
pub(super) struct Palette {
    pub title: &'static str,
    pub label: &'static str,
    pub value: &'static str,
    pub shattered: &'static str,
    pub reset: &'static str,
}

impl Palette {
    pub fn new(color: bool) -> Self {
        if !color {
            return Self::default();
        }
        Self {
            title: "\x1b[1;38;2;255;255;68m",
            label: "\x1b[1m",
            value: "\x1b[38;2;255;255;255m",
            shattered: "\x1b[38;2;51;187;51m",
            reset: "\x1b[0m",
        }
    }
}
