//! Bit-for-bit replicas of `java.util.Random` and Shattered's RNG wrapper.

#[cfg(target_arch = "x86_64")]
pub(crate) mod lanes;
#[cfg(target_arch = "aarch64")]
mod terrain_neon;

const MULTIPLIER: u64 = 0x0005_DEEC_E66D;
const ADDEND: u64 = 0xB;
pub(crate) const LCG_MASK: u64 = (1_u64 << 48) - 1;
const MASK: u64 = LCG_MASK;
const MX3_MULTIPLIER: u64 = 0xBEA2_25F9_EB34_556D;

// Jump-ahead compositions of the LCG: applying `state * Ak + Ck` advances the
// generator by k steps in one multiply-add. Truncation to 48 bits commutes
// with wrapping 64-bit multiply/add, so composing unmasked stays exact.
const MULTIPLIER_2: u64 = MULTIPLIER.wrapping_mul(MULTIPLIER);
const ADDEND_2: u64 = MULTIPLIER.wrapping_mul(ADDEND).wrapping_add(ADDEND);
const MULTIPLIER_3: u64 = MULTIPLIER_2.wrapping_mul(MULTIPLIER);
const ADDEND_3: u64 = MULTIPLIER.wrapping_mul(ADDEND_2).wrapping_add(ADDEND);
const MULTIPLIER_4: u64 = MULTIPLIER_3.wrapping_mul(MULTIPLIER);
const ADDEND_4: u64 = MULTIPLIER.wrapping_mul(ADDEND_3).wrapping_add(ADDEND);
const MULTIPLIER_5: u64 = MULTIPLIER_4.wrapping_mul(MULTIPLIER);
const ADDEND_5: u64 = MULTIPLIER.wrapping_mul(ADDEND_4).wrapping_add(ADDEND);
const MULTIPLIER_6: u64 = MULTIPLIER_5.wrapping_mul(MULTIPLIER);
const ADDEND_6: u64 = MULTIPLIER.wrapping_mul(ADDEND_5).wrapping_add(ADDEND);
const MULTIPLIER_7: u64 = MULTIPLIER_6.wrapping_mul(MULTIPLIER);
const ADDEND_7: u64 = MULTIPLIER.wrapping_mul(ADDEND_6).wrapping_add(ADDEND);
const MULTIPLIER_8: u64 = MULTIPLIER_7.wrapping_mul(MULTIPLIER);
const ADDEND_8: u64 = MULTIPLIER.wrapping_mul(ADDEND_7).wrapping_add(ADDEND);

const JUMP_POW2: [(u64, u64); 48] = {
    let mut table = [(0_u64, 0_u64); 48];
    let mut m = MULTIPLIER;
    let mut a = ADDEND;
    let mut i = 0;
    while i < 48 {
        table[i] = (m, a);
        a = m.wrapping_mul(a).wrapping_add(a) & MASK;
        m = m.wrapping_mul(m) & MASK;
        i += 1;
    }
    table
};

/// Returns `(multiplier, addend)` for advancing a 48-bit Java LCG by `steps`
/// transitions in one multiply-add.
#[must_use]
pub(crate) const fn lcg_jump_params(mut steps: u64) -> (u64, u64) {
    steps &= MASK;
    let mut m = 1_u64;
    let mut a = 0_u64;
    let mut bit = 0;
    while steps != 0 {
        if steps & 1 != 0 {
            let (pm, pa) = JUMP_POW2[bit];
            m = m.wrapping_mul(pm) & MASK;
            a = a.wrapping_mul(pm).wrapping_add(pa) & MASK;
        }
        steps >>= 1;
        bit += 1;
    }
    (m, a)
}

/// Jump-ahead `(multiplier, addend)` pairs for 1..=32 LCG steps, placed in
/// read-only static storage so jump-ahead kernels load from `.rodata` instead
/// of materializing 48-bit immediates inline.
pub(crate) static JUMP_32: [(u64, u64); 32] = {
    let mut table = [(0_u64, 0_u64); 32];
    let mut i = 0;
    while i < 32 {
        table[i] = lcg_jump_params((i as u64) + 1);
        i += 1;
    }
    table
};

const DEPTH_PAIR_JUMP: [(u64, u64); 64] = {
    let mut table = [(0_u64, 0_u64); 64];
    let mut i = 0;
    while i < 64 {
        table[i] = lcg_jump_params((i as u64) * 2);
        i += 1;
    }
    table
};

// Native targets use Lemire's exact division-free `x % d` for 32-bit operands: with
// `magic = floor(2^64 / d) + 1`, the remainder is the high 64 bits of
// `(magic * x mod 2^64) * d`. Exact for every u32 `x` and `d >= 2`.
const fn bound_magic(divisor: u64) -> u64 {
    #[cfg(target_arch = "wasm32")]
    {
        wasm_bound_magic(divisor)
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        (u64::MAX / divisor).wrapping_add(1)
    }
}

const SMALL_BOUNDS: [(u64, u32); 65] = {
    let mut table = [(0, 0); 65];
    let mut divisor = 1;
    while divisor <= 64 {
        table[divisor as usize] = FastBound::params(divisor);
        divisor += 1;
    }
    table
};

#[inline]
#[allow(clippy::cast_possible_truncation)]
pub(crate) fn fast_rem_u32(value: u32, divisor: u32, magic: u64) -> u32 {
    #[cfg(target_arch = "wasm32")]
    {
        wasm_fast_rem_u32(value, divisor, magic)
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let low = magic.wrapping_mul(u64::from(value));
        ((u128::from(low) * u128::from(divisor)) >> 64) as u32
    }
}

/// Exact 32x32->64 Barrett remainder for 31-bit dividends (`0 <= x < 2^31`)
/// and non-power-of-two divisors (`3 <= d < 2^31`).
///
/// With `k = 32 - d.leading_zeros()` (so `2^(k-1) < d < 2^k`) and `shift = 31 + k`,
/// `recip = ceil(2^shift / d) < 2^32` fits in `u32`, `x * recip < 2^63` never
/// overflows `u64`, and `(x * recip) >> shift == x / d` holds for every 31-bit `x`.
/// On ARM64 this lowers to a single `umull` + `lsr` + `msub` (and vectorizes to
/// 4-wide NEON `vmull_u32`), avoiding 128-bit `umulh`.
#[derive(Clone, Copy, Debug)]
pub(crate) struct FastRem31 {
    pub(crate) divisor: u32,
    pub(crate) recip: u32,
    pub(crate) shift: u32,
}

impl FastRem31 {
    #[inline]
    #[allow(clippy::cast_possible_truncation)]
    pub(crate) const fn new(divisor: u32) -> Self {
        if divisor.is_power_of_two() || divisor == 0 {
            return Self {
                divisor,
                recip: 0,
                shift: 31,
            };
        }
        let k = 32 - divisor.leading_zeros();
        let shift = 31 + k;
        let d = divisor as u64;
        let recip = (1_u64 << shift).div_ceil(d) as u32;
        Self {
            divisor,
            recip,
            shift,
        }
    }

