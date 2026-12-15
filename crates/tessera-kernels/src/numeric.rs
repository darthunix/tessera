//! PostgreSQL's numeric as bytes: what a stored value reads as, and the
//! bytes a decimal is written back as, in the form the core's
//! `make_result` writes.
//!
//! The stored form (`utils/adt/numeric.c`) is, after the varlena header, a
//! short header word (0x8000 set: 0x2000 the sign, 0x1F80 the display
//! scale, 0x0040 and 0x003F the weight) or a long one (the sign in 0xC000,
//! the display scale in 0x3FFF, then an `i16` weight), then the digits of
//! base 10000 from the highest, each at 10000^(weight - i); a header of
//! 0xC000 and above is NaN or an infinity. [`read`] takes the bytes after
//! the varlena header and refuses what is not a decimal: a special value,
//! which [`special`] reads, a display scale past 18, more than six digit
//! groups, a value of more than 18 digits, digits past the display scale
//! that are not zeros. [`write()`] writes a whole varlena with its 4-byte
//! header: digits aligned to the decimal point, leading and trailing zero
//! digits dropped, zero positive at weight 0, the short header. Integers
//! are stored in native byte order; the varlena header is the core's
//! ([`crate::varlena`]).

use crate::decimal::{DIGITS, Decimal, MAX_READ_SCALE, POWERS, Special};

#[cfg(all(not(target_endian = "little"), not(feature = "network-varlena")))]
compile_error!("the varlena headers here are little-endian's");

/// The most bytes [`write()`] writes, varlena header included.
pub const NUMERIC_MAX: usize = 32;

/// The bound of a decimal's magnitude, 10^18, excluded.
const LIMIT: u64 = POWERS[DIGITS as usize] as u64;

/// The decimal of a numeric's bytes after its varlena header, or `None`
/// for anything else (see the module documentation).
// Called per row from the batch loops of another crate.
#[inline(always)]
pub fn read(data: &[u8]) -> Option<Decimal> {
    let header = u16::from_ne_bytes(*data.first_chunk::<2>()?);
    if header & 0xC000 == 0xC000 {
        return None; // NaN or an infinity
    }
    let (negative, scale, weight, offset) = if header & 0x8000 != 0 {
        // Short: 0x2000 the sign, 0x1F80 the scale, 0x0040 and 0x003F the weight.
        let magnitude = i32::from(header & 0x003F);
        let weight = if header & 0x0040 != 0 {
            magnitude - 64
        } else {
            magnitude
        };
        (
            header & 0x2000 != 0,
            u32::from((header & 0x1F80) >> 7),
            weight,
            2,
        )
    } else {
        let weight = i16::from_ne_bytes(*data.get(2..)?.first_chunk::<2>()?);
        (
            header & 0xC000 == 0x4000,
            u32::from(header & 0x3FFF),
            i32::from(weight),
            4,
        )
    };
    if scale > MAX_READ_SCALE {
        return None;
    }
    let groups = data[offset..].as_chunks::<2>().0;
    if groups.is_empty() {
        return Some(Decimal::trusted(0, scale));
    }
    // The last digit stands at 10000^(weight - ngroups + 1): to the display scale.
    let exponent = 4 * (weight - groups.len() as i32 + 1) + scale as i32;
    let magnitude = if groups.len() <= 4 {
        // Four groups of up to 65535 stay below 2^64: the digits are
        // checked once, after the loop, without a branch a group.
        let mut value: u64 = 0;
        let mut invalid = false;
        for pair in groups {
            let digit = u16::from_ne_bytes(*pair);
            invalid |= digit >= 10000;
            value = value * 10000 + u64::from(digit);
        }
        if invalid {
            return None;
        }
        rescale(value, exponent)?
    } else {
        read_long(groups, exponent)?
    };
    // Below 10^18 by `rescale`, and the scale is at most 18.
    let value = if negative {
        -(magnitude as i64)
    } else {
        magnitude as i64
    };
    Some(Decimal::trusted(value, scale))
}

