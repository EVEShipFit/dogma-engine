//! Recovers the written decimal of a number stored as `f32` in the SDE.

use std::fmt::Write;

/// Largest integer magnitude every `f32` represents without rounding (`2^24`).
const EXACT_INT_LIMIT: f32 = (1u32 << 24) as f32;

/// Fixed-capacity buffer for formatting an `f32` in scientific notation without
/// allocating. The longest `f32` `{:e}` output is 15 bytes (e.g.
/// `-1.1754944e-38`).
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

/// Convert an SDE `f32` to the `f64` of the decimal it was written as.
///
/// The SDE flatbuffer stores numbers as `f32`, so widening directly turns
/// `0.1` into `0.10000000149011612` and `1.15` into `1.149999976158142`.
/// Formatting to the shortest round-trip decimal and parsing back as `f64`
/// recovers the decimal value.
pub fn sde_decimal(value: f32) -> f64 {
    if !value.is_finite() || (value.abs() <= EXACT_INT_LIMIT && value.fract() == 0.0) {
        return f64::from(value);
    }

    let mut buf = StackBuf::new();
    if write!(buf, "{value:e}").is_ok()
        && let Ok(text) = std::str::from_utf8(buf.as_bytes())
        && let Ok(parsed) = text.parse()
    {
        return parsed;
    }

    f64::from(value)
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
