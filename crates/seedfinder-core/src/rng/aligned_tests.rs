//! Compare optimized transitions with Java's right-aligned 48-bit state.

use super::{ADDEND, JavaRandom, MASK, MULTIPLIER, RandomStack};

fn step(state: &mut u64, bits: u32) -> u32 {
    *state = state.wrapping_mul(MULTIPLIER).wrapping_add(ADDEND) & MASK;
    u32::try_from(*state >> (48 - bits)).unwrap()
}

#[test]
fn mixed_draws_preserve_raw_state_and_sign_extension() {
    for raw in [0, 1, MASK, MASK - 1, u64::MAX, 0x1234_5678_9ABC_DEF0] {
        let mut expected = raw & MASK;
        let mut java = JavaRandom::from_raw_state(raw);
        assert_eq!(java.state(), expected);
        for bits in 1..=32 {
            assert_eq!(java.next_bits(bits), step(&mut expected, bits));
            assert_eq!(java.state(), expected);
            let high = i64::from(step(&mut expected, 32).cast_signed());
            let low = i64::from(step(&mut expected, 32).cast_signed());
            assert_eq!(java.next_i64(), (high << 32).wrapping_add(low));
            assert_eq!(java.state(), expected);
        }
        java.set_state(raw);
        assert_eq!(java.state(), raw & MASK);
    }
}

#[test]
fn reverse_shuffle_preserves_short_lists_and_last_draw() {
    let mut stack = RandomStack::with_base_seed(91);
    let mut java = JavaRandom::new(91);
    for length in [0, 1, 2, 3, 9, 32, 64, 65] {
        let mut expected = (0..length).collect::<Vec<_>>();
        let mut actual = expected.clone();
        for bound in (2..=length).rev() {
            let index = java.next_i32_bound(bound);
            expected.swap(
                usize::try_from(bound - 1).unwrap(),
                usize::try_from(index).unwrap(),
            );
        }
        stack.shuffle_list(&mut actual);
        assert_eq!(actual, expected);
        assert_eq!(stack.current_generator(), &java);
    }
}

#[test]
#[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation)]
fn normal_int_range_preserves_java_float_rounding() {
    let mut random = RandomStack::with_base_seed(42);
    let mut raw = random.top_raw_state();
    for (min, max) in [
        (0_i32, 0_i32),
        (1, 2),
        (-12, 18),
        (0, 65_535),
        (i32::MIN, i32::MAX),
        (i32::MAX, i32::MIN),
        (0, i32::MAX - 1),
        (0, i32::MAX),
    ] {
        let width = max.wrapping_sub(min).wrapping_add(1) as f32;
        for _ in 0..64 {
            let first = step(&mut raw, 24) as f32 / 16_777_216.0;
            let second = step(&mut raw, 24) as f32 / 16_777_216.0;
            let offset = ((first + second) * width / 2.0) as i32;
            assert_eq!(random.normal_int_range(min, max), min.wrapping_add(offset));
            assert_eq!(random.top_raw_state(), raw);
        }
    }
}