/// Write the numeric of `decimal` into `out` as a whole varlena with
/// a 4-byte header, as `make_result` writes it; the size is returned.
#[inline]
pub fn write(decimal: Decimal, out: &mut [u8; NUMERIC_MAX]) -> usize {
    // Digits from the lowest: first the fraction's partial group, its
    // part digits padded to four, then whole groups; the lowest
    // (scale + pad) / 4 are the fraction's.
    let mut digits = [0_i16; 16];
    let mut ndigits = 0;
    let part = decimal.scale() % 4;
    let pad = (4 - part) % 4;
    let mut magnitude = decimal.value().unsigned_abs();
    if part != 0 {
        let unit = POWERS[part as usize] as u64;
        digits[ndigits] = ((magnitude % unit) * POWERS[pad as usize] as u64) as i16;
        ndigits += 1;
        magnitude /= unit;
    }
    while magnitude != 0 {
        digits[ndigits] = (magnitude % 10000) as i16;
        ndigits += 1;
        magnitude /= 10000;
    }
    // A partial group of zeros under nothing else: the value is zero.
    while ndigits > 0 && digits[ndigits - 1] == 0 {
        ndigits -= 1;
    }
    let mut weight = ndigits as i32 - ((decimal.scale() + pad) / 4) as i32 - 1;
    // Trailing zero digits are the lowest: skip them.
    let mut first = 0;
    while first < ndigits && digits[first] == 0 {
        first += 1;
    }
    if first == ndigits {
        ndigits = 0;
        first = 0;
        weight = 0;
    }
    let size = 4 + 2 + (ndigits - first) * 2;
    out[..4].copy_from_slice(&crate::varlena::long_header(size));
    let header = 0x8000_u16
        | if decimal.value() < 0 && ndigits > 0 {
            0x2000
        } else {
            0
        }
        | ((decimal.scale() as u16) << 7)
        | if weight < 0 { 0x0040 } else { 0 }
        | (weight as u16 & 0x003F);
    out[4..6].copy_from_slice(&header.to_ne_bytes());
    // The highest digit first.
    for (index, at) in (first..ndigits).rev().enumerate() {
        out[6 + 2 * index..8 + 2 * index].copy_from_slice(&digits[at].to_ne_bytes());
    }
    size
}

/// `value * 10^exponent` below 10^18, or `None`; the digits a negative
/// exponent drops must be zeros. One branch on the sign: a division by a
/// power from the table costs less than a mispredicted choice among
/// constant divisors, and the choice depends on every value.
#[inline(always)]
fn rescale(value: u64, exponent: i32) -> Option<u64> {
    let power = *POWERS.get(exponent.unsigned_abs() as usize)? as u64;
    let result = if exponent >= 0 {
        value.checked_mul(power)?
    } else {
        let quotient = value / power;
        if quotient * power != value {
            return None;
        }
        quotient
    };
    (result < LIMIT).then_some(result)
}

/// The magnitude of five or six digit groups (18 digits and the padding of
/// both end groups take up to six), whose value may pass a `u64` before the
/// display scale drops its lowest digits; more groups are refused.
#[inline(never)]
fn read_long(groups: &[[u8; 2]], exponent: i32) -> Option<u64> {
    if groups.len() > 6 {
        return None;
    }
    let mut value: u128 = 0;
    for pair in groups {
        let digit = u16::from_ne_bytes(*pair);
        if digit >= 10000 {
            return None;
        }
        value = value * 10000 + u128::from(digit);
    }
    if let Ok(value) = u64::try_from(value) {
        return rescale(value, exponent);
    }
    // Past 1.8 * 10^19: only a negative exponent brings it below 10^18.
    let power = *POWERS.get(usize::try_from(-exponent).ok()?)? as u128;
    if !value.is_multiple_of(power) {
        return None;
    }
    u64::try_from(value / power)
        .ok()
        .filter(|&value| value < LIMIT)
}

