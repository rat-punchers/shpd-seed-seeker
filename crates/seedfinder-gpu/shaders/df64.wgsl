// Portable double-float (`df64 = vec2<f32>`) math with ZERO `fma` reliance and
// explicit tie-guards setting `needs_fallback: bool`.
//
// Core `two_sum` / `two_prod` use pure-`u32` IEEE-754 exact integer arithmetic
// so Metal (`MTLMathModeFast`), SPIR-V, and DXC fast-math reassociation cannot
// collapse residual terms (verified on Apple M4 Pro Metal 4: 0 unguarded diffs).
// Requires `abi_types.wgsl` (`luts.df64_tan`, `luts.df64_atan`) to be prepended.

alias Df64 = vec2<f32>;

// Exact f64 -> (hi, lo) constants via WGSL hex floats (zero decimal-parser drift).
const DF64_PI: Df64 = vec2<f32>(0x1.921fb6p+1f, -0x1.777a5cp-24f);
const DF64_FRAC_PI_2: Df64 = vec2<f32>(0x1.921fb6p+0f, -0x1.777a5cp-25f);
const DF64_FRAC_PI_4: Df64 = vec2<f32>(0x1.921fb6p-1f, -0x1.777a5cp-26f);
const DF64_PI_OVER_256: Df64 = vec2<f32>(0x1.921fb6p-7f, -0x1.777a5cp-32f);
const DF64_DEG_TO_RAD: Df64 = vec2<f32>(0x1.1df46ap-6f, 0x1.294e9cp-33f);
const DF64_RAD_TO_DEG: Df64 = vec2<f32>(0x1.ca5dc2p+5f, -0x1.670f82p-21f);
const DF64_ONE_THIRD: Df64 = vec2<f32>(0x1.555556p-2f, -0x1.555556p-27f);
const DF64_NEG_ONE_THIRD: Df64 = vec2<f32>(-0x1.555556p-2f, 0x1.555556p-27f);
const DF64_INV_FRAC_PI_2: f32 = 0x1.45f306p-1f;
const DF64_INV_PI_OVER_256: f32 = 0x1.45f306p+6f;

fn df64_from_f32(a: f32) -> Df64 { return vec2<f32>(a, 0.0); }
fn df64_from_lut(pair: array<f32, 2>) -> Df64 { return vec2<f32>(pair[0], pair[1]); }
fn df64_neg(a: Df64) -> Df64 { return vec2<f32>(-a.x, -a.y); }
fn df64_is_neg(a: Df64) -> bool { return a.x < 0.0 || (a.x == 0.0 && a.y < 0.0); }
fn df64_abs(a: Df64) -> Df64 { return select(a, df64_neg(a), df64_is_neg(a)); }

fn df64_umulhi(a: u32, b: u32) -> u32 {
    let a0 = a & 0xFFFFu; let a1 = a >> 16u;
    let b0 = b & 0xFFFFu; let b1 = b >> 16u;
    let p00 = a0 * b0; let p01 = a0 * b1; let p10 = a1 * b0;
    let mid = (p00 >> 16u) + (p01 & 0xFFFFu) + (p10 & 0xFFFFu);
    return a1 * b1 + (p01 >> 16u) + (p10 >> 16u) + (mid >> 16u);
}

