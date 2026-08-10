//! Checked integer arithmetic for financial amounts.
//!
//! **INV-10.** Everything in this module is `u64` base units. There is no
//! floating point anywhere in Veil DvP and there never will be: `f64` cannot
//! represent `0.1` exactly, and a settlement system that loses a fraction of a
//! unit per trade is a settlement system that does not settle.
//!
//! `overflow-checks = true` is set for the release profile, so a wrap would
//! panic rather than silently corrupt state. These helpers exist so that the
//! failure is a *typed program error* the client can display, not a panic.

use crate::error::VeilError;
use anchor_lang::prelude::*;

/// Checked addition of two base-unit amounts.
#[inline]
pub fn add(a: u64, b: u64) -> Result<u64> {
    a.checked_add(b)
        .ok_or_else(|| error!(VeilError::MathOverflow))
}

/// Checked subtraction of two base-unit amounts.
#[inline]
pub fn sub(a: u64, b: u64) -> Result<u64> {
    a.checked_sub(b)
        .ok_or_else(|| error!(VeilError::MathOverflow))
}

/// Checked multiplication of two base-unit amounts.
#[inline]
pub fn mul(a: u64, b: u64) -> Result<u64> {
    a.checked_mul(b)
        .ok_or_else(|| error!(VeilError::MathOverflow))
}

/// Checked addition of two unix timestamps / durations.
#[inline]
pub fn add_i64(a: i64, b: i64) -> Result<i64> {
    a.checked_add(b)
        .ok_or_else(|| error!(VeilError::MathOverflow))
}

/// Checked subtraction of two unix timestamps / durations.
#[inline]
pub fn sub_i64(a: i64, b: i64) -> Result<i64> {
    a.checked_sub(b)
        .ok_or_else(|| error!(VeilError::MathOverflow))
}

#[cfg(test)]
mod tests {
    use super::*;

    // INV-10: the boundary cases are the whole point of this module.

    #[test]
    fn add_rejects_overflow() {
        assert!(add(u64::MAX, 1).is_err());
        assert!(add(u64::MAX, 0).is_ok());
        assert_eq!(add(2, 3).unwrap(), 5);
    }

    #[test]
    fn sub_rejects_underflow() {
        assert!(sub(0, 1).is_err());
        assert_eq!(sub(0, 0).unwrap(), 0);
        assert_eq!(sub(5, 3).unwrap(), 2);
    }

    #[test]
    fn mul_rejects_overflow() {
        assert!(mul(u64::MAX, 2).is_err());
        assert_eq!(mul(u64::MAX, 0).unwrap(), 0);
        assert_eq!(mul(1_000, 1_000).unwrap(), 1_000_000);
    }

    #[test]
    fn i64_helpers_reject_boundaries() {
        assert!(add_i64(i64::MAX, 1).is_err());
        assert!(sub_i64(i64::MIN, 1).is_err());
        assert_eq!(add_i64(1_700_000_000, 3_600).unwrap(), 1_700_003_600);
    }
}