    #[inline]
    #[allow(clippy::cast_possible_truncation)]
    pub(crate) const fn rem(self, value: u32) -> u32 {
        debug_assert!(value < (1_u32 << 31));
        debug_assert!(!self.divisor.is_power_of_two() && self.divisor > 0);
        let q = ((value as u64 * self.recip as u64) >> self.shift) as u32;
        value.wrapping_sub(q.wrapping_mul(self.divisor))
    }
}

/// Division-free precomputed metadata for 31-bit Java `nextInt(d)` bounds,
/// looked up from a 65-entry `.rodata` table for `d <= 64` (zero `div`s).
#[derive(Clone, Copy, Debug)]
pub(crate) struct SmallBound31 {
    pub(crate) rem: FastRem31,
    pub(crate) limit: u32,
    pub(crate) pow2_shift: u32,
}

impl SmallBound31 {
    #[inline]
    pub(crate) const fn compute(divisor: u32) -> Self {
        let pow2_shift = if divisor == 0 {
            31
        } else {
            31 - divisor.trailing_zeros()
        };
        let limit = if divisor.is_power_of_two() || divisor == 0 {
            u32::MAX
        } else {
            (1_u32 << 31) - ((1_u32 << 31) % divisor)
        };
        Self {
            rem: FastRem31::new(divisor),
            limit,
            pow2_shift,
        }
    }

    #[inline]
    pub(crate) fn new(divisor: u32) -> Self {
        if divisor <= 64 {
            SMALL_BOUND31_LUT[divisor as usize]
        } else {
            Self::compute(divisor)
        }
    }
}

static SMALL_BOUND31_LUT: [SmallBound31; 65] = {
    let mut table = [SmallBound31::compute(0); 65];
    let mut d = 1_usize;
    while d <= 64 {
        #[allow(clippy::cast_possible_truncation)]
        {
            table[d] = SmallBound31::compute(d as u32);
        }
        d += 1;
    }
    table
};

// WASM lowers the native formulation's 128-bit product to a costly helper.
// With m = ceil(2^32 / d), floor(x*m / 2^32) is the quotient or one
// larger. For positive Java bounds the unwrapped remainder is in
// [-d+1, d-1], so its high bit identifies the one correction needed.
#[cfg(any(test, target_arch = "wasm32"))]
const fn wasm_bound_magic(divisor: u64) -> u64 {
    0xFFFF_FFFF_u64 / divisor + 1
}

#[cfg(any(test, target_arch = "wasm32"))]
#[inline]
#[allow(clippy::cast_possible_truncation)]
fn wasm_fast_rem_u32(value: u32, divisor: u32, magic: u64) -> u32 {
    let quotient = ((u64::from(value) * magic) >> 32) as u32;
    let remainder = value.wrapping_sub(quotient.wrapping_mul(divisor));
    if remainder >= 1 << 31 {
        remainder.wrapping_add(divisor)
    } else {
        remainder
    }
}

/// The 48-bit linear-congruential generator implemented by `java.util.Random`.
#[derive(Clone, Eq, PartialEq)]
pub struct JavaRandom {
    // Store the raw state shifted left by 16. Then a wrapping u64 multiply-add
    // with the addend shifted by 16 already truncates to Java's 48 bits, and
    // the high bits are the sample. Keep the raw-state API for bulk kernels.
    aligned: u64,
}

impl std::fmt::Debug for JavaRandom {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("JavaRandom")
            .field("state", &(self.aligned >> 16))
            .finish()
    }
}

impl JavaRandom {
    /// Mirrors `new java.util.Random(seed)` exactly.
    #[must_use]
    pub const fn new(seed: i64) -> Self {
        Self::from_raw_state(u64::from_ne_bytes(seed.to_ne_bytes()) ^ MULTIPLIER)
    }

    #[inline]
    const fn jumped(&self, multiplier: u64, addend: u64) -> u64 {
        self.aligned
            .wrapping_mul(multiplier)
            .wrapping_add(addend << 16)
    }

    #[inline]
    #[allow(clippy::cast_possible_truncation)]
    pub(crate) fn next_bits(&mut self, bits: u32) -> u32 {
        debug_assert!((1..=32).contains(&bits));
        self.aligned = self.jumped(MULTIPLIER, ADDEND);
        (self.aligned >> (64 - bits)) as u32
    }

    /// The second draw depends only on the starting state, so issue both
    /// multiply-adds together. Return the two left-aligned states in order.
    #[inline]
    fn next_pair(&mut self) -> (u64, u64) {
        let first = self.jumped(MULTIPLIER, ADDEND);
        self.aligned = self.jumped(MULTIPLIER_2, ADDEND_2);
        (first, self.aligned)
    }

    /// Raw 48-bit LCG state for jump-ahead kernels.
    #[inline]
    pub(crate) const fn state(&self) -> u64 {
        self.aligned >> 16
    }

    /// Restores the raw 48-bit LCG state after a verified jump-ahead kernel.
    #[inline]
    pub(crate) fn set_state(&mut self, state: u64) {
        self.aligned = state << 16;
    }

    /// Advances the internal 48-bit LCG state by `steps` transitions in O(log steps).
    #[inline]
    #[allow(clippy::cast_possible_truncation)] // Only table indices below 32 are cast.
    pub(crate) fn advance(&mut self, mut steps: u64) {
        steps &= MASK;
        if (1..=32).contains(&steps) {
            let (m, a) = JUMP_32[(steps - 1) as usize];
            self.aligned = self.jumped(m, a);
            return;
        }
        while steps != 0 {
            let (m, a) = JUMP_POW2[steps.trailing_zeros() as usize];
            self.aligned = self.jumped(m, a);
            steps &= steps - 1;
        }
    }

    /// Mirrors Java's unbounded `nextInt()`.
    pub fn next_i32(&mut self) -> i32 {
        i32::from_ne_bytes(self.next_bits(32).to_ne_bytes())
    }

    /// Mirrors Java's `nextInt(bound)` for a strictly positive bound.
    ///
    /// # Panics
    ///
    /// Panics if `bound <= 0`, as the JDK method does.
    #[inline]
    pub fn next_i32_bound(&mut self, bound: i32) -> i32 {
        assert!(bound > 0, "bound must be positive");

        if bound <= 64 {
            return self.next_i32_fast_bound(&FastBound::new(bound));
        }
        if (bound & -bound) == bound {
            return i32::try_from(((i64::from(bound)) * i64::from(self.next_bits(31))) >> 31)
                .unwrap_or_default();
        }

        loop {
            let bits = i32::try_from(self.next_bits(31)).unwrap_or_default();
            let value = bits % bound;
            // Java performs this expression in wrapping signed 32-bit math.
            if bits.wrapping_sub(value).wrapping_add(bound - 1) >= 0 {
                return value;
            }
        }
    }

