//! Recognize `ABC-DEF-GHI` seed codes drawn in Shattered Pixel Dungeon's
//! pixel font inside RGBA screenshots. Port of the web app's `seed-ocr`.

#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss
)]

mod glyphs;
mod recognize;
mod types;

pub use recognize::recognize_seed_codes;
pub use types::{FoundSeed, RgbaImage};

/// Caps long-edge work on huge photos; game text stays several pixels wide.
pub const MAX_SIDE: u32 = 3200;

/// JSON array of `{ "code", "crop": { "left", "top", "right", "bottom" } }`.
#[must_use]
pub fn recognize_seeds_json(image: &RgbaImage) -> String {
    let found = recognize_seed_codes(image);
    serde_json::to_string(&found).unwrap_or_else(|_| "[]".to_owned())
}

/// Downscale so the long edge is at most [`MAX_SIDE`], nearest-neighbor box
/// average matching the web canvas path closely enough for recognition.
#[must_use]
pub fn downscale_if_needed(image: &RgbaImage) -> RgbaImage {
    let long = image.width.max(image.height);
    if long <= MAX_SIDE {
        return image.clone();
    }
    let scale = f64::from(MAX_SIDE) / f64::from(long);
    let width = ((f64::from(image.width) * scale).round() as u32).max(1);
    let height = ((f64::from(image.height) * scale).round() as u32).max(1);
    let mut data = vec![0_u8; (width * height * 4) as usize];
    for y in 0..height {
        for x in 0..width {
            let sx = ((f64::from(x) + 0.5) / scale).floor() as u32;
            let sy = ((f64::from(y) + 0.5) / scale).floor() as u32;
            let sx = sx.min(image.width - 1);
            let sy = sy.min(image.height - 1);
            let src = ((sy * image.width + sx) * 4) as usize;
            let dst = ((y * width + x) * 4) as usize;
            data[dst..dst + 4].copy_from_slice(&image.data[src..src + 4]);
        }
    }
    RgbaImage {
        width,
        height,
        data,
    }
}

#[cfg(test)]
mod tests;
