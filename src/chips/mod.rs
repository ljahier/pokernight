use std::fmt;
use std::iter::Sum;

// The table validates at construction that the sum of all stacks fits in a
// u64. Every chip amount in play is bounded by that sum, so the saturating
// operations below never actually saturate.
#[derive(
    Debug,
    Clone,
    Copy,
    Default,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    serde::Serialize,
    serde::Deserialize,
)]
pub struct Chips(u64);

impl Chips {
    pub const ZERO: Self = Self(0);

    pub const fn new(amount: u64) -> Self { Self(amount) }

    pub const fn amount(self) -> u64 { self.0 }

    pub fn is_zero(self) -> bool { self.0 == 0 }

    pub fn checked_add(
        self,
        other: Self,
    ) -> Option<Self> {
        self.0.checked_add(other.0).map(Self)
    }

    pub fn saturating_add(
        self,
        other: Self,
    ) -> Self {
        Self(self.0.saturating_add(other.0))
    }

    pub fn saturating_sub(
        self,
        other: Self,
    ) -> Self {
        Self(self.0.saturating_sub(other.0))
    }

    // The amount scaled by numerator / denominator, rounded down, or zero when
    // the denominator is zero.
    pub fn scaled(
        self,
        numerator: u64,
        denominator: u64,
    ) -> Self {
        let product = u128::from(self.0).saturating_mul(u128::from(numerator));
        let scaled = product
            .checked_div(u128::from(denominator))
            .unwrap_or_default();
        Self(u64::try_from(scaled).unwrap_or(u64::MAX))
    }

    // The nearest multiple of `unit`, halves rounded up; the amount itself
    // when `unit` is zero.
    pub fn rounded_to(
        self,
        unit: Self,
    ) -> Self {
        let Some(remainder) = self.0.checked_rem(unit.0) else {
            return self;
        };
        let down = self.0.saturating_sub(remainder);
        if remainder.saturating_mul(2) >= unit.0 {
            Self(down.saturating_add(unit.0))
        } else {
            Self(down)
        }
    }

    // The amount as a fraction of `whole`, or zero when `whole` is empty.
    #[expect(
        clippy::as_conversions,
        reason = "chip amounts stay far below 2^53, so the float conversion is exact"
    )]
    pub fn ratio_to(
        self,
        whole: Self,
    ) -> f64 {
        if whole.is_zero() {
            return 0.0;
        }
        self.0 as f64 / whole.0 as f64
    }

    // Splits the amount in `parts` equal shares and returns the share and the
    // indivisible remainder, or None when `parts` is zero.
    pub fn split(
        self,
        parts: usize,
    ) -> Option<(Self, Self)> {
        let parts = u64::try_from(parts).ok()?;
        let share = self.0.checked_div(parts)?;
        let remainder = self.0.checked_rem(parts)?;
        Some((Self(share), Self(remainder)))
    }
}

impl fmt::Display for Chips {
    fn fmt(
        &self,
        formatter: &mut fmt::Formatter<'_>,
    ) -> fmt::Result {
        self.0.fmt(formatter)
    }
}

impl Sum for Chips {
    fn sum<I: Iterator<Item = Self>>(iter: I) -> Self {
        iter.fold(Self::ZERO, Self::saturating_add)
    }
}

#[cfg(test)]
mod tests {
    use super::Chips;

    #[test]
    fn split_returns_share_and_remainder() {
        assert_eq!(
            Chips::new(101).split(3),
            Some((Chips::new(33), Chips::new(2)))
        );
        assert_eq!(Chips::new(10).split(0), None);
    }

    #[test]
    fn scaled_rounds_down_and_handles_zero_denominator() {
        assert_eq!(Chips::new(100).scaled(3, 4), Chips::new(75));
        assert_eq!(Chips::new(10).scaled(1, 3), Chips::new(3));
        assert_eq!(Chips::new(10).scaled(1, 0), Chips::ZERO);
    }

    #[test]
    fn rounded_to_goes_to_the_nearest_multiple() {
        assert_eq!(Chips::new(28).rounded_to(Chips::new(10)), Chips::new(30));
        assert_eq!(Chips::new(24).rounded_to(Chips::new(10)), Chips::new(20));
        assert_eq!(Chips::new(25).rounded_to(Chips::new(10)), Chips::new(30));
        assert_eq!(Chips::new(40).rounded_to(Chips::new(10)), Chips::new(40));
        assert_eq!(Chips::new(28).rounded_to(Chips::ZERO), Chips::new(28));
    }

    #[test]
    fn ratio_to_is_zero_for_an_empty_whole() {
        assert!((Chips::new(25).ratio_to(Chips::new(100)) - 0.25).abs() < f64::EPSILON);
        assert!(Chips::new(25).ratio_to(Chips::ZERO).abs() < f64::EPSILON);
    }
}