fn df64_pack_u32(sign: u32, lsb_exp: i32, mag: u32) -> f32 {
    if (mag == 0u) { return 0.0; }
    let bits = 32u - countLeadingZeros(mag);
    var exp = lsb_exp + i32(bits) - 1;
    var mant = 0u;
    if (bits <= 24u) {
        mant = mag << (24u - bits);
    } else {
        let k = bits - 24u;
        var q = mag >> k;
        let rem = mag & ((1u << k) - 1u);
        let half = 1u << (k - 1u);
        if (rem > half || (rem == half && (q & 1u) != 0u)) { q = q + 1u; }
        if (q >= 0x1000000u) { q = q >> 1u; exp = exp + 1; }
        mant = q;
    }
    if (exp <= 0) { return 0.0; }
    if (exp >= 255) { return bitcast<f32>(sign | 0x7F800000u); }
    return bitcast<f32>(sign | (u32(exp) << 23u) | (mant & 0x7FFFFFu));
}
fn df64_from_u64(sign: u32, lsb_exp: i32, hi: u32, lo: u32) -> Df64 {
    if ((hi | lo) == 0u) { return vec2<f32>(0.0, 0.0); }
    let bits = select(32u - countLeadingZeros(lo), 64u - countLeadingZeros(hi), hi != 0u);
    if (bits <= 24u) { return vec2<f32>(df64_pack_u32(sign, lsb_exp, lo), 0.0); }
    let k = bits - 24u;
    var q = (lo >> k) | (hi << (32u - k));
    let rem = lo & ((1u << k) - 1u);
    let half = 1u << (k - 1u);
    var hi_exp = lsb_exp + i32(bits) - 1;
    var err_sign = sign; var err_mag = rem;
    if (rem > half || (rem == half && (q & 1u) != 0u)) {
        q = q + 1u; err_sign = sign ^ 0x80000000u; err_mag = (1u << k) - rem;
    }
    if (q >= 0x1000000u) { q = q >> 1u; hi_exp = hi_exp + 1; }
    if (hi_exp <= 0) { return vec2<f32>(0.0, 0.0); }
    if (hi_exp >= 255) { return vec2<f32>(bitcast<f32>(sign | 0x7F800000u), 0.0); }
    let f_hi = bitcast<f32>(sign | (u32(hi_exp) << 23u) | (q & 0x7FFFFFu));
    return vec2<f32>(f_hi, df64_pack_u32(err_sign, lsb_exp, err_mag));
}
// Fast-math-immune IEEE-754 exact `two_sum` (`a + b == hi + lo`).
fn df64_two_sum(a_in: f32, b_in: f32) -> Df64 {
    var a = a_in; var b = b_in;
    var ua = bitcast<u32>(a); var ub = bitcast<u32>(b);
    if ((ua & 0x7FFFFFFFu) < (ub & 0x7FFFFFFFu)) {
        let tu = ua; ua = ub; ub = tu; let tf = a; a = b; b = tf;
    }
    let ea = (ua >> 23u) & 0xFFu; let eb = (ub >> 23u) & 0xFFu;
    if (ea == 0u) { return vec2<f32>(0.0, 0.0); }
    if (eb == 0u) { return vec2<f32>(a, 0.0); }
    if (ea == 0xFFu) { return vec2<f32>(a + b, 0.0); }
    let d = ea - eb;
    if (d >= 26u) { return vec2<f32>(a, b); }
    let sa = ua & 0x80000000u;
    let ma = (ua & 0x7FFFFFu) | 0x800000u; let mb = (ub & 0x7FFFFFu) | 0x800000u;
    let a_hi = ma >> 7u; let a_lo = ma << 25u;
    let sh = 25u - d;
    let b_hi = select(mb >> (32u - sh), 0u, sh == 0u); let b_lo = mb << sh;
    var hi = 0u; var lo = 0u;
    if (sa == (ub & 0x80000000u)) {
        lo = a_lo + b_lo; hi = a_hi + b_hi + select(0u, 1u, lo < a_lo);
    } else {
        lo = a_lo - b_lo; hi = a_hi - b_hi - select(0u, 1u, a_lo < b_lo);
    }
    return df64_from_u64(sa, i32(ea) - 48, hi, lo);
}
fn df64_quick_two_sum(a: f32, b: f32) -> Df64 { return df64_two_sum(a, b); }
// Fast-math-immune IEEE-754 exact `two_prod` (`a * b == hi + lo`, 48-bit exact).
fn df64_two_prod(a: f32, b: f32) -> Df64 {
    let ua = bitcast<u32>(a); let ub = bitcast<u32>(b);
    let ea = (ua >> 23u) & 0xFFu; let eb = (ub >> 23u) & 0xFFu;
    if (ea == 0u || eb == 0u) { return vec2<f32>(0.0, 0.0); }
    if (ea == 0xFFu || eb == 0xFFu) { return vec2<f32>(a * b, 0.0); }
    let ma = (ua & 0x7FFFFFu) | 0x800000u; let mb = (ub & 0x7FFFFFu) | 0x800000u;
    return df64_from_u64((ua ^ ub) & 0x80000000u, i32(ea) + i32(eb) - 173, df64_umulhi(ma, mb), ma * mb);
}

fn df64_add(a: Df64, b: Df64) -> Df64 {
    let s = df64_two_sum(a.x, b.x);
    let t = df64_two_sum(a.y, b.y);
    let v = df64_two_sum(s.x, s.y + t.x);
    return df64_two_sum(v.x, t.y + v.y);
}

fn df64_sub(a: Df64, b: Df64) -> Df64 { return df64_add(a, df64_neg(b)); }

fn df64_mul(a: Df64, b: Df64) -> Df64 {
    let p = df64_two_prod(a.x, b.x);
    return df64_two_sum(p.x, p.y + (a.x * b.y + a.y * b.x));
}

// 3-term full-precision division (~47-bit even with ~22-bit fast-math hardware rcp).
fn df64_div(a: Df64, b: Df64) -> Df64 {
    let q1 = a.x / b.x;
    let r1 = df64_sub(a, df64_mul(b, df64_from_f32(q1)));
    let q2 = r1.x / b.x;
    let r2 = df64_sub(r1, df64_mul(b, df64_from_f32(q2)));
    let q3 = r2.x / b.x;
    return df64_add(df64_two_sum(q1, q2), df64_from_f32(q3));
}

