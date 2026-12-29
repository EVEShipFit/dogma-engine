//! Recovers the written decimal of a number stored as `f32` in the SDE.

use std::fmt::Write;

/// Largest integer magnitude every `f32` represents without rounding (`2^24`).
const EXACT_INT_LIMIT: f32 = (1u32 << 24) as f32;

/// Exact powers of 10 representable without rounding in `f64` (`10^0..=10^22`).
const POW10_F64: [f64; 23] = [
    1e0, 1e1, 1e2, 1e3, 1e4, 1e5, 1e6, 1e7, 1e8, 1e9, 1e10, 1e11, 1e12, 1e13, 1e14, 1e15, 1e16,
    1e17, 1e18, 1e19, 1e20, 1e21, 1e22,
];

const FLOAT_POW5_INV_BITCOUNT: i32 = 59;
const FLOAT_POW5_BITCOUNT: i32 = 61;

const fn pow5_u128(mut exp: usize) -> u128 {
    let mut result = 1u128;
    while exp > 0 {
        result *= 5;
        exp -= 1;
    }
    result
}

const fn bit_len_u128(value: u128) -> i32 {
    (128 - value.leading_zeros()) as i32
}

/// Precomputed `ceil(2^(59 + bits(5^q) - 1) / 5^q)` and `bits(5^q)` for `q in 0..=30`.
const POW5_INV: [(u64, i32); 31] = {
    let mut table = [(0u64, 0i32); 31];
    let mut q = 0;
    while q < table.len() {
        let p5 = pow5_u128(q);
        let bits = bit_len_u128(p5);
        let inv = if q == 0 {
            1u64 << FLOAT_POW5_INV_BITCOUNT
        } else {
            let k = (FLOAT_POW5_INV_BITCOUNT + bits - 1) as u32;
            if k < 128 {
                ((1u128 << k) / p5 + 1) as u64
            } else {
                // k == 128 for q == 30: split 2^128 = 2 * 2^127 to stay in u128.
                let half = (1u128 << 127) / p5;
                let rem = (1u128 << 127) % p5;
                let quot = (half << 1) + ((rem << 1) / p5);
                (quot + 1) as u64
            }
        };
        table[q] = (inv, bits);
        q += 1;
    }
    table
};

/// Precomputed top 61 bits of `5^i` and `bits(5^i)` for `i in 0..=46`.
const POW5_SPLIT: [(u64, i32); 47] = {
    let mut table = [(0u64, 0i32); 47];
    let mut i = 0;
    while i < table.len() {
        let p5 = pow5_u128(i);
        let bits = bit_len_u128(p5);
        let scaled = if bits <= FLOAT_POW5_BITCOUNT {
            (p5 << (FLOAT_POW5_BITCOUNT - bits)) as u64
        } else {
            (p5 >> (bits - FLOAT_POW5_BITCOUNT)) as u64
        };
        table[i] = (scaled, bits);
        i += 1;
    }
    table
};

#[inline]
fn mul_shift_32(m: u32, mul: u64, shift: i32) -> u32 {
    ((u128::from(m) * u128::from(mul)) >> shift) as u32
}

#[inline]
fn pow5_factor(mut value: u32) -> u32 {
    let mut count = 0;
    while value > 0 && value.is_multiple_of(5) {
        value /= 5;
        count += 1;
    }
    count
}

#[inline]
fn multiple_of_power_of_5(value: u32, p: u32) -> bool {
    pow5_factor(value) >= p
}

