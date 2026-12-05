//! Check characters.
//!
//! * [`damm32`]: Damm's scheme over the field GF(32) (x⁵+x²+1) with `a∘b = 2·a + b`. The
//!   operation is totally anti-symmetric, so every single wrong symbol and every swap of two
//!   neighbouring symbols changes the result.
//! * [`luhn_mod_n`]: Luhn mod N over digits and capitals (manufacturer serial numbers, like IMEI).

fn times_two(x: u8) -> u8 {
    let doubled = x << 1;
    if doubled & 0x20 != 0 {
        (doubled ^ 0x25) & 31
    } else {
        doubled
    }
}

/// Damm interim value after all `values` (each below 32).
fn damm_fold(values: &[u8]) -> u8 {
    values.iter().fold(0, |interim, &v| times_two(interim) ^ v)
}

/// The check value that makes the fold of `values` and itself zero.
pub fn damm32(values: &[u8]) -> u8 {
    times_two(damm_fold(values))
}

/// Whether `values` end with their correct Damm check value.
pub fn damm32_valid(values: &[u8]) -> bool {
    !values.is_empty() && damm_fold(values) == 0
}

/// Luhn mod N check value for `values` (each below `n`, `n` even).
pub fn luhn_mod_n(values: &[u8], n: u8) -> u8 {
    let n = u32::from(n);
    let sum: u32 = values
        .iter()
        .rev()
        .enumerate()
        .map(|(i, &v)| {
            let v = u32::from(v);
            if i % 2 == 0 {
                let d = 2 * v;
                d / n + d % n
            } else {
                v
            }
        })
        .sum();
    ((n - sum % n) % n) as u8
}

/// Whether `imei` is a valid IMEI: exactly 15 decimal digits, the last one the Luhn check digit
/// of the first 14 (3GPP TS 23.003 §6.2.1).
pub fn imei_valid(imei: &str) -> bool {
    let digits: Vec<u8> = imei.bytes().map(|b| b.wrapping_sub(b'0')).collect();
    match digits.split_last() {
        Some((&check, body)) if digits.len() == 15 && digits.iter().all(|d| *d < 10) => {
            luhn_mod_n(body, 10) == check
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_two_is_a_bijection() {
        let mut seen = [false; 32];
        for x in 0..32 {
            seen[usize::from(times_two(x))] = true;
        }
        assert!(seen.iter().all(|s| *s));
    }

    #[test]
    fn damm_catches_every_single_error_and_neighbour_swap() {
        let base: Vec<u8> = (0..12u8).map(|i| (i * 7 + 3) % 32).collect();
        let mut code = base.clone();
        code.push(damm32(&base));
        assert!(damm32_valid(&code));
        for pos in 0..code.len() {
            for v in 0..32 {
                if v == code[pos] {
                    continue;
                }
                let mut wrong = code.clone();
                wrong[pos] = v;
                assert!(!damm32_valid(&wrong), "substitution at {pos}");
            }
        }
        for pos in 0..code.len() - 1 {
            if code[pos] == code[pos + 1] {
                continue;
            }
            let mut wrong = code.clone();
            wrong.swap(pos, pos + 1);
            assert!(!damm32_valid(&wrong), "swap at {pos}");
        }
    }

    #[test]
    fn luhn_matches_the_decimal_imei_rule() {
        // IMEI example from the GSMA documents: 49015420323751 → check digit 8.
        let digits: Vec<u8> = "49015420323751".bytes().map(|b| b - b'0').collect();
        assert_eq!(luhn_mod_n(&digits, 10), 8);
    }

    #[test]
    fn imei_needs_15_digits_and_the_check_digit() {
        assert!(imei_valid("490154203237518"));
        assert!(!imei_valid("490154203237519"), "check digit changed");
        assert!(!imei_valid("490154203237528"), "one digit changed");
        assert!(!imei_valid("49015420323751"), "14 digits");
        assert!(!imei_valid("4901542032375180"), "16 digits");
        assert!(!imei_valid("49015420323751A"));
        assert!(!imei_valid(""));
    }
}