    /// `nextInt(bound)` with a caller-precomputed [`FastBound`], for loops
    /// that draw many values against the same bound.
    #[inline]
    pub(crate) fn next_i32_fast_bound(&mut self, fast: &FastBound) -> i32 {
        let bound = fast.bound;
        #[cfg(target_arch = "wasm32")]
        if (bound & -bound) == bound {
            return i32::try_from(((i64::from(bound)) * i64::from(self.next_bits(31))) >> 31)
                .unwrap_or_default();
        }
        loop {
            let bits = self.next_bits(31);
            if bits < fast.limit {
                #[allow(clippy::cast_sign_loss, clippy::cast_possible_wrap)]
                return fast_rem_u32(bits, bound as u32, fast.magic) as i32;
            }
        }
    }

    /// Consume the maze's ignored `nextInt(4)`, `nextInt(3)`, and
    /// `nextInt(2)` draws without serially computing their unused values.
    /// Only the middle bound can reject a draw; in that case use the
    /// original sequence from the untouched state, including all retries.
    pub(crate) fn skip_maze_direction_draws(&mut self) {
        let second = self.jumped(MULTIPLIER_2, ADDEND_2);
        if second >> 33 < 2_147_483_646 {
            self.aligned = self.jumped(MULTIPLIER_3, ADDEND_3);
        } else {
            self.next_i32_bound(4);
            self.next_i32_bound(3);
            self.next_i32_bound(2);
        }
    }

    /// Draws one canonical `nextFloat()` per cell and stores `draw < fill`,
    /// returning how many cells came up filled. The eight-step jump-ahead
    /// constants break the LCG's serial dependency chain so eight draws
    /// compute in parallel; the emitted stream is bit-identical to calling
    /// [`Self::next_f32`] once per cell.
    pub(crate) fn fill_f32_below(&mut self, cells: &mut [bool], fill: f32) -> i32 {
        self.fill_f32_below_impl::<true>(cells, fill)
    }

    /// Fill without reducing the population when the caller will smooth the
    /// cells and count only the final patch. Draws and stored cells are exact.
    #[cfg(test)]
    pub(crate) fn fill_f32_below_uncounted(&mut self, cells: &mut [bool], fill: f32) {
        self.fill_f32_below_impl::<false>(cells, fill);
    }

    /// Eight interleaved streams for the packed and unpacked terrain fills.
    #[inline]
    fn fill_lanes(&self) -> [u64; 8] {
        std::array::from_fn(|i| {
            let (m, a) = JUMP_32[i];
            self.jumped(m, a)
        })
    }

    // Scaling by a power of two is exact. Testing the integer sample against
    // this ceiling is equivalent to comparing the Java float with `fill`.
    // Saturating float-to-integer conversion maps negative fills and NaN to 0.
    #[inline]
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    fn fill_threshold(fill: f32) -> u64 {
        ((fill * 16_777_216.0_f32).ceil() as u32)
            .min(1 << 24)
            .into()
    }

    fn fill_f32_below_impl<const COUNT: bool>(&mut self, cells: &mut [bool], fill: f32) -> i32 {
        let mut filled = 0_i32;
        let (chunks, remainder) = cells.as_chunks_mut::<8>();
        let threshold = Self::fill_threshold(fill).saturating_mul(1 << 40);
        let mut lanes = self.fill_lanes();
        for chunk in chunks {
            self.aligned = lanes[7];
            for (cell, lane) in chunk.iter_mut().zip(&mut lanes) {
                *cell = *lane < threshold;
                *lane = lane.wrapping_mul(MULTIPLIER_8).wrapping_add(ADDEND_8 << 16);
                if COUNT {
                    filled += i32::from(*cell);
                }
            }
        }
        for cell in remainder {
            *cell = self.next_f32() < fill;
            if COUNT {
                filled += i32::from(*cell);
            }
        }
        filled
    }

    /// Draws one canonical `nextFloat()` per cell directly into bit-packed
    /// `u64` rows (`width` bits per row, `1..=64`), returning the filled cell
    /// count. Uses 8-lane jump-ahead across row boundaries with zero temporary
    /// `Vec<bool>` allocation or pack pass.
    pub(crate) fn fill_f32_below_bits(&mut self, rows: &mut [u64], width: usize, fill: f32) -> i32 {
        self.fill_f32_below_bits_impl::<true>(rows, width, fill)
    }

