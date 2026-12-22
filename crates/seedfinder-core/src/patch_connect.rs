//! Shared O(1) row/column contiguity and 3x3 start-neighborhood fast-reject
//! for 16x16 `PathFinder::all_open_rows_connected` across all architectures.

/// Result of packing and prechecking a `<= 16x16` open-cell bitboard.
pub(crate) enum FastCheck16 {
    /// Connectivity is already decided in O(1) without running a wavefront.
    Done(bool),
    /// Passed O(1) rejects; caller runs the wavefront on the masked 16-row
    /// `u16` buffer.
    Continue([u16; 16]),
}

/// Returns `true` iff the non-zero bitmask `mask` forms a single contiguous
/// run of set bits.
#[inline]
pub(crate) const fn is_single_contiguous_run(mask: u32) -> bool {
    let shifted = mask.wrapping_add(mask & mask.wrapping_neg());
    (shifted & shifted.wrapping_sub(1)) == 0
}

/// Packs `open_rows` (`1 <= width <= 16`, `1 <= open_rows.len() <= 16`) into a
/// masked `[u16; 16]` buffer and applies O(1) empty, row/column contiguity,
/// and 3x3 start-neighborhood fast-rejects.
#[inline]
#[allow(clippy::cast_possible_truncation)]
pub(crate) fn precheck_open_rows_16x16(
    open_rows: &[u64],
    width: usize,
    start_x: usize,
    start_y: usize,
) -> FastCheck16 {
    let height = open_rows.len();
    debug_assert!((1..=16).contains(&width) && (1..=16).contains(&height));
    debug_assert!(start_x < width && start_y < height);
    let row_mask = if width == 16 {
        u16::MAX
    } else {
        (1_u16 << width) - 1
    };

    let mut open_buf = [0_u16; 16];
    let mut row_non_empty = 0_u32;
    let mut col_or = 0_u32;
    for (y, &src) in open_rows.iter().enumerate() {
        let bits = (src as u16) & row_mask;
        open_buf[y] = bits;
        row_non_empty |= u32::from(bits != 0) << y;
        col_or |= u32::from(bits);
    }
    if row_non_empty == 0 {
        return FastCheck16::Done(true);
    }

    // Any zero row or zero column separating non-empty open regions makes
    // 8-connected reachability impossible.
    if !is_single_contiguous_run(row_non_empty | (1_u32 << start_y))
        || !is_single_contiguous_run(col_or | (1_u32 << start_x))
    {
        return FastCheck16::Done(false);
    }

    // If no open cell lies in the 3x3 neighborhood of `start`, `start` cannot
    // reach any of the non-empty open cells.
    let nb3_x = ((7_u32 << start_x) >> 1) & 0xFFFF;
    let mut start_nb = u32::from(open_buf[start_y]);
    if start_y > 0 {
        start_nb |= u32::from(open_buf[start_y - 1]);
    }
    if start_y + 1 < height {
        start_nb |= u32::from(open_buf[start_y + 1]);
    }
    if (start_nb & nb3_x) == 0 {
        return FastCheck16::Done(false);
    }

    FastCheck16::Continue(open_buf)
}