/// Shortest round-trip decimal `(mantissa, exp10)` for a finite positive `f32`
/// using Ulf Adams's Ryū algorithm.
#[inline(never)]
fn ryu_f32_to_f64(value: f32, abs: f32) -> f64 {
    let bits = abs.to_bits();
    let ieee_mantissa = bits & ((1 << 23) - 1);
    let ieee_exponent = (bits >> 23) & 0xFF;

    let (e2, m2) = if ieee_exponent == 0 {
        (1 - 127 - 23 - 2, ieee_mantissa)
    } else {
        (
            ieee_exponent as i32 - 127 - 23 - 2,
            (1 << 23) | ieee_mantissa,
        )
    };
    let even = (m2 & 1) == 0;
    let accept_bounds = even;

    let mv = 4 * m2;
    let mp = 4 * m2 + 2;
    let mm_shift = u32::from(ieee_mantissa != 0 || ieee_exponent <= 1);
    let mm = 4 * m2 - 1 - mm_shift;

    let mut vr: u32;
    let mut vp: u32;
    let mut vm: u32;
    let e10: i32;
    let mut vm_is_trailing_zeros = false;
    let mut last_removed_digit = 0u8;

    if e2 >= 0 {
        let q = (((e2 as u32) * 78_913) >> 18) as i32;
        e10 = q;
        let (inv, bits) = POW5_INV[q as usize];
        let k = FLOAT_POW5_INV_BITCOUNT + bits - 1;
        let shift = -e2 + q + k;
        vr = mul_shift_32(mv, inv, shift);
        vp = mul_shift_32(mp, inv, shift);
        vm = mul_shift_32(mm, inv, shift);

        if q != 0 && (vp - 1) / 10 <= vm / 10 {
            let l = FLOAT_POW5_INV_BITCOUNT + POW5_INV[(q - 1) as usize].1 - 1;
            last_removed_digit =
                (mul_shift_32(mv, POW5_INV[(q - 1) as usize].0, -e2 + q - 1 + l) % 10) as u8;
        }
        if q <= 9 && !mv.is_multiple_of(5) {
            if accept_bounds {
                vm_is_trailing_zeros = multiple_of_power_of_5(mm, q as u32);
            } else {
                vp -= u32::from(multiple_of_power_of_5(mp, q as u32));
            }
        }
    } else {
        let q = ((((-e2) as u32) * 732_923) >> 20) as i32;
        e10 = q + e2;
        let i = -e2 - q;
        let (mul, bits) = POW5_SPLIT[i as usize];
        let shift = q - bits + FLOAT_POW5_BITCOUNT;
        vr = mul_shift_32(mv, mul, shift);
        vp = mul_shift_32(mp, mul, shift);
        vm = mul_shift_32(mm, mul, shift);

        if q != 0 && (vp - 1) / 10 <= vm / 10 {
            let prev_i = (-e2 - (q - 1)) as usize;
            let (prev_mul, prev_bits) = POW5_SPLIT[prev_i];
            let prev_shift = (q - 1) - prev_bits + FLOAT_POW5_BITCOUNT;
            last_removed_digit = (mul_shift_32(mv, prev_mul, prev_shift) % 10) as u8;
        }
        if q <= 1 {
            if accept_bounds {
                vm_is_trailing_zeros = mm_shift == 1;
            } else {
                vp -= 1;
            }
        }
    }

    let mut removed = 0i32;
    let output = if vm_is_trailing_zeros {
        while vp / 10 > vm / 10 {
            vm_is_trailing_zeros &= vm.is_multiple_of(10);
            last_removed_digit = (vr % 10) as u8;
            vr /= 10;
            vp /= 10;
            vm /= 10;
            removed += 1;
        }
        if vm_is_trailing_zeros {
            while vm.is_multiple_of(10) {
                last_removed_digit = (vr % 10) as u8;
                vr /= 10;
                vm /= 10;
                removed += 1;
            }
        }
        vr + u32::from(
            (vr == vm && (!accept_bounds || !vm_is_trailing_zeros)) || last_removed_digit >= 5,
        )
    } else {
        while vp / 10 > vm / 10 {
            last_removed_digit = (vr % 10) as u8;
            vr /= 10;
            vp /= 10;
            vm /= 10;
            removed += 1;
        }
        vr + u32::from(vr == vm || last_removed_digit >= 5)
    };

    let mantissa = output;
    let exp10 = e10 + removed;
    let result = if (0..=22).contains(&exp10) {
        f64::from(mantissa) * POW10_F64[exp10 as usize]
    } else if (-22..0).contains(&exp10) {
        f64::from(mantissa) / POW10_F64[(-exp10) as usize]
    } else {
        return sde_decimal_fallback(value);
    };

    if value.is_sign_negative() {
        -result
    } else {
        result
    }
}

