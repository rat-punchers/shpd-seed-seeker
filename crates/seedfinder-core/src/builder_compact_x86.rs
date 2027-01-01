//! AVX2 scan for builds targeting x86-64-v3 or higher.

use std::arch::x86_64::{
    _mm256_cmpeq_epi8, _mm256_cmpgt_epi8, _mm256_loadu_si256, _mm256_max_epi8,
    _mm256_movemask_epi8, _mm256_set1_epi8, _mm256_setzero_si256, _mm256_subs_epi8,
};

use super::{BACK, CAP, CORNER, CollisionSoa, Direction, FRONT, INSIDE, Point, Scan};

#[inline]
pub(super) fn scan(soa: &CollisionSoa, start: Point, radius: i8, dir: Direction) -> Scan {
    const { assert!(CAP == 48) }
    assert!(soa.len() <= CAP);
    let bounds = &soa.packed;
    let mut result = Scan::default();
    // SAFETY: this module is compiled only with AVX2. Both offsets below
    // leave at least 32 readable bytes in each of the four bounds arrays.
    unsafe {
        let sx = _mm256_set1_epi8(start.x as i8);
        let sy = _mm256_set1_epi8(start.y as i8);
        let limit = _mm256_set1_epi8(radius);
        for i in [0, 16] {
            if i == 16 && soa.len() <= 32 {
                break;
            }
            // Lanes 16..32 may be visited twice. All results combine with OR.
            let load = |array: &[i8; CAP]| _mm256_loadu_si256(array.as_ptr().add(i).cast());
            let left = _mm256_subs_epi8(load(&bounds.left), sx);
            let right = _mm256_subs_epi8(sx, load(&bounds.right));
            let top = _mm256_subs_epi8(load(&bounds.top), sy);
            let bottom = _mm256_subs_epi8(sy, load(&bounds.bottom));
            let dx = _mm256_max_epi8(left, right);
            let dy = _mm256_max_epi8(top, bottom);
            let distance = _mm256_max_epi8(dx, dy);
            // A negative maximum puts the start strictly inside the room.
            // A zero maximum is a contact, and the perpendicular sign then
            // distinguishes a face from a corner.
            let (along, perp) = match dir {
                Direction::Left => (left, dy),
                Direction::Right => (right, dy),
                Direction::Top => (top, dx),
                _ => (bottom, dx),
            };
            let forward = _mm256_movemask_epi8(along);
            let full = _mm256_movemask_epi8(_mm256_cmpgt_epi8(limit, distance));
            let touch = _mm256_movemask_epi8(_mm256_cmpeq_epi8(distance, _mm256_setzero_si256()));
            result.full |= u64::from(full.cast_unsigned()) << i;
            result.half |= u64::from((full & forward).cast_unsigned()) << i;
            result.contacts |= u8::from(touch & !forward != 0) * BACK;
            result.contacts |= u8::from(touch & forward != 0) * FRONT;
            result.contacts |= u8::from(touch & !_mm256_movemask_epi8(perp) != 0) * CORNER;
            result.contacts |= u8::from(_mm256_movemask_epi8(distance) != 0) * INSIDE;
        }
    }
    result
}