    /// Uncounted form of [`Self::fill_f32_below_bits`] for smoothed patches.
    pub(crate) fn fill_f32_below_bits_uncounted(
        &mut self,
        rows: &mut [u64],
        width: usize,
        fill: f32,
    ) {
        self.fill_f32_below_bits_impl::<false>(rows, width, fill);
    }

    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_possible_wrap,
        clippy::cast_sign_loss,
        clippy::too_many_lines
    )]
    fn fill_f32_below_bits_impl<const COUNT: bool>(
        &mut self,
        rows: &mut [u64],
        width: usize,
        fill: f32,
    ) -> i32 {
        debug_assert!((1..=64).contains(&width));
        let total = rows
            .len()
            .checked_mul(width)
            .expect("patch cell count overflows usize");
        if total == 0 {
            return 0;
        }
        let row_mask = if width == 64 {
            u64::MAX
        } else {
            (1_u64 << width) - 1
        };
        let threshold = Self::fill_threshold(fill);

        #[cfg(target_arch = "aarch64")]
        if !COUNT && total >= 256 && threshold < (1 << 24) {
            terrain_neon::fill(self, rows, width, threshold, row_mask);
            return 0;
        }

        #[cfg(target_arch = "x86_64")]
        {
            let mut state = self.state();
            if let Some(filled) = crate::patch_simd::try_fill_f32_below_bits_x86::<COUNT>(
                &mut state, rows, width, threshold,
            ) {
                self.set_state(state);
                return filled;
            }
        }

        let mut filled = 0_i32;
        let mut row_idx = 0_usize;
        let mut col = 0_usize;
        let mut cur_row = 0_u64;
        let chunks = total / 8;
        let rem = total % 8;

        // The 24-bit sample occupies bits 40..64 of an aligned state.
        // Even the largest aligned state is strictly below u64::MAX.
        let threshold = threshold.saturating_mul(1 << 40);
        let mut lanes = self.fill_lanes();
        for _ in 0..chunks {
            self.aligned = lanes[7];
            let mut byte = 0_u64;
            for (i, lane) in lanes.iter_mut().enumerate() {
                byte |= u64::from(*lane < threshold) << i;
                *lane = lane.wrapping_mul(MULTIPLIER_8).wrapping_add(ADDEND_8 << 16);
            }
            if COUNT {
                filled += byte.count_ones() as i32;
            }
            if width >= 8 {
                cur_row |= byte << col;
                col += 8;
                if col >= width {
                    rows[row_idx] = cur_row & row_mask;
                    row_idx += 1;
                    col -= width;
                    cur_row = if col > 0 { byte >> (8 - col) } else { 0 };
                }
            } else {
                let mut pending = byte;
                let mut pending_bits = 8_usize;
                while pending_bits > 0 {
                    let take = (width - col).min(pending_bits);
                    let take_mask = (1_u64 << take) - 1;
                    cur_row |= (pending & take_mask) << col;
                    pending >>= take;
                    pending_bits -= take;
                    col += take;
                    if col == width {
                        rows[row_idx] = cur_row;
                        row_idx += 1;
                        cur_row = 0;
                        col = 0;
                    }
                }
            }
        }
        for _ in 0..rem {
            self.aligned = self.jumped(MULTIPLIER, ADDEND);
            let bit = u64::from(self.aligned < threshold);
            if COUNT {
                filled += bit as i32;
            }
            cur_row |= bit << col;
            col += 1;
            if col == width {
                rows[row_idx] = cur_row & row_mask;
                row_idx += 1;
                cur_row = 0;
                col = 0;
            }
        }
        debug_assert_eq!(row_idx, rows.len());
        debug_assert_eq!(col, 0);
        filled
    }

    /// Mirrors Java's `nextLong()` including sign-extension of its low word.
    #[inline]
    pub fn next_i64(&mut self) -> i64 {
        let (first, second) = self.next_pair();
        let high = (first & 0xFFFF_FFFF_0000_0000).cast_signed();
        high.wrapping_add(second.cast_signed() >> 32)
    }

    /// Mirrors Java's `nextFloat()` with a single 24-bit draw.
    #[allow(clippy::cast_precision_loss)] // Java deliberately rounds this 24-bit value to float.
    pub fn next_f32(&mut self) -> f32 {
        self.next_bits(24) as f32 / 16_777_216.0_f32
    }

    pub(crate) const fn from_raw_state(state: u64) -> Self {
        Self {
            aligned: state << 16,
        }
    }

    /// Selects an index using Shattered's ordered `Random.chances(float[])`.
    #[inline]
    pub(crate) fn chances(&mut self, weights: &[f32]) -> Option<usize> {
        let n = weights.len();
        if n <= 16 {
            let mut prefix = [0.0_f32; 16];
            let mut sum = 0.0_f32;
            for (slot, &weight) in prefix.iter_mut().zip(weights.iter()) {
                sum += weight.max(0.0);
                *slot = sum;
            }
            if sum <= 0.0 {
                return None;
            }
            let value = self.next_f32() * sum;
            for (index, &p) in prefix[..n].iter().enumerate() {
                if value < p {
                    return Some(index);
                }
            }
            return None;
        }
        let mut sum = 0.0_f32;
        for weight in weights {
            sum += weight.max(0.0);
        }
        if sum <= 0.0 {
            return None;
        }

        let value = self.next_f32() * sum;
        sum = 0.0;
        for (index, weight) in weights.iter().enumerate() {
            sum += weight.max(0.0);
            if value < sum {
                return Some(index);
            }
        }
        None
    }

    /// Mirrors Java's `nextBoolean()`.
    pub fn next_bool(&mut self) -> bool {
        self.next_bits(1) != 0
    }
}

/// Precomputed division-free reciprocal for repeated `nextInt(bound)` draws
/// against one bound. The rejection limit depends only on the bound.
pub(crate) struct FastBound {
    pub(crate) bound: i32,
    pub(crate) magic: u64,
    pub(crate) limit: u32,
}

impl FastBound {
    /// # Panics
    ///
    /// Panics if `bound <= 0`, matching `nextInt(bound)`.
    #[inline]
    pub(crate) fn new(bound: i32) -> Self {
        assert!(bound > 0, "bound must be positive");
        #[allow(clippy::cast_sign_loss)]
        let (magic, limit) = if bound <= 64 {
            SMALL_BOUNDS[bound as usize]
        } else {
            Self::params(bound.unsigned_abs())
        };
        Self {
            bound,
            magic,
            limit,
        }
    }

    const fn params(divisor: u32) -> (u64, u32) {
        // Native fast_rem takes the high half of (bits * magic) * divisor.
        // For a power of two Java wants (bits * divisor) >> 31. Since bits
        // is only 31 bits, scaling by 2^33 before the high multiply is exact.
        // Thus a shuffle needs no branch at every power-of-two boundary.
        let magic = if divisor.is_power_of_two() {
            1 << 33
        } else {
            bound_magic(divisor as u64)
        };
        let limit = (1_u32 << 31) - ((1_u32 << 31) % divisor);
        (magic, limit)
    }
}

/// Shattered Pixel Dungeon's MX3 pre-scramble for deliberately seeded RNGs.
#[must_use]
pub const fn scramble_seed(seed: i64) -> i64 {
    let mut value = u64::from_ne_bytes(seed.to_ne_bytes());
    value ^= value >> 32;
    value = value.wrapping_mul(MX3_MULTIPLIER);
    value ^= value >> 29;
    value = value.wrapping_mul(MX3_MULTIPLIER);
    value ^= value >> 32;
    value = value.wrapping_mul(MX3_MULTIPLIER);
    value ^= value >> 29;
    i64::from_ne_bytes(value.to_ne_bytes())
}

const INLINE_RNG_CAP: usize = 8;

/// A deterministic equivalent of `com.watabou.utils.Random`'s generator stack.
///
/// The real game keeps an unseeded base generator. Seed-finding code must never
/// depend on it, so this type starts with one explicit deterministic base seed.
///
/// The active generator lives directly in field 0 (`active`) so every RNG draw
/// accesses it with zero branching or stack indexing; `push`/`pop` spill
/// suspended parent generators into `saved`/`overflow`.
#[derive(Clone)]
pub struct RandomStack {
    active: JavaRandom,
    /// Map scouting retains painter order for spatial hash-table lookups.
    pub(crate) record_room_order: bool,
    /// Search-only mode skips purely cosmetic decoration and trace allocations
    /// whose outcomes never affect world items, rooms, feelings, or RNG state.
    pub(crate) skip_cosmetics: bool,
    pub(crate) trinket: crate::trinkets::TrinketEffects,
    saved: [JavaRandom; INLINE_RNG_CAP],
    saved_len: u8,
    overflow: Vec<JavaRandom>,
}

impl std::fmt::Debug for RandomStack {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let mut active: Vec<&JavaRandom> =
            self.saved[..usize::from(self.saved_len)].iter().collect();
        active.extend(&self.overflow);
        active.push(&self.active);
        f.debug_struct("RandomStack")
            .field("record_room_order", &self.record_room_order)
            .field("skip_cosmetics", &self.skip_cosmetics)
            .field("trinket", &self.trinket)
            .field("generators", &active)
            .finish()
    }
}

impl RandomStack {
    /// Set the run's +3 generation profile after brewing. Child RNG streams
    /// inherit it; callers must use a fresh stack for each dungeon run.
    pub fn equip_trinket(&mut self, selected: Option<crate::catalog::ItemId>, dungeon_seed: i64) {
        self.trinket = crate::trinkets::TrinketEffects::new(selected, dungeon_seed);
    }

