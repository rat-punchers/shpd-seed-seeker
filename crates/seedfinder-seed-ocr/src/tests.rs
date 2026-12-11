use super::*;
use crate::glyphs::GLYPHS;

const DASH: [&str; 2] = ["######", "######"];
const DASH_TOP: i32 = 7;
const SPACING: i32 = 2;
const BACKGROUND: u8 = 60;

fn font_pixels(text: &str) -> (Vec<(i32, i32)>, i32) {
    let mut cells = Vec::new();
    let mut cursor = 0_i32;
    for ch in text.chars() {
        if ch == ' ' {
            cursor += 12;
            continue;
        }
        let (rows, top): (&[&str], i32) = if ch == '-' {
            (&DASH, DASH_TOP)
        } else {
            let rows = GLYPHS
                .iter()
                .find(|(letter, _)| letter.starts_with(ch))
                .map(|(_, rows)| *rows)
                .expect("glyph");
            (rows, 0)
        };
        for (y, row) in rows.iter().enumerate() {
            for (x, cell) in row.chars().enumerate() {
                if cell == '#' {
                    cells.push((cursor + x as i32, top + y as i32));
                }
            }
        }
        cursor += rows.first().map_or(0, |row| row.len() as i32) + SPACING;
    }
    (cells, cursor)
}

fn synthetic_screenshot(lines: &[&str], scale: f64) -> RgbaImage {
    let margin = 20_i32;
    let line_height = (24.0 * scale).ceil() as i32;
    let laid: Vec<_> = lines.iter().map(|line| font_pixels(line)).collect();
    let width = (f64::from(laid.iter().map(|(_, w)| *w).max().unwrap_or(0)) * scale).ceil() as i32
        + 2 * margin;
    let height = lines.len() as i32 * line_height + 2 * margin;
    let mut coverage = vec![0.0_f64; (width * height) as usize];
    for (line, (cells, _)) in laid.iter().enumerate() {
        let origin_y = margin + line as i32 * line_height;
        for &(x, y) in cells {
            let x0 = f64::from(margin) + f64::from(x) * scale;
            let y0 = f64::from(origin_y) + f64::from(y) * scale;
            let y_start = y0.floor() as i32;
            let y_end = (y0 + scale).ceil() as i32;
            for py in y_start..y_end {
                let dy = (f64::from(py + 1)).min(y0 + scale) - f64::from(py).max(y0);
                let x_start = x0.floor() as i32;
                let x_end = (x0 + scale).ceil() as i32;
                for px in x_start..x_end {
                    let dx = (f64::from(px + 1)).min(x0 + scale) - f64::from(px).max(x0);
                    if px >= 0 && py >= 0 && px < width && py < height {
                        coverage[(py * width + px) as usize] += dx * dy;
                    }
                }
            }
        }
    }
    let mut data = vec![0_u8; (width * height * 4) as usize];
    for (i, amount) in coverage.iter().enumerate() {
        let value = BACKGROUND + (amount.min(1.0) * f64::from(255 - BACKGROUND)) as u8;
        let o = i * 4;
        data[o] = value;
        data[o + 1] = value;
        data[o + 2] = value;
        data[o + 3] = 255;
    }
    RgbaImage {
        width: width as u32,
        height: height as u32,
        data,
    }
}

fn codes(image: &RgbaImage) -> Vec<String> {
    recognize_seed_codes(image)
        .into_iter()
        .map(|seed| seed.code)
        .collect()
}

#[test]
fn reads_every_letter_at_common_scales() {
    let seeds = ["ABC-DEF-GHI", "JKL-MNO-PQR", "STU-VWX-YZA", "FVX-YTN-SLC"];
    for scale in [2.0, 2.8, 3.5, 5.0] {
        for seed in seeds {
            let image =
                synthetic_screenshot(&["HEALTH", &format!("SEED {seed}"), "MAXIMUM"], scale);
            assert_eq!(codes(&image), vec![seed.to_owned()], "scale {scale}");
        }
    }
}

#[test]
fn lists_seeds_top_to_bottom_without_duplicates() {
    let image = synthetic_screenshot(
        &["RUN FVX-YTN-SLC", "RUN ABC-DEF-GHI", "RUN FVX-YTN-SLC"],
        3.0,
    );
    assert_eq!(
        codes(&image),
        vec!["FVX-YTN-SLC".to_owned(), "ABC-DEF-GHI".to_owned()]
    );
}

#[test]
fn bounds_the_seed_text() {
    let found = recognize_seed_codes(&synthetic_screenshot(&["ABC-DEF-GHI"], 2.0));
    assert_eq!(found.len(), 1);
    assert_eq!(
        found[0].crop,
        crate::types::Crop {
            left: 20,
            top: 20,
            right: 235,
            bottom: 49
        }
    );
}

#[test]
fn ignores_text_without_the_seed_pattern() {
    let image = synthetic_screenshot(&["STRENGTH", "ABC-DEF", "ABCDEFGHI"], 3.0);
    assert!(codes(&image).is_empty());
}
