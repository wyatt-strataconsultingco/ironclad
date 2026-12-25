use crate::hash::{blake3_256, Hash256};
use crate::params::DIFFICULTY_WINDOW;
use crate::types::BlockHeader;

/// Convert a leading-zero-bit count into a big-endian target.
pub fn target_from_zero_bits(bits: u32) -> Hash256 {
    let bits = bits.min(255);
    let mut target = [0xffu8; 32];
    let full = (bits / 8) as usize;
    let rem = bits % 8;
    for b in target.iter_mut().take(full) {
        *b = 0;
    }
    if full < 32 {
        target[full] = 0xff >> rem;
    }
    target
}

pub fn pow_hash(header: &BlockHeader) -> Hash256 {
    blake3_256(&header.encode())
}

pub fn hash_meets_target(hash: &Hash256, target: &Hash256) -> bool {
    hash <= target
}

pub fn check_pow(header: &BlockHeader) -> bool {
    hash_meets_target(&pow_hash(header), &header.target)
}

/// Work contributed by a target: floor(2^256 / (target+1)), saturated into u128
/// using the high 128 bits of the target.
pub fn work_for_target(target: &Hash256) -> u128 {
    let mut hi = 0u128;
    for b in &target[..16] {
        hi = (hi << 8) | (*b as u128);
    }
    u128::MAX.checked_div(hi).unwrap_or(u128::MAX)
}

pub fn compare_target(a: &Hash256, b: &Hash256) -> std::cmp::Ordering {
    a.cmp(b)
}

/// Clamp: new = old * actual / expected, limited to [old/clamp, old*clamp].
pub fn adjust_target(old: &Hash256, actual_secs: u64, expected_secs: u64) -> Hash256 {
    adjust_target_clamped(old, actual_secs, expected_secs, 4)
}

pub fn adjust_target_clamped(
    old: &Hash256,
    actual_secs: u64,
    expected_secs: u64,
    clamp: u64,
) -> Hash256 {
    let expected = expected_secs.max(1);
    let clamp = clamp.max(1);
    let actual = actual_secs
        .clamp(expected / clamp, expected.saturating_mul(clamp))
        .max(1);
    mul_div_target(old, actual, expected)
}

pub fn bound_target(
    target: Hash256,
    hardest: Option<&Hash256>,
    easiest: Option<&Hash256>,
) -> Hash256 {
    let mut out = target;
    if let Some(hard) = hardest {
        if out < *hard {
            out = *hard;
        }
    }
    if let Some(easy) = easiest {
        if out > *easy {
            out = *easy;
        }
    }
    if out == [0u8; 32] {
        out[31] = 1;
    }
    out
}

pub fn next_target(
    parent_height: u64,
    parent_target: &Hash256,
    window_start_timestamp: u64,
    parent_timestamp: u64,
    target_block_time: u64,
) -> Hash256 {
    next_target_with_rules(
        parent_height,
        parent_target,
        window_start_timestamp,
        parent_timestamp,
        parent_timestamp,
        target_block_time,
        4,
        0,
        None,
        None,
    )
}

/// Difficulty for the child of `parent`.
///
/// `child_timestamp` is the candidate block time (or wall clock while mining).
/// When `emergency_ease_multiple` is non-zero and the child is late by that
/// many target spacings, the parent target is eased 2× so a chain with few
/// miners can recover after a stall.
#[allow(clippy::too_many_arguments)]
pub fn next_target_with_rules(
    parent_height: u64,
    parent_target: &Hash256,
    window_start_timestamp: u64,
    parent_timestamp: u64,
    child_timestamp: u64,
    target_block_time: u64,
    retarget_clamp: u64,
    emergency_ease_multiple: u64,
    hardest_target: Option<&Hash256>,
    easiest_target: Option<&Hash256>,
) -> Hash256 {
    let spacing = target_block_time.max(1);
    if emergency_ease_multiple > 0 {
        let stall = spacing.saturating_mul(emergency_ease_multiple);
        if child_timestamp.saturating_sub(parent_timestamp) >= stall {
            let eased = mul_div_target(parent_target, 2, 1);
            return bound_target(eased, hardest_target, easiest_target);
        }
    }

    let next_height = parent_height + 1;
    let mut target = *parent_target;
    if next_height.is_multiple_of(DIFFICULTY_WINDOW) {
        let expected = DIFFICULTY_WINDOW.saturating_mul(spacing).max(1);
        let actual = parent_timestamp
            .saturating_sub(window_start_timestamp)
            .max(1);
        target = adjust_target_clamped(parent_target, actual, expected, retarget_clamp);
    }
    bound_target(target, hardest_target, easiest_target)
}

fn mul_div_target(target: &Hash256, mul: u64, div: u64) -> Hash256 {
    // Interpret target as a 256-bit integer and compute target * mul / div.
    let mut limbs = [0u64; 4];
    for i in 0..4 {
        let mut v = 0u64;
        for j in 0..8 {
            v = (v << 8) | target[i * 8 + j] as u64;
        }
        limbs[i] = v;
    }
    // schoolbook mul by u64
    let mut acc = [0u128; 5];
    for i in (0..4).rev() {
        let prod = limbs[i] as u128 * mul as u128 + acc[i + 1];
        acc[i + 1] = prod & (u64::MAX as u128);
        acc[i] += prod >> 64;
    }
    // divide 320-bit acc by div
    let mut rem = 0u128;
    let mut out_limbs = [0u64; 5];
    for i in 0..5 {
        let cur = (rem << 64) | acc[i];
        out_limbs[i] = (cur / div as u128) as u64;
        rem = cur % div as u128;
    }
    // if overflowed 256 bits, saturate to max target
    if out_limbs[0] != 0 {
        return [0xff; 32];
    }
    let mut out = [0u8; 32];
    for i in 0..4 {
        out[i * 8..(i + 1) * 8].copy_from_slice(&out_limbs[i + 1].to_be_bytes());
    }
    // never allow a zero target
    if out == [0u8; 32] {
        out[31] = 1;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn easier_target_when_blocks_slow() {
        let t = target_from_zero_bits(16);
        let slower = adjust_target(&t, 32, 16);
        assert!(slower > t);
        let faster = adjust_target(&t, 8, 16);
        assert!(faster < t);
    }

    #[test]
    fn few_miner_clamp_is_two_x() {
        let t = target_from_zero_bits(16);
        let slower = adjust_target_clamped(&t, 1_000, 16, 2);
        let doubled = adjust_target_clamped(&t, 32, 16, 2);
        assert_eq!(slower, doubled);
    }

    #[test]
    fn emergency_ease_when_block_is_late() {
        let t = target_from_zero_bits(16);
        let easy = target_from_zero_bits(12);
        let next = next_target_with_rules(3, &t, 100, 110, 110 + 8 * 6, 8, 2, 6, None, Some(&easy));
        assert!(next > t);
        assert!(next <= easy);
    }

    #[test]
    fn zero_bits_target_accepts_easy_hash() {
        let t = target_from_zero_bits(8);
        let mut h = [0xffu8; 32];
        h[0] = 0;
        assert!(hash_meets_target(&h, &t));
        h[0] = 0xff;
        assert!(!hash_meets_target(&h, &t));
    }
}