    /// Creates a stack with a deterministic base generator.
    #[must_use]
    pub fn with_base_seed(base_seed: i64) -> Self {
        Self {
            active: JavaRandom::new(base_seed),
            record_room_order: false,
            skip_cosmetics: false,
            trinket: crate::trinkets::TrinketEffects::default(),
            saved: [const { JavaRandom::new(0) }; INLINE_RNG_CAP],
            saved_len: 0,
            overflow: Vec::new(),
        }
    }

    #[inline]
    pub(crate) fn top_raw_state(&self) -> u64 {
        self.active.state()
    }

    pub(crate) fn with_top_raw_state(state: u64) -> Self {
        let mut stack = Self::with_base_seed(0);
        stack.saved[0] = stack.active.clone();
        stack.saved_len = 1;
        stack.active = JavaRandom::from_raw_state(state);
        stack
    }

    /// Pushes the same generator as Shattered's `Random.pushGenerator(seed)`.
    #[inline]
    pub fn push(&mut self, seed: i64) {
        let prev = std::mem::replace(&mut self.active, JavaRandom::new(scramble_seed(seed)));
        let len = usize::from(self.saved_len);
        // pop() always drains the overflow before freeing an inline slot.
        if len < INLINE_RNG_CAP {
            self.saved[len] = prev;
            self.saved_len += 1;
        } else {
            self.overflow.push(prev);
        }
    }

    /// Removes the current seeded generator.
    ///
    /// # Panics
    ///
    /// Panics when asked to remove the last/base generator. The game reports a
    /// runtime exception for the same programming error.
    #[inline]
    pub fn pop(&mut self) {
        if let Some(prev) = self.overflow.pop() {
            self.active = prev;
        } else {
            assert!(self.saved_len > 0, "cannot pop the base RNG");
            self.saved_len -= 1;
            self.active = self.saved[usize::from(self.saved_len)].clone();
        }
    }

    /// Direct access to the active generator so tight draw loops can skip the
    /// per-draw stack lookup. The mutable borrow freezes the stack while it
    /// lives, so push/pop discipline cannot be violated mid-loop.
    #[inline]
    pub(crate) fn current_generator(&mut self) -> &mut JavaRandom {
        &mut self.active
    }

    /// Mirrors Shattered's `Random.Int()`.
    #[inline]
    pub fn int(&mut self) -> i32 {
        self.active.next_i32()
    }

    /// Mirrors Shattered's forgiving `Random.Int(max)` behavior.
    #[inline]
    pub fn int_bound(&mut self, max: i32) -> i32 {
        if max <= 0 {
            0
        } else {
            self.active.next_i32_bound(max)
        }
    }

    /// Mirrors Shattered's `Random.Int(min, max)` behavior.
    #[inline]
    pub fn int_between(&mut self, min: i32, max: i32) -> i32 {
        min.wrapping_add(self.int_bound(max.wrapping_sub(min)))
    }

    /// Mirrors Shattered's inclusive `Random.IntRange(min, max)` behavior.
    #[inline]
    pub fn int_range(&mut self, min: i32, max: i32) -> i32 {
        min.wrapping_add(self.int_bound(max.wrapping_sub(min).wrapping_add(1)))
    }

    /// Mirrors Shattered's `Random.Long()`.
    #[inline]
    pub fn long(&mut self) -> i64 {
        self.active.next_i64()
    }

    /// Mirrors Shattered's intentionally modulo-biased `Random.Long(max)`.
    #[inline]
    pub fn long_bound(&mut self, max: i64) -> i64 {
        let mut result = self.long();
        if result < 0 {
            result = result.wrapping_add(i64::MAX);
        }
        result % max
    }

    /// Mirrors Shattered's `Random.Float()`.
    #[inline]
    pub fn float(&mut self) -> f32 {
        self.active.next_f32()
    }

    /// Raw 24-bit integer draw behind `Random.Float()` (`0..16_777_216`).
    #[inline]
    pub(crate) fn next_f32_bits(&mut self) -> u32 {
        self.active.next_bits(24)
    }

    /// Mirrors Shattered's `Random.Float(max)`.
    #[inline]
    pub fn float_bound(&mut self, max: f32) -> f32 {
        self.float() * max
    }

    /// Mirrors Shattered's `Random.Float(min, max)`.
    #[inline]
    pub fn float_between(&mut self, min: f32, max: f32) -> f32 {
        min + self.float_bound(max - min)
    }

    /// Mirrors Shattered's triangular `Random.NormalFloat(min, max)`.
    #[inline]
    #[allow(clippy::manual_midpoint)] // Preserve Java's exact operation order.
    pub fn normal_float(&mut self, min: f32, max: f32) -> f32 {
        let range = max - min;
        let first = self.float_bound(range);
        let second = self.float_bound(range);
        min + (first + second) / 2.0
    }

    /// Mirrors Shattered's triangular inclusive integer distribution.
    #[inline]
    #[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)] // Java casts both ways.
    pub fn normal_int_range(&mut self, min: i32, max: i32) -> i32 {
        let (first, second) = self.active.next_pair();
        // Both 24-bit samples are exactly representable. Converting their
        // integer sum once rounds exactly like adding the two Java floats.
        // The scale factors 2^-24 and 1/2 cannot underflow or overflow here.
        let sum = ((first >> 40) + (second >> 40)) as u32;
        let width = max.wrapping_sub(min).wrapping_add(1) as f32;
        let result = (sum as f32 * width) * (1.0 / 33_554_432.0);
        min.wrapping_add(result as i32)
    }

    /// Mirrors Shattered's inverse-triangular inclusive integer distribution.
    #[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)] // Java casts both ways.
    pub fn inverse_normal_int_range(&mut self, min: i32, max: i32) -> i32 {
        let first = self.float();
        let second = self.float();
        let selected = if (first - 0.5).abs() >= (second - 0.5).abs() {
            first
        } else {
            second
        };
        let width = max.wrapping_sub(min).wrapping_add(1) as f32;
        min.wrapping_add((selected * width) as i32)
    }

    /// Selects an index using Shattered's ordered `Random.chances(float[])`.
    #[inline]
    pub fn chances(&mut self, weights: &[f32]) -> Option<usize> {
        self.active.chances(weights)
    }

    /// Mirrors Shattered's forward Fisher-Yates array shuffle overloads.
    pub fn shuffle_array<T>(&mut self, values: &mut [T]) {
        for index in 0..values.len().saturating_sub(1) {
            let remaining = values.len() - index;
            let Ok(remaining) = i32::try_from(remaining) else {
                return;
            };
            let offset = self.int_bound(remaining);
            let other = index + usize::try_from(offset).unwrap_or_default();
            values.swap(index, other);
        }
    }

    /// Mirrors `Collections.shuffle(list, currentGenerator)`, which uses the
    /// reverse Fisher-Yates form and therefore produces a different ordering.
    pub fn shuffle_list<T>(&mut self, values: &mut [T]) {
        if values.len() < 2 {
            return;
        }
        for length in (3..=values.len()).rev() {
            let Ok(bound) = i32::try_from(length) else {
                return;
            };
            let other = usize::try_from(self.int_bound(bound)).unwrap_or_default();
            values.swap(length - 1, other);
        }
        // The last nextInt(2) always takes exactly the top bit.
        values.swap(1, self.active.next_bits(1) as usize);
    }
}