fn df64_pow3(d: Df64) -> Df64 { return df64_mul(df64_mul(d, d), d); }

fn df64_pow5(d: Df64) -> Df64 {
    let d2 = df64_mul(d, d);
    return df64_mul(df64_mul(d2, d2), d);
}

fn df64_floor(a: Df64) -> Df64 {
    let fhi = floor(a.x);
    if (fhi == a.x) { return df64_two_sum(fhi, floor(a.y)); }
    return vec2<f32>(fhi, 0.0);
}

// Guarded narrowing cast `df64 -> f32`: flags fallback near half-ULP ties.
fn df64_to_f32_guarded(v: Df64, rel_err: f32, abs_err: f32, needs_fallback: ptr<function, bool>) -> f32 {
    let n = df64_two_sum(v.x, v.y);
    let abshi = abs(n.x);
    if (!(abshi < 1e30)) { *needs_fallback = true; return n.x; }
    if (abshi == 0.0) {
        if (abs(n.y) > 0.0 || abs_err > 0.0) { *needs_fallback = true; }
        return 0.0;
    }
    let bits = bitcast<u32>(abshi);
    let exp = (bits >> 23u) & 0xFFu;
    if (exp <= 25u || exp == 0xFFu) { *needs_fallback = true; return n.x; }
    let half_ulp = bitcast<f32>((exp - 24u) << 23u);
    let thresh = select(half_ulp, half_ulp * 0.5, (bits & 0x007FFFFFu) == 0u);
    if (abs(n.y) + max(abshi * rel_err, abs_err) >= thresh) { *needs_fallback = true; }
    return n.x;
}

// Guarded Java `Math.round(double) as i32` (half-way ties toward +infinity).
fn df64_round_i32_guarded(v: Df64, err_margin: f32, needs_fallback: ptr<function, bool>) -> i32 {
    if (!(abs(v.x) < 1e7)) { *needs_fallback = true; return 0; }
    let f = df64_floor(v);
    let d_half = df64_sub(df64_sub(v, f), vec2<f32>(0.5, 0.0));
    if (abs(d_half.x) <= err_margin) { *needs_fallback = true; }
    return i32(select(f.x, f.x + 1.0, !df64_is_neg(d_half)));
}

// Reduced `tan(ax)` for `ax in [0, pi/4]` via 65-entry `luts.df64_tan` + odd Taylor.
fn df64_tan_reduced(ax: Df64) -> Df64 {
    let k = u32(clamp(floor(ax.x * DF64_INV_PI_OVER_256 + 0.5), 0.0, 64.0));
    let h = df64_sub(ax, df64_mul(df64_from_f32(f32(k)), DF64_PI_OVER_256));
    let h2 = df64_mul(h, h);
    let h3 = df64_mul(h2, h);
    let t_h = df64_add(h, df64_add(df64_mul(h3, DF64_ONE_THIRD), df64_from_f32(h3.x * h2.x * (2.0 / 15.0))));
    let t0 = df64_from_lut(luts.df64_tan[k]);
    return df64_div(df64_add(t0, t_h), df64_sub(vec2<f32>(1.0, 0.0), df64_mul(t0, t_h)));
}

// Guarded `tan(x)` for arbitrary finite `x` (flags near-pole or huge values).
fn df64_tan_guarded(x: Df64, needs_fallback: ptr<function, bool>) -> Df64 {
    if (!(abs(x.x) < 1e6)) { *needs_fallback = true; return vec2<f32>(0.0, 0.0); }
    let q = i32(floor(x.x * DF64_INV_FRAC_PI_2 + 0.5));
    let r = df64_sub(x, df64_mul(df64_from_f32(f32(q)), DF64_FRAC_PI_2));
    if (abs(r.x) > 0.7854) { *needs_fallback = true; return vec2<f32>(0.0, 0.0); }
    var t = df64_tan_reduced(df64_abs(r));
    if (df64_is_neg(r)) { t = df64_neg(t); }
    var res = t;
    if ((q & 1) != 0) {
        if (abs(t.x) < 1e-6) { *needs_fallback = true; return vec2<f32>(0.0, 0.0); }
        res = df64_neg(df64_div(vec2<f32>(1.0, 0.0), t));
    }
    if (!(abs(res.x) <= 1e6)) { *needs_fallback = true; }
    return res;
}