/// The special value of a numeric's bytes after the varlena header,
/// `None` for a number or bytes too short for a header.
#[inline(always)]
pub fn special(data: &[u8]) -> Option<Special> {
    match u16::from_ne_bytes(*data.first_chunk::<2>()?) {
        0xC000 => Some(Special::NaN),
        0xD000 => Some(Special::PositiveInfinity),
        0xF000 => Some(Special::NegativeInfinity),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use anyhow::Result;
    use proptest::prelude::*;
    use tessera_testing::{decimal_parts, property};

    use crate::decimal::MAX_SCALE;

    use super::*;

    /// The largest magnitude of a decimal.
    const MOST: i64 = LIMIT as i64 - 1;

    /// The numeric of a decimal the way the core's `make_result` reaches
    /// it, by its text: the digits of each side of the point in groups of
    /// four from the point, zero groups trimmed from both ends.
    fn reference_numeric(decimal: Decimal) -> Vec<u8> {
        let scale = decimal.scale() as usize;
        let text = format!(
            "{:0>width$}",
            decimal.value().unsigned_abs(),
            width = scale + 1
        );
        let (whole, fraction) = text.split_at(text.len() - scale);
        let whole = format!("{:0>width$}", whole, width = whole.len().div_ceil(4) * 4);
        let fraction = format!(
            "{:0<width$}",
            fraction,
            width = fraction.len().div_ceil(4) * 4
        );
        let groups: Vec<i16> = whole
            .as_bytes()
            .chunks(4)
            .chain(fraction.as_bytes().chunks(4))
            .map(|group| std::str::from_utf8(group).unwrap().parse().unwrap())
            .collect();
        let mut weight = (whole.len() / 4) as i32 - 1;
        let mut start = 0;
        while start < groups.len() && groups[start] == 0 {
            start += 1;
            weight -= 1;
        }
        let mut end = groups.len();
        while end > start && groups[end - 1] == 0 {
            end -= 1;
        }
        let digits = &groups[start..end];
        let negative = decimal.value() < 0 && !digits.is_empty();
        if digits.is_empty() {
            weight = 0;
        }
        let header = 0x8000_u16
            | if negative { 0x2000 } else { 0 }
            | ((decimal.scale() as u16) << 7)
            | if weight < 0 { 0x0040 } else { 0 }
            | (weight as u16 & 0x3F);
        let size = 6 + 2 * digits.len();
        let mut bytes = crate::varlena::long_header(size).to_vec();
        bytes.extend(header.to_ne_bytes());
        for digit in digits {
            bytes.extend(digit.to_ne_bytes());
        }
        bytes
    }

    fn written(decimal: Decimal) -> Vec<u8> {
        let mut out = [0; NUMERIC_MAX];
        let size = write(decimal, &mut out);
        out[..size].to_vec()
    }

    /// A numeric's bytes after the header in the long form, which the core
    /// writes for a scale or weight the short one does not hold.
    fn long_form(negative: bool, scale: u16, weight: i16, digits: &[i16]) -> Vec<u8> {
        let mut bytes = (if negative { 0x4000 } else { 0 } | scale)
            .to_ne_bytes()
            .to_vec();
        bytes.extend(weight.to_ne_bytes());
        for digit in digits {
            bytes.extend(digit.to_ne_bytes());
        }
        bytes
    }

    #[test]
    fn writes_as_make_result_and_reads_back() {
        let cases: Vec<Decimal> = [
            (0, 0),
            (0, 2),
            (0, 18),
            (1, 0),
            (-1, 0),
            (10000, 0),
            (-10000, 4),
            (123_456, 2),
            (1, 18),
            (-1, 18),
            (MOST, 0),
            (-MOST, 18),
            (MOST, 9),
            (5, 36),
            (-MOST, 36),
            (100, 1),
            (1_000_000, 5),
        ]
        .into_iter()
        .map(|(value, scale)| Decimal::new(value, scale).unwrap())
        .collect();
        writes_and_reads_back(cases);
        let decimal =
            decimal_parts(MAX_SCALE).prop_map(|(value, scale)| Decimal::new(value, scale).unwrap());
        property(
            proptest::collection::vec(decimal, 0..256),
            |cases| -> Result<()> {
                writes_and_reads_back(cases);
                Ok(())
            },
        );
    }

    fn writes_and_reads_back(cases: Vec<Decimal>) {
        for decimal in cases {
            let bytes = written(decimal);
            assert_eq!(bytes, reference_numeric(decimal), "{decimal:?}");
            let back = read(&bytes[4..]);
            if decimal.scale() <= MAX_READ_SCALE {
                assert_eq!(back, Some(decimal), "{decimal:?}");
            } else {
                assert_eq!(back, None, "{decimal:?}");
            }
        }
    }

    #[test]
    fn reads_long_forms_and_refuses_what_is_not_a_decimal() {
        // 12.5 in the long form, with a trailing zero digit written out.
        let bytes = long_form(false, 1, 0, &[12, 5000, 0]);
        assert_eq!(read(&bytes), Decimal::new(125, 1));
        assert_eq!(
            read(&long_form(true, 3, -1, &[5000])),
            Decimal::new(-500, 3)
        );
        assert_eq!(read(&long_form(true, 3, -1, &[5])), None);
        // Digits past the display scale must be zeros.
        assert_eq!(read(&long_form(false, 0, -1, &[5])), None);
        assert_eq!(read(&long_form(false, 0, 0, &[5, 0])), Decimal::new(5, 0));
        // Zero digits at any weight: zero at the scale.
        assert_eq!(read(&long_form(false, 7, 40, &[])), Decimal::new(0, 7));
        // NaN, +Infinity, -Infinity.
        for (header, value) in [
            (0xC000_u16, Special::NaN),
            (0xD000, Special::PositiveInfinity),
            (0xF000, Special::NegativeInfinity),
        ] {
            assert_eq!(read(&header.to_ne_bytes()), None);
            assert_eq!(special(&header.to_ne_bytes()), Some(value));
        }
        // A number's header, a header of special bits no value has, no header.
        assert_eq!(special(&long_form(false, 7, 40, &[])), None);
        assert_eq!(special(&0xE000_u16.to_ne_bytes()), None);
        assert_eq!(special(&[0xC0]), None);
        // A scale past 18, seven digit groups, 19 digits, a digit out of range.
        assert_eq!(read(&long_form(false, 19, 0, &[1])), None);
        assert_eq!(read(&long_form(false, 0, 5, &[1; 7])), None);
        assert_eq!(read(&long_form(false, 0, 5, &[1; 6])), None);
        assert_eq!(
            read(&long_form(false, 9, 2, &[9, 9999, 9999, 9999, 9999, 9000])),
            Decimal::new(MOST, 9)
        );
        assert_eq!(
            read(&long_form(false, 9, 2, &[9, 9999, 9999, 9999, 9999, 9900])),
            None
        );
        assert_eq!(read(&long_form(false, 9, 2, &[10, 0, 0, 0, 0, 0])), None);
        assert_eq!(read(&long_form(false, 0, 5, &[1])), None);
        assert_eq!(read(&long_form(false, 0, 4, &[100])), None);
        assert_eq!(read(&long_form(false, 0, 4, &[100, 0, 0, 0, 0])), None);
        assert_eq!(
            read(&long_form(false, 0, 4, &[99, 9999, 9999, 9999, 9999])),
            Decimal::new(MOST, 0)
        );
        assert_eq!(
            read(&long_form(true, 18, -1, &[9999, 9999, 9999, 9999, 9999])),
            None
        );
        assert_eq!(
            read(&long_form(true, 18, -1, &[9999, 9999, 9999, 9999, 9900])),
            Decimal::new(-MOST, 18)
        );
        assert_eq!(
            read(&long_form(false, 0, 4, &[1])),
            Decimal::new(POWERS[16], 0)
        );
        assert_eq!(read(&long_form(false, 0, 0, &[10000])), None);
        assert_eq!(read(&long_form(false, 0, 0, &[-1])), None);
        // Too short for a header.
        assert_eq!(read(&[]), None);
        assert_eq!(read(&[0]), None);
        assert_eq!(read(&[0, 0, 0]), None);
    }
}