/// Returns the deterministic per-depth RNG seed used by the game.
#[must_use]
pub fn seed_for_depth(dungeon_seed: i64, depth: u32, branch: u32) -> i64 {
    let look_ahead = u64::from(depth) + 30 * u64::from(branch);
    after_longs(dungeon_seed, look_ahead).next_i64()
}

/// Depth seeds and private category draws both skip a number of Java longs
/// from a freshly pushed generator. Most jumps fit the same small table.
#[inline]
pub(crate) fn after_longs(seed: i64, count: u64) -> JavaRandom {
    let mut random = JavaRandom::new(scramble_seed(seed));
    if let Ok(index) = usize::try_from(count)
        && let Some(&(m, a)) = DEPTH_PAIR_JUMP.get(index)
    {
        random.aligned = random.jumped(m, a);
    } else {
        random.advance(count.wrapping_mul(2));
    }
    random
}

/// Incremental branch-0 per-depth seed stream that computes each requested
/// increasing depth in O(1) LCG steps without recomputing from depth 0.
#[derive(Clone, Debug)]
pub(crate) struct DepthSeedStream {
    rng: JavaRandom,
    next_depth: u32,
}

impl DepthSeedStream {
    #[must_use]
    pub(crate) fn new(dungeon_seed: i64) -> Self {
        Self {
            rng: JavaRandom::new(scramble_seed(dungeon_seed)),
            next_depth: 0,
        }
    }

    pub(crate) fn next_for_depth(&mut self, depth: u32) -> i64 {
        debug_assert!(depth >= self.next_depth);
        let skip = depth - self.next_depth;
        if skip > 0 {
            if let Some(&(m, a)) = DEPTH_PAIR_JUMP.get(skip as usize) {
                self.rng.aligned = self.rng.jumped(m, a);
            } else {
                self.rng.advance(u64::from(skip) * 2);
            }
        }
        self.next_depth = depth + 1;
        self.rng.next_i64()
    }
}

#[cfg(test)]
mod aligned_tests;

#[cfg(test)]
mod tests {
    use super::{JavaRandom, RandomStack, scramble_seed, seed_for_depth};

    #[test]
    fn java_random_matches_openjdk_reference_vector_for_seed_zero() {
        let mut random = JavaRandom::new(0);
        assert_eq!(random.next_i32(), -1_155_484_576);
        assert_eq!(random.next_i32(), -723_955_400);
        assert_eq!(random.next_i64(), 4_437_113_781_045_784_766);
        assert_eq!(random.next_f32().to_bits(), 1_059_270_089);
    }

    #[test]
    fn bounded_java_random_matches_openjdk_reference_vector() {
        let mut random = JavaRandom::new(0x1234_5678_9ABC_DEF0_i64);
        let actual: Vec<i32> = [1, 2, 3, 7, 16, 31, 100, 1_073_741_825]
            .into_iter()
            .map(|bound| random.next_i32_bound(bound))
            .collect();
        assert_eq!(actual, [0, 0, 1, 2, 12, 25, 88, 595_637_773]);
    }

    #[test]
    fn shattered_scramble_uses_wrapping_unsigned_mx3_math() {
        assert_eq!(scramble_seed(0), 0);
        assert_eq!(scramble_seed(1), 511_322_238_924_462_111);
        assert_eq!(scramble_seed(-1), -7_581_867_460_419_221_002);
    }

    #[test]
    fn generator_stack_restores_parent_state() {
        let mut stack = RandomStack::with_base_seed(42);
        let first = stack.long();
        stack.push(99);
        let nested = stack.long();
        stack.pop();
        let second = stack.long();

        let mut reference = JavaRandom::new(42);
        assert_eq!(first, reference.next_i64());
        assert_eq!(second, reference.next_i64());

        let mut nested_reference = JavaRandom::new(scramble_seed(99));
        assert_eq!(nested, nested_reference.next_i64());

        // Exercise transitions across the inline-to-overflow boundary.
        let mut deep = RandomStack::with_base_seed(7);
        for level in 1_i64..=12 {
            deep.push(level * 17);
            let mut expected = JavaRandom::new(scramble_seed(level * 17));
            assert_eq!(deep.int(), expected.next_i32());
        }
        for level in (1_i64..=12).rev() {
            let mut expected = JavaRandom::new(scramble_seed(level * 17));
            let _ = expected.next_i32();
            assert_eq!(deep.int(), expected.next_i32());
            deep.pop();
        }
        let mut base = JavaRandom::new(7);
        assert_eq!(deep.int(), base.next_i32());
    }

    #[test]
    fn depth_seeds_are_stable() {
        assert_eq!(seed_for_depth(0, 1, 0), 4_437_113_781_045_784_766);
        assert_eq!(seed_for_depth(1, 1, 0), 5_214_745_486_231_521_494);
        assert_eq!(seed_for_depth(1, 5, 0), -8_947_671_207_897_652_788);
        assert_eq!(seed_for_depth(1, 1, 1), -4_130_634_971_943_404_754);
    }

    #[test]
    fn chances_uses_java_float_precision_and_order() {
        let mut stack = RandomStack::with_base_seed(0);
        stack.push(1234);
        let picks: Vec<usize> = (0..8)
            .map(|_| stack.chances(&[1.0, 2.0, 3.0]).unwrap())
            .collect();
        assert_eq!(picks, [2, 1, 2, 1, 2, 1, 2, 2]);
    }

    #[test]
    fn list_and_array_shuffle_match_their_distinct_java_algorithms() {
        let expected_list = [2, 4, 0, 9, 8, 7, 3, 1, 5, 6];
        let expected_array = [6, 0, 3, 1, 5, 2, 9, 7, 4, 8];

        let mut list_stack = RandomStack::with_base_seed(0);
        list_stack.push(42);
        let mut list = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9];
        list_stack.shuffle_list(&mut list);
        assert_eq!(list, expected_list);

        let mut array_stack = RandomStack::with_base_seed(0);
        array_stack.push(42);
        let mut array = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9];
        array_stack.shuffle_array(&mut array);
        assert_eq!(array, expected_array);
    }

    #[test]
    fn advance_and_depth_seed_stream_match_step_by_step_lcg() {
        for seed in [0_i64, 1, -1, 42, 0x1234_5678_9ABC_DEF0] {
            for steps in [0_u64, 1, 2, 3, 7, 15, 31, 64, 127, 255, 1024] {
                let mut jumped = JavaRandom::new(seed);
                jumped.advance(steps);
                let mut stepped = JavaRandom::new(seed);
                for _ in 0..steps {
                    stepped.next_bits(1);
                }
                assert_eq!(jumped, stepped, "seed {seed}, steps {steps}");
            }

            let mut private = JavaRandom::new(scramble_seed(seed));
            for count in 0..=65 {
                assert_eq!(super::after_longs(seed, count), private, "count {count}");
                private.next_i64();
            }

            let mut stream = super::DepthSeedStream::new(seed);
            for depth in [
                1_u32, 2, 3, 4, 6, 7, 8, 9, 11, 12, 13, 14, 16, 17, 18, 19, 20, 21, 24,
            ] {
                assert_eq!(
                    stream.next_for_depth(depth),
                    seed_for_depth(seed, depth, 0),
                    "seed {seed}, depth {depth}"
                );
            }
        }
    }
}

