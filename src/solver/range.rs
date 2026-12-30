use std::sync::LazyLock;

use crate::cards::{
    Card,
    Rank,
    Suit,
};

pub const COMBO_COUNT: usize = 1326;
pub(super) const CARD_COUNT: usize = 52;

// Card indices of every combo, the lower index first, in `combo_index` order.
static COMBO_CARDS: LazyLock<Vec<[usize; 2]>> = LazyLock::new(|| {
    (1..CARD_COUNT)
        .flat_map(|high| (0..high).map(move |low| [low, high]))
        .collect()
});

static COMBO_MASKS: LazyLock<Vec<u64>> = LazyLock::new(|| {
    COMBO_CARDS
        .iter()
        .map(|[low, high]| card_mask(*low) | card_mask(*high))
        .collect()
});

// A card index is `rank * 4 + suit`, the two of clubs being 0.
pub(super) fn card_index(card: Card) -> usize {
    let rank = match card.rank {
        Rank::Two => 0_usize,
        Rank::Three => 1,
        Rank::Four => 2,
        Rank::Five => 3,
        Rank::Six => 4,
        Rank::Seven => 5,
        Rank::Eight => 6,
        Rank::Nine => 7,
        Rank::Ten => 8,
        Rank::Jack => 9,
        Rank::Queen => 10,
        Rank::King => 11,
        Rank::Ace => 12,
    };
    let suit = match card.suit {
        Suit::Clubs => 0_usize,
        Suit::Diamonds => 1,
        Suit::Hearts => 2,
        Suit::Spades => 3,
    };
    rank.saturating_mul(4).saturating_add(suit)
}

pub(super) fn card_at(index: usize) -> Option<Card> {
    let rank = Rank::ALL_DESCENDING
        .len()
        .checked_sub(1)?
        .checked_sub(index.checked_div(4)?)?;
    let rank = *Rank::ALL_DESCENDING.get(rank)?;
    let suit = *Suit::ALL.get(index.checked_rem(4)?)?;
    Some(Card::new(rank, suit))
}

pub(super) fn card_mask(index: usize) -> u64 {
    u32::try_from(index)
        .ok()
        .and_then(|shift| 1_u64.checked_shl(shift))
        .unwrap_or_default()
}

pub(super) fn combo_cards(index: usize) -> Option<[usize; 2]> { COMBO_CARDS.get(index).copied() }

pub(super) fn combo_mask(index: usize) -> u64 {
    COMBO_MASKS.get(index).copied().unwrap_or_default()
}

pub(super) fn index_of_cards(
    first: usize,
    second: usize,
) -> usize {
    let (low, high) = if first < second {
        (first, second)
    } else {
        (second, first)
    };
    high.saturating_mul(high.saturating_sub(1))
        .checked_div(2)
        .unwrap_or_default()
        .saturating_add(low)
}

pub fn combo_index(cards: [Card; 2]) -> usize {
    let [first, second] = cards;
    index_of_cards(card_index(first), card_index(second))
}

pub fn combo(index: usize) -> Option<[Card; 2]> {
    let [low, high] = combo_cards(index)?;
    Some([card_at(low)?, card_at(high)?])
}

// A belief over a seat's hole cards: one non-negative weight per combo.
#[derive(Debug, Clone, PartialEq)]
pub struct Range {
    weights: Vec<f64>,
}

impl Range {
    pub fn uniform() -> Self {
        Self {
            weights: vec![1.0; COMBO_COUNT],
        }
    }

    pub fn empty() -> Self {
        Self {
            weights: vec![0.0; COMBO_COUNT],
        }
    }

    pub fn weight(
        &self,
        cards: [Card; 2],
    ) -> f64 {
        self.weights
            .get(combo_index(cards))
            .copied()
            .unwrap_or_default()
    }

    // Negative or non-finite weights are stored as zero.
    pub fn set_weight(
        &mut self,
        cards: [Card; 2],
        weight: f64,
    ) {
        if let Some(slot) = self.weights.get_mut(combo_index(cards)) {
            *slot = sanitized(weight);
        }
    }

    pub fn weights(&self) -> &[f64] { &self.weights }

    pub fn total(&self) -> f64 { self.weights.iter().sum() }

    // Weights scaled to sum to 1; if every weight would vanish, the range is
    // left unchanged.
    pub fn normalized(&self) -> Self {
        let total = self.total();
        if !(total.is_finite() && total > 0.0) {
            return self.clone();
        }
        Self {
            weights: self.weights.iter().map(|weight| weight / total).collect(),
        }
    }

    pub(super) fn scale_each(
        &mut self,
        factor: impl Fn(usize) -> f64,
    ) {
        for (index, weight) in self.weights.iter_mut().enumerate() {
            *weight = sanitized(*weight * factor(index));
        }
    }
}

fn sanitized(weight: f64) -> f64 {
    if weight.is_finite() {
        weight.max(0.0)
    } else {
        0.0
    }
}
