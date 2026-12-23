use crate::glyphs::GLYPHS;
use crate::types::{Crop, FoundSeed, RgbaImage};

const INK_LUMA: f32 = 150.0;
const MIN_LETTER_HEIGHT: i32 = 7;
const MAX_LETTER_SCORE: f32 = 0.3;

#[derive(Clone, Copy, Debug)]
struct Blob {
    id: i32,
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
    area: i32,
}

struct Template {
    letter: char,
    width: usize,
    height: usize,
    ink: Vec<f32>,
}

fn templates() -> Vec<Template> {
    GLYPHS
        .iter()
        .map(|(letter, rows)| {
            let width = rows.first().map_or(0, |row| row.len());
            let height = rows.len();
            let ink = rows
                .iter()
                .flat_map(|row| row.chars().map(|cell| if cell == '#' { 1.0 } else { 0.0 }))
                .collect();
            Template {
                letter: letter.chars().next().unwrap_or('?'),
                width,
                height,
                ink,
            }
        })
        .collect()
}

fn ink_mask(image: &RgbaImage) -> Vec<u8> {
    let mut mask = vec![0_u8; (image.width * image.height) as usize];
    for (i, pixel) in image.data.as_chunks::<4>().0.iter().enumerate() {
        let luma =
            0.299 * f32::from(pixel[0]) + 0.587 * f32::from(pixel[1]) + 0.114 * f32::from(pixel[2]);
        mask[i] = u8::from(luma >= INK_LUMA);
    }
    mask
}

fn find_blobs(mask: &[u8], width: u32, height: u32) -> (Vec<i32>, Vec<Blob>) {
    let mut labels = vec![0_i32; mask.len()];
    let mut blobs = Vec::new();
    let mut stack = Vec::new();
    let w = width as i32;
    let h = height as i32;
    for start in 0..mask.len() {
        if mask[start] == 0 || labels[start] != 0 {
            continue;
        }
        let id = i32::try_from(blobs.len() + 1).unwrap_or(1);
        let mut blob = Blob {
            id,
            left: w,
            top: h,
            right: -1,
            bottom: -1,
            area: 0,
        };
        labels[start] = id;
        stack.push(start);
        while let Some(index) = stack.pop() {
            let x = (index as i32) % w;
            let y = (index as i32) / w;
            blob.area += 1;
            blob.left = blob.left.min(x);
            blob.right = blob.right.max(x);
            blob.top = blob.top.min(y);
            blob.bottom = blob.bottom.max(y);
            for dy in -1..=1 {
                let ny = y + dy;
                if ny < 0 || ny >= h {
                    continue;
                }
                for dx in -1..=1 {
                    let nx = x + dx;
                    if nx < 0 || nx >= w {
                        continue;
                    }
                    let next = (ny * w + nx) as usize;
                    if mask[next] != 0 && labels[next] == 0 {
                        labels[next] = id;
                        stack.push(next);
                    }
                }
            }
        }
        blobs.push(blob);
    }
    (labels, blobs)
}

#[must_use]
fn blob_width(blob: Blob) -> i32 {
    blob.right - blob.left + 1
}
#[must_use]
fn blob_height(blob: Blob) -> i32 {
    blob.bottom - blob.top + 1
}

fn is_letter_shaped(blob: Blob) -> bool {
    let height = blob_height(blob);
    let aspect = blob_width(blob) as f32 / height as f32;
    height >= MIN_LETTER_HEIGHT && aspect > 0.15 && aspect < 1.0
}

fn is_dash_for(blob: Blob, letter: Blob) -> bool {
    let h = blob_height(letter) as f32;
    let width = blob_width(blob) as f32;
    let height = blob_height(blob) as f32;
    let middle = (blob.top + blob.bottom) as f32 / 2.0 - letter.top as f32;
    width >= h * 0.25
        && width <= h * 0.6
        && height <= h * 0.25
        && width / height >= 1.8
        && middle >= h * 0.35
        && middle <= h * 0.65
}

fn same_letter_line(blob: Blob, first: Blob) -> bool {
    let h = blob_height(first);
    is_letter_shaped(blob)
        && (blob_height(blob) - h).abs() <= (2).max(h * 15 / 100)
        && (blob.top - first.top).abs() <= (2).max(h * 15 / 100)
}