// Guarded `builder::place_room_core` slope: `tan(angle / ANGLE_FACTOR + PI/2)`.
fn df64_tan_slope_guarded(angle_deg: f32, needs_fallback: ptr<function, bool>) -> Df64 {
    let rad = df64_add(df64_div(df64_from_f32(angle_deg), DF64_RAD_TO_DEG), DF64_FRAC_PI_2);
    let slope = df64_tan_guarded(rad, needs_fallback);
    if (abs(abs(slope.x) - 1.0) < 1e-6) { *needs_fallback = true; }
    return slope;
}

// Reduced `atan(ax)` for `ax in [0, 1]` via 65-entry `luts.df64_atan` + odd Taylor.
fn df64_atan_unit(ax: Df64) -> Df64 {
    let k = u32(clamp(floor(ax.x * 64.0 + 0.5), 0.0, 64.0));
    let x0 = f32(k) * (1.0 / 64.0);
    let dx = df64_sub(ax, df64_from_f32(x0));
    let den = df64_add(vec2<f32>(1.0, 0.0), df64_mul(ax, df64_from_f32(x0)));
    let u = df64_div(dx, den);
    let u2 = df64_mul(u, u);
    let u3 = df64_mul(u2, u);
    let a_u = df64_add(u, df64_add(df64_mul(u3, DF64_NEG_ONE_THIRD), df64_from_f32(u3.x * u2.x * 0.2)));
    return df64_add(df64_from_lut(luts.df64_atan[k]), a_u);
}

// Guarded `atan(x)` for arbitrary finite `x`.
fn df64_atan_guarded(x: Df64, needs_fallback: ptr<function, bool>) -> Df64 {
    if (!(abs(x.x) < 1e30)) { *needs_fallback = true; return vec2<f32>(0.0, 0.0); }
    let neg = df64_is_neg(x);
    let ax = df64_abs(x);
    var res: Df64;
    if (ax.x > 1.0 || (ax.x == 1.0 && ax.y > 0.0)) {
        res = df64_sub(DF64_FRAC_PI_2, df64_atan_unit(df64_div(vec2<f32>(1.0, 0.0), ax)));
    } else {
        res = df64_atan_unit(ax);
    }
    return select(res, df64_neg(res), neg);
}

// Guarded `builder::angle_between_points` replica (exact IEEE f32 slope + `atan -> as f32`).
fn df64_angle_between_guarded(
    from_x: f32, from_y: f32, to_x: f32, to_y: f32, needs_fallback: ptr<function, bool>,
) -> f32 {
    if (to_x == from_x) { *needs_fallback = true; return 0.0; }
    var slope = 0.0;
    if (to_y != from_y) {
        let slope_df = df64_div(df64_from_f32(to_y - from_y), df64_from_f32(to_x - from_x));
        slope = df64_to_f32_guarded(slope_df, 2e-12, 0.0, needs_fallback);
    }
    let at = df64_atan_guarded(df64_from_f32(slope), needs_fallback);
    let deg = df64_mul(DF64_RAD_TO_DEG, df64_add(at, DF64_FRAC_PI_2));
    var angle = df64_to_f32_guarded(deg, 2e-12, 1e-12, needs_fallback);
    if (from_x > to_x) { angle = angle - 180.0; }
    return angle;
}

// Guarded `builder::target_angle` (`curve_equation` + linear blend -> `360 * curved`).
fn df64_curve_guarded(
    percent_along: f32, curve_exponent: i32, curve_intensity: f32, curve_offset: f32,
    needs_fallback: ptr<function, bool>,
) -> f32 {
    let p = percent_along + curve_offset;
    let linear = (1.0 - curve_intensity) * p;
    if (!(p >= 0.0 && p < 2.0) || curve_exponent < 0 || curve_exponent > 2) {
        *needs_fallback = true; return 0.0;
    }
    let half_floor = 0.5 * floor(2.0 * p);
    let d = df64_sub(df64_sub(df64_from_f32(p), df64_from_f32(half_floor)), vec2<f32>(0.25, 0.0));
    var eq: Df64;
    if (curve_exponent == 0) {
        eq = df64_add(df64_add(d, vec2<f32>(0.25, 0.0)), df64_from_f32(half_floor));
    } else if (curve_exponent == 1) {
        eq = df64_add(df64_mul(vec2<f32>(16.0, 0.0), df64_pow3(d)), df64_from_f32(0.25 + half_floor));
    } else {
        eq = df64_add(df64_mul(vec2<f32>(256.0, 0.0), df64_pow5(d)), df64_from_f32(0.25 + half_floor));
    }
    let curved = df64_sub(
        df64_add(df64_mul(df64_from_f32(curve_intensity), eq), df64_from_f32(linear)),
        df64_from_f32(curve_offset),
    );
    return 360.0 * df64_to_f32_guarded(curved, 2e-12, 1e-12, needs_fallback);
}