/// Fixed-capacity buffer for formatting an `f32` in scientific notation without
/// allocating. Used only for extreme exponents outside `10^-22..=10^22`.
struct StackBuf {
    bytes: [u8; 32],
    len: usize,
}

impl StackBuf {
    fn new() -> Self {
        Self {
            bytes: [0; 32],
            len: 0,
        }
    }

    fn as_bytes(&self) -> &[u8] {
        &self.bytes[..self.len]
    }
}

impl Write for StackBuf {
    fn write_str(&mut self, text: &str) -> std::fmt::Result {
        let end = self.len + text.len();
        if end > self.bytes.len() {
            return Err(std::fmt::Error);
        }
        self.bytes[self.len..end].copy_from_slice(text.as_bytes());
        self.len = end;
        Ok(())
    }
}

#[cold]
fn sde_decimal_fallback(value: f32) -> f64 {
    let mut buf = StackBuf::new();
    if write!(buf, "{value:e}").is_ok()
        && let Ok(text) = std::str::from_utf8(buf.as_bytes())
        && let Ok(parsed) = text.parse()
    {
        return parsed;
    }
    f64::from(value)
}

/// Convert an SDE `f32` to the `f64` of the decimal it was written as.
///
/// The SDE flatbuffer stores numbers as `f32`, so widening directly turns
/// `0.1` into `0.10000000149011612` and `1.15` into `1.149999976158142`.
/// Recovering the shortest round-trip decimal and scaling directly in `f64`
/// produces the exact decimal value without formatting or parsing text.
#[inline]
pub fn sde_decimal(value: f32) -> f64 {
    let abs = value.abs();
    if !abs.is_finite() || (abs <= EXACT_INT_LIMIT && abs.fract() == 0.0) {
        return f64::from(value);
    }

    ryu_f32_to_f64(value, abs)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recovers_written_decimals() {
        assert_eq!(sde_decimal(0.1), 0.1);
        assert_eq!(sde_decimal(0.025), 0.025);
        assert_eq!(sde_decimal(1.15), 1.15);
        assert_eq!(sde_decimal(-99.9999), -99.9999);
        assert_eq!(sde_decimal(524.0), 524.0);
        assert_eq!(sde_decimal(50_000_000_000.0), 50_000_000_000.0);
        assert_eq!(sde_decimal(1e35), 1e35);
    }

    #[test]
    fn preserves_special_values() {
        assert_eq!(sde_decimal(0.0).to_bits(), 0.0_f64.to_bits());
        assert_eq!(sde_decimal(-0.0).to_bits(), (-0.0_f64).to_bits());
        assert!(sde_decimal(f32::NAN).is_nan());
        assert_eq!(sde_decimal(f32::INFINITY), f64::INFINITY);
        assert_eq!(sde_decimal(f32::NEG_INFINITY), f64::NEG_INFINITY);
        assert_eq!(sde_decimal(f32::MIN_POSITIVE), 1.1754944e-38);
        assert_eq!(sde_decimal(f32::from_bits(1)), 1e-45);
        assert_eq!(sde_decimal(f32::MAX), 3.4028235e38);
        assert_eq!(sde_decimal(f32::MIN), -3.4028235e38);
    }

    #[test]
    fn matches_display_parse_roundtrip() {
        let samples = [
            0.0_f32,
            -0.0,
            1.0,
            -1.0,
            0.1,
            0.05,
            0.025,
            0.0125,
            0.0035,
            0.3,
            0.85,
            0.95,
            1.1,
            1.15,
            f32::from_bits(0x406c_4000),
            -99.9,
            -99.99,
            -99.9999,
            8_388_607.5,
            16_777_216.0,
            16_777_218.0,
            50_000_000_000.0,
            1e35,
            f32::from_bits(1),
            f32::MIN_POSITIVE,
            f32::MAX,
            f32::MIN,
        ];
        for value in samples {
            let expected: f64 = value.to_string().parse().unwrap();
            assert_eq!(
                sde_decimal(value).to_bits(),
                expected.to_bits(),
                "mismatch for {value:?}"
            );
        }
    }
}