fn classify_letter(
    blob: Blob,
    labels: &[i32],
    image_width: u32,
    templates: &[Template],
) -> (char, f32) {
    let width = blob_width(blob);
    let height = blob_height(blob);
    let aspect = width as f32 / height as f32;
    let mut best = ('\0', f32::INFINITY);
    for template in templates {
        let template_aspect = template.width as f32 / template.height as f32;
        let aspect_penalty = (aspect / template_aspect).ln().abs();
        if aspect_penalty > 0.5 {
            continue;
        }
        let mut diff = 0.0_f32;
        for ty in 0..template.height {
            let y0 = blob.top + (ty as i32 * height) / template.height as i32;
            let y1 = blob.top
                + ((ty as i32 + 1) * height + template.height as i32 - 1) / template.height as i32;
            for tx in 0..template.width {
                let x0 = blob.left + (tx as i32 * width) / template.width as i32;
                let x1 = blob.left
                    + ((tx as i32 + 1) * width + template.width as i32 - 1) / template.width as i32;
                let mut ink = 0_i32;
                for y in y0..y1 {
                    for x in x0..x1 {
                        let index = (y as u32 * image_width + x as u32) as usize;
                        if labels[index] == blob.id {
                            ink += 1;
                        }
                    }
                }
                let cell = ((y1 - y0) * (x1 - x0)).max(1) as f32;
                let coverage = ink as f32 / cell;
                let expected = template.ink[ty * template.width + tx];
                diff += (coverage - expected).abs();
            }
        }
        let score = diff / template.ink.len() as f32 + aspect_penalty * 0.2;
        if score < best.1 {
            best = (template.letter, score);
        }
    }
    best
}

fn seed_line_from(first: Blob, sorted: &[Blob]) -> Option<Vec<Blob>> {
    let h = blob_height(first);
    let max_gap = h * 8 / 10;
    let mut letters = vec![first];
    let mut previous = first;
    let mut index = sorted.iter().position(|blob| blob.id == first.id)? + 1;
    for slot in 1..11 {
        let want_dash = slot == 3 || slot == 7;
        let mut found = None;
        while index < sorted.len() {
            let blob = sorted[index];
            if blob.left <= previous.right {
                index += 1;
                continue;
            }
            if blob.left - previous.right > max_gap {
                break;
            }
            let ok = if want_dash {
                is_dash_for(blob, first)
            } else {
                same_letter_line(blob, first)
            };
            if ok {
                found = Some(blob);
                index += 1;
                break;
            }
            if blob.bottom >= first.top && blob.top <= first.bottom {
                return None;
            }
            index += 1;
        }
        let found = found?;
        if !want_dash {
            letters.push(found);
        }
        previous = found;
    }
    Some(letters)
}

/// Find every seed code (`ABC-DEF-GHI`) in the image, top to bottom, unique.
#[must_use]
pub fn recognize_seed_codes(image: &RgbaImage) -> Vec<FoundSeed> {
    let templates = templates();
    let (labels, blobs) = find_blobs(&ink_mask(image), image.width, image.height);
    let mut sorted: Vec<Blob> = blobs
        .into_iter()
        .filter(|blob| blob.area >= 4 && blob_height(*blob) >= 2)
        .collect();
    sorted.sort_by_key(|blob| blob.left);
    let mut starts: Vec<Blob> = sorted
        .iter()
        .copied()
        .filter(|blob| is_letter_shaped(*blob))
        .collect();
    starts.sort_by(|a, b| a.top.cmp(&b.top).then(a.left.cmp(&b.left)));

    let mut found = Vec::new();
    let mut used = std::collections::HashSet::new();
    for first in starts {
        if used.contains(&first.id) {
            continue;
        }
        let Some(letters) = seed_line_from(first, &sorted) else {
            continue;
        };
        let matches: Vec<_> = letters
            .iter()
            .map(|blob| classify_letter(*blob, &labels, image.width, &templates))
            .collect();
        if matches.iter().any(|(_, score)| *score > MAX_LETTER_SCORE) {
            continue;
        }
        for blob in &letters {
            used.insert(blob.id);
        }
        let letter_code: String = matches.iter().map(|(letter, _)| letter).collect();
        let code = format!(
            "{}-{}-{}",
            &letter_code[..3],
            &letter_code[3..6],
            &letter_code[6..]
        );
        if found.iter().any(|seed: &FoundSeed| seed.code == code) {
            continue;
        }
        found.push(FoundSeed {
            code,
            crop: Crop {
                left: first.left,
                top: letters
                    .iter()
                    .map(|blob| blob.top)
                    .min()
                    .unwrap_or(first.top),
                right: letters.last().map_or(first.right, |blob| blob.right),
                bottom: letters
                    .iter()
                    .map(|blob| blob.bottom)
                    .max()
                    .unwrap_or(first.bottom),
            },
        });
    }
    found
}