#[cfg(test)]
mod fill_differential_tests {
    use super::JavaRandom;

    #[test]
    fn counted_and_uncounted_fills_preserve_scalar_values_and_state() {
        let fills = [
            -1.0,
            0.0,
            f32::MIN_POSITIVE,
            0.03,
            f32::from_bits(0.5_f32.to_bits() - 1),
            0.5,
            f32::from_bits(0.5_f32.to_bits() + 1),
            0.83,
            1.0,
            2.0,
            f32::NAN,
        ];
        let mut seeds = JavaRandom::new(20_260_912);
        for length in (0..=65).chain([127, 128, 129, 511, 512, 513]) {
            for fill in fills {
                for _ in 0..8 {
                    let initial = JavaRandom::new(seeds.next_i64());
                    let mut scalar = initial.clone();
                    let expected: Vec<_> = (0..length).map(|_| scalar.next_f32() < fill).collect();
                    let mut counted = initial.clone();
                    let mut cells = vec![false; length];
                    let count = counted.fill_f32_below(&mut cells, fill);
                    assert_eq!(cells, expected, "counted length {length}, fill {fill}");
                    assert_eq!(
                        count,
                        i32::try_from(expected.iter().filter(|&&cell| cell).count()).unwrap()
                    );
                    assert_eq!(counted, scalar);
                    let mut uncounted = initial;
                    cells.fill(true);
                    uncounted.fill_f32_below_uncounted(&mut cells, fill);
                    assert_eq!(cells, expected, "uncounted length {length}, fill {fill}");
                    assert_eq!(uncounted, scalar);
                }
            }
        }
    }
}

#[cfg(test)]
mod maze_draw_tests {
    use super::{ADDEND_2, JavaRandom, MASK, MULTIPLIER_2};

    fn compare(seed: i64) {
        let mut actual = JavaRandom::new(seed);
        let mut expected = actual.clone();
        actual.skip_maze_direction_draws();
        expected.next_i32_bound(4);
        expected.next_i32_bound(3);
        expected.next_i32_bound(2);
        assert_eq!(actual, expected, "seed {seed}");
    }

    #[test]
    fn ignored_maze_draws_preserve_rejection_and_state() {
        const INVERSE: u64 = 254_681_119_335_897;
        for (seed, bits) in [
            (3_849_228_151_867, 2_147_483_645),
            (42_708_791_094_331, 2_147_483_646),
            (81_481_411_882_043, 2_147_483_647),
        ] {
            let mut probe = JavaRandom::new(seed);
            probe.next_i32_bound(4);
            assert_eq!(probe.next_bits(31), bits);
            compare(seed);
        }
        // Invert two LCG transitions to cover both sides of Int(3)'s
        // rejection boundary with several low-bit patterns.
        assert_eq!(MULTIPLIER_2.wrapping_mul(INVERSE) & MASK, 1);
        for bits in [2_147_483_645_u64, 2_147_483_646, 2_147_483_647] {
            for low in [0, 1, 65_535, 65_536, 131_071] {
                let second = (bits << 17) | low;
                let state = second.wrapping_sub(ADDEND_2).wrapping_mul(INVERSE) & MASK;
                let mut actual = JavaRandom::from_raw_state(state);
                let mut expected = actual.clone();
                actual.skip_maze_direction_draws();
                expected.next_i32_bound(4);
                expected.next_i32_bound(3);
                expected.next_i32_bound(2);
                assert_eq!(actual, expected, "bits {bits}, low {low}");
            }
        }
        for seed in [0, 1, -1, i64::MIN, i64::MAX] {
            compare(seed);
        }
        let mut seeds = JavaRandom::new(20_260_912);
        for _ in 0..20_000 {
            compare(seeds.next_i64());
        }
    }
}

#[cfg(test)]
mod remainder_differential_tests {
    use super::{
        ADDEND, FastBound, JavaRandom, MASK, MULTIPLIER, RandomStack,
        wasm_bound_magic as bound_magic, wasm_fast_rem_u32 as fast_rem_u32,
    };

    fn compare_remainder(value: u32, divisor: u32) {
        let magic = bound_magic(u64::from(divisor));
        assert_eq!(
            fast_rem_u32(value, divisor, magic),
            value % divisor,
            "value {value}, divisor {divisor}"
        );
        // Keep the previous wide-product formulation as a second reference.
        let old_magic = (u64::MAX / u64::from(divisor)).wrapping_add(1);
        let low = old_magic.wrapping_mul(u64::from(value));
        let old = u32::try_from((u128::from(low) * u128::from(divisor)) >> 64).unwrap();
        assert_eq!(fast_rem_u32(value, divisor, magic), old);
    }

    #[test]
    fn reciprocal_remainders_match_division_at_boundaries_and_across_u32() {
        let mut random = JavaRandom::new(20_260_912);
        let mut divisors: Vec<u32> = (2..=128).collect();
        for power in 2..=31 {
            let value = 1_u32 << power;
            divisors.extend([value - 1, value, value + 1]);
        }
        divisors.extend([u32::MAX - 1, u32::MAX]);
        for _ in 0..4096 {
            divisors.push(u32::from_ne_bytes(random.next_i32().to_ne_bytes()).max(2));
        }
        for divisor in divisors {
            for value in [
                0,
                1,
                divisor - 1,
                divisor,
                divisor.saturating_add(1),
                (1_u32 << 31) - 1,
                1 << 31,
                (1 << 31) + 1,
                u32::MAX - 1,
                u32::MAX,
            ] {
                compare_remainder(value, divisor);
            }
            for multiple in [2, 3, 7, u32::MAX / divisor] {
                if let Some(value) = divisor.checked_mul(multiple) {
                    for neighbor in [value.saturating_sub(1), value, value.saturating_add(1)] {
                        compare_remainder(neighbor, divisor);
                    }
                }
            }
            for _ in 0..64 {
                compare_remainder(u32::from_ne_bytes(random.next_i32().to_ne_bytes()), divisor);
            }
        }
        // These require the negative-remainder correction with 31-bit inputs.
        for (value, divisor, expected) in [
            (2_147_483_645, 7, 6),
            (2_147_483_639, 10, 9),
            (2_147_483_646, 2_147_483_647, 2_147_483_646),
        ] {
            assert_eq!(
                fast_rem_u32(value, divisor, bound_magic(u64::from(divisor))),
                expected
            );
        }
    }

    fn reference_draw(random: &mut JavaRandom, bound: i32) -> i32 {
        assert!(bound > 0);
        if (bound & -bound) == bound {
            return i32::try_from((i64::from(bound) * i64::from(random.next_bits(31))) >> 31)
                .unwrap();
        }
        loop {
            let bits = i32::try_from(random.next_bits(31)).unwrap();
            let value = bits % bound;
            if bits.wrapping_sub(value).wrapping_add(bound - 1) >= 0 {
                return value;
            }
        }
    }

    fn reciprocal_draw(random: &mut JavaRandom, bound: i32) -> i32 {
        if (bound & -bound) == bound {
            return i32::try_from((i64::from(bound) * i64::from(random.next_bits(31))) >> 31)
                .unwrap();
        }
        let divisor = u32::try_from(bound).unwrap();
        let magic = bound_magic(u64::from(divisor));
        loop {
            let bits = random.next_bits(31);
            let value = i32::try_from(fast_rem_u32(bits, divisor, magic)).unwrap();
            if i32::try_from(bits)
                .unwrap()
                .wrapping_sub(value)
                .wrapping_add(bound - 1)
                >= 0
            {
                return value;
            }
        }
    }

    fn compare_draws(initial: &JavaRandom, bound: i32) {
        let mut expected = initial.clone();
        let mut actual = initial.clone();
        let mut fast = initial.clone();
        let mut alternate = initial.clone();
        let prepared = FastBound::new(bound);
        for _ in 0..8 {
            let value = reference_draw(&mut expected, bound);
            assert_eq!(reciprocal_draw(&mut alternate, bound), value);
            assert_eq!(alternate, expected);
            assert_eq!(actual.next_i32_bound(bound), value, "bound {bound}");
            assert_eq!(
                fast.next_i32_fast_bound(&prepared),
                value,
                "fast bound {bound}"
            );
            assert_eq!(actual, expected, "state for bound {bound}");
            assert_eq!(fast, expected, "fast state for bound {bound}");
        }
    }

    #[test]
    fn reciprocal_draws_preserve_java_rejection_and_complete_state() {
        const INVERSE: u64 = 246_154_705_703_781;
        assert_eq!(MULTIPLIER.wrapping_mul(INVERSE) & MASK, 1);
        let mut bounds: Vec<i32> = (1..=128).collect();
        for power in 2..=30 {
            let value = 1_i32 << power;
            bounds.extend([value - 1, value, value + 1]);
        }
        bounds.push(i32::MAX);
        let mut seeds = JavaRandom::new(20_260_912);
        for bound in bounds {
            let divisor = u64::try_from(bound).unwrap();
            let limit = (1_u64 << 31) - ((1_u64 << 31) % divisor);
            for bits in [0, 1, limit - 1, limit, limit + 1, (1_u64 << 31) - 1] {
                if bits >= 1 << 31 {
                    continue;
                }
                for low in [0, 1, 65_535, 65_536, 131_071] {
                    let next = (bits << 17) | low;
                    let state = next.wrapping_sub(ADDEND).wrapping_mul(INVERSE) & MASK;
                    compare_draws(&JavaRandom::from_raw_state(state), bound);
                }
            }
            for seed in [0, 1, -1, i64::MIN, i64::MAX] {
                compare_draws(&JavaRandom::new(seed), bound);
            }
            for _ in 0..256 {
                compare_draws(&JavaRandom::new(seeds.next_i64()), bound);
            }
        }
    }

    #[test]
    fn wrapped_shattered_ranges_preserve_zero_and_one_draw_cases() {
        for (min, max) in [
            (0_i32, i32::MAX),
            (i32::MIN, i32::MAX),
            (i32::MAX, i32::MIN),
            (i32::MAX, i32::MAX),
            (-10, -1),
            (1, 0),
        ] {
            for seed in [0, 1, -1, i64::MIN, i64::MAX] {
                let mut actual = RandomStack::with_base_seed(seed);
                let mut expected = JavaRandom::new(seed);
                let width = max.wrapping_sub(min).wrapping_add(1);
                let offset = if width <= 0 {
                    0
                } else {
                    reference_draw(&mut expected, width)
                };
                assert_eq!(actual.int_range(min, max), min.wrapping_add(offset));
                assert_eq!(actual.current_generator(), &expected);
            }
        }
    }

    #[test]
    fn fill_f32_below_bits_matches_scalar() {
        let fills = [
            -0.25_f32,
            0.0,
            f32::MIN_POSITIVE,
            0.15,
            0.5,
            0.999_999_9,
            1.0,
            1.5,
            f32::NAN,
        ];
        for width in [1_usize, 2, 3, 5, 7, 8, 9, 15, 16, 17, 31, 32, 41, 63, 64] {
            for height in [1_usize, 3, 7, 16, 63] {
                let fill = fills[(width + height) % fills.len()];
                let seed = i64::try_from(width * 997 + height * 31).unwrap();
                let mut expected_rng = JavaRandom::new(seed);
                let mut cells = vec![false; width * height];
                let expected_count = expected_rng.fill_f32_below(&mut cells, fill);

                let mut actual_rng = JavaRandom::new(seed);
                let mut rows = vec![0_u64; height];
                let actual_count = actual_rng.fill_f32_below_bits(&mut rows, width, fill);
                assert_eq!(actual_count, expected_count, "{width}x{height} fill={fill}");
                assert_eq!(actual_rng, expected_rng, "{width}x{height} rng state");
                for (y, &row) in rows.iter().enumerate() {
                    let mut unpacked = vec![false; width];
                    crate::bit_rows::unpack(row, &mut unpacked);
                    assert_eq!(
                        unpacked,
                        cells[y * width..(y + 1) * width],
                        "{width}x{height} row={y}"
                    );
                }

                let mut uncounted_rng = JavaRandom::new(seed);
                let mut rows2 = vec![0_u64; height];
                uncounted_rng.fill_f32_below_bits_uncounted(&mut rows2, width, fill);
                assert_eq!(rows2, rows, "{width}x{height} uncounted rows");
                assert_eq!(
                    uncounted_rng, expected_rng,
                    "{width}x{height} uncounted rng"
                );
            }
        }
    }

    #[test]
    fn fast_rem31_matches_u32_rem_across_bounds() {
        let mut rng = JavaRandom::new(0x1234_5678);
        let divisors: Vec<u32> = (3..=65_u32)
            .chain([99, 127, 255, 1000, 65535, (1 << 30) + 1, (1 << 31) - 1])
            .filter(|d| !d.is_power_of_two())
            .collect();
        let max_val = (1_u32 << 31) - 1;
        for d in divisors {
            let fast = super::FastRem31::new(d);
            for v in [
                0,
                1,
                d - 1,
                d,
                (d + 1).min(max_val),
                max_val - 2,
                max_val - 1,
                max_val,
                (max_val / d) * d,
                (max_val / d) * d - 1,
            ] {
                assert_eq!(fast.rem(v), v % d, "v={v} d={d}");
            }
            for _ in 0..128 {
                let v = rng.next_bits(31);
                assert_eq!(fast.rem(v), v % d, "v={v} d={d}");
            }
        }
    }
}
