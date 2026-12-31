use std::fmt;

use crate::cards::{
    Card,
    Rank,
    Suit,
};

const HAND_SIZE: usize = 5;
const CARD_COUNT_MAX: usize = 7;

// Every straight from the highest to the lowest; the wheel plays the ace low.
const STRAIGHTS: [[Rank; HAND_SIZE]; 10] = [
    [Rank::Ace, Rank::King, Rank::Queen, Rank::Jack, Rank::Ten],
    [Rank::King, Rank::Queen, Rank::Jack, Rank::Ten, Rank::Nine],
    [Rank::Queen, Rank::Jack, Rank::Ten, Rank::Nine, Rank::Eight],
    [Rank::Jack, Rank::Ten, Rank::Nine, Rank::Eight, Rank::Seven],
    [Rank::Ten, Rank::Nine, Rank::Eight, Rank::Seven, Rank::Six],
    [Rank::Nine, Rank::Eight, Rank::Seven, Rank::Six, Rank::Five],
    [Rank::Eight, Rank::Seven, Rank::Six, Rank::Five, Rank::Four],
    [Rank::Seven, Rank::Six, Rank::Five, Rank::Four, Rank::Three],
    [Rank::Six, Rank::Five, Rank::Four, Rank::Three, Rank::Two],
    [Rank::Five, Rank::Four, Rank::Three, Rank::Two, Rank::Ace],
];

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum Error {
    #[error("a hand is evaluated from 5 to 7 cards, got {card_count}")]
    InvalidCardCount { card_count: usize },
}

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize,
)]
pub enum HandCategory {
    HighCard,
    Pair,
    TwoPair,
    ThreeOfAKind,
    Straight,
    Flush,
    FullHouse,
    FourOfAKind,
    StraightFlush,
}

impl fmt::Display for HandCategory {
    fn fmt(
        &self,
        formatter: &mut fmt::Formatter<'_>,
    ) -> fmt::Result {
        let name = match self {
            Self::HighCard => "high card",
            Self::Pair => "pair",
            Self::TwoPair => "two pair",
            Self::ThreeOfAKind => "three of a kind",
            Self::Straight => "straight",
            Self::Flush => "flush",
            Self::FullHouse => "full house",
            Self::FourOfAKind => "four of a kind",
            Self::StraightFlush => "straight flush",
        };
        formatter.write_str(name)
    }
}

// Ordering compares the category first, then the tiebreakers from the most to
// the least significant, which is exactly how poker hands are ranked.
#[derive(
    Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize,
)]
pub struct HandRank {
    category: HandCategory,
    tiebreakers: Vec<Rank>,
}

impl HandRank {
    pub fn category(&self) -> HandCategory { self.category }

    pub fn tiebreakers(&self) -> &[Rank] { &self.tiebreakers }
}

impl fmt::Display for HandRank {
    fn fmt(
        &self,
        formatter: &mut fmt::Formatter<'_>,
    ) -> fmt::Result {
        let top = self.tiebreakers.first().copied();
        let second = self.tiebreakers.get(1).copied();
        let name = |rank: Option<Rank>| rank.map(Rank::name).unwrap_or_default();
        let plural = |rank: Option<Rank>| rank.map(Rank::plural_name).unwrap_or_default();
        match self.category {
            HandCategory::HighCard => write!(formatter, "high card, {}", name(top)),
            HandCategory::Pair => write!(formatter, "pair of {}", plural(top)),
            HandCategory::TwoPair => {
                write!(
                    formatter,
                    "two pair, {} and {}",
                    plural(top),
                    plural(second)
                )
            }
            HandCategory::ThreeOfAKind => write!(formatter, "three {}", plural(top)),
            HandCategory::Straight => write!(formatter, "straight, {} high", name(top)),
            HandCategory::Flush => write!(formatter, "flush, {} high", name(top)),
            HandCategory::FullHouse => write!(
                formatter,
                "full house, {} full of {}",
                plural(top),
                plural(second)
            ),
            HandCategory::FourOfAKind => write!(formatter, "four {}", plural(top)),
            HandCategory::StraightFlush if top == Some(Rank::Ace) => {
                formatter.write_str("royal flush")
            }
            HandCategory::StraightFlush => {
                write!(formatter, "straight flush, {} high", name(top))
            }
        }
    }
}

pub fn evaluate(cards: &[Card]) -> Result<HandRank, Error> {
    if !(HAND_SIZE..=CARD_COUNT_MAX).contains(&cards.len()) {
        return Err(Error::InvalidCardCount {
            card_count: cards.len(),
        });
    }

    let flush_ranks = flush_ranks(cards);
    if let Some(ranks) = &flush_ranks
        && let Some(straight) = best_straight(ranks)
    {
        return Ok(rank(HandCategory::StraightFlush, straight));
    }

    let groups = rank_groups(cards);
    let counts: Vec<usize> = groups.iter().map(|group| group.count).collect();
    let hand = match counts.as_slice() {
        [4, ..] => rank(HandCategory::FourOfAKind, grouped_ranks(&groups, 1, 1)),
        [3, 2 | 3, ..] => rank(
            HandCategory::FullHouse,
            groups.iter().take(2).map(|group| group.rank).collect(),
        ),
        _ if let Some(ranks) = &flush_ranks => rank(
            HandCategory::Flush,
            ranks.iter().copied().take(HAND_SIZE).collect(),
        ),
        _ if let Some(straight) = best_straight(&distinct_ranks(cards)) => {
            rank(HandCategory::Straight, straight)
        }
        [3, ..] => rank(HandCategory::ThreeOfAKind, grouped_ranks(&groups, 1, 2)),
        [2, 2, ..] => rank(HandCategory::TwoPair, grouped_ranks(&groups, 2, 1)),
        [2, ..] => rank(HandCategory::Pair, grouped_ranks(&groups, 1, 3)),
        _ => rank(HandCategory::HighCard, grouped_ranks(&groups, 0, HAND_SIZE)),
    };
    Ok(hand)
}

// The five cards that make the best hand of `cards`: the ones to light up at a
// showdown. Of equal fives, the first in the order of `cards` is kept.
pub fn best_five(cards: &[Card]) -> Result<[Card; HAND_SIZE], Error> {
    let best = evaluate(cards)?;
    let count = cards.len();
    // Every choice of five is the hand minus the cards at two skipped
    // positions; with five cards there is nothing to skip.
    let skips: Vec<(usize, usize)> = match count {
        HAND_SIZE => vec![(count, count)],
        6 => (0..count).map(|skip| (skip, count)).collect(),
        _ => (0..count)
            .flat_map(|first| (first.saturating_add(1)..count).map(move |second| (first, second)))
            .collect(),
    };
    skips
        .into_iter()
        .filter_map(|(first, second)| {
            let five: Vec<Card> = cards
                .iter()
                .enumerate()
                .filter(|(index, _)| *index != first && *index != second)
                .map(|(_, card)| *card)
                .collect();
            <[Card; HAND_SIZE]>::try_from(five).ok()
        })
        .find(|five| evaluate(five).is_ok_and(|hand| hand == best))
        .ok_or(Error::InvalidCardCount {
            card_count: count,
        })
}

// Every straight as a rank bit mask and its ranks from the highest, in the
// order of `STRAIGHTS`; bit n stands for the rank of ordinal n (two is 0).
const STRAIGHT_MASKS: [(u16, [u32; HAND_SIZE]); 10] = [
    (0x1F00, [12, 11, 10, 9, 8]),
    (0x0F80, [11, 10, 9, 8, 7]),
    (0x07C0, [10, 9, 8, 7, 6]),
    (0x03E0, [9, 8, 7, 6, 5]),
    (0x01F0, [8, 7, 6, 5, 4]),
    (0x00F8, [7, 6, 5, 4, 3]),
    (0x007C, [6, 5, 4, 3, 2]),
    (0x003E, [5, 4, 3, 2, 1]),
    (0x001F, [4, 3, 2, 1, 0]),
    (0x100F, [3, 2, 1, 0, 12]),
];

const RANK_BITS: [u16; 13] = [
    0x0001, 0x0002, 0x0004, 0x0008, 0x0010, 0x0020, 0x0040, 0x0080, 0x0100, 0x0200, 0x0400, 0x0800,
    0x1000,
];

// An allocation-free strength of a seven-card hand that orders exactly like
// `evaluate`: the category, then up to five tiebreaker ranks of four bits
// each, from the most significant.
pub fn strength(cards: &[Card; CARD_COUNT_MAX]) -> u32 {
    let mut suit_masks = [0_u16; 4];
    let mut rank_counts = [0_u8; 13];
    for card in cards {
        let ordinal = rank_ordinal(card.rank);
        let bit = rank_bit(ordinal);
        if let Some(mask) = suit_masks.get_mut(suit_ordinal(card.suit)) {
            *mask |= bit;
        }
        if let Some(count) = usize::try_from(ordinal)
            .ok()
            .and_then(|index| rank_counts.get_mut(index))
        {
            *count = count.saturating_add(1);
        }
    }
    let rank_mask = suit_masks.iter().fold(0, |mask, suit| mask | suit);
    let flush_mask = suit_masks.into_iter().find(|mask| mask.count_ones() >= 5);

    if let Some(straight) = flush_mask.and_then(straight_ranks) {
        return pack(HandCategory::StraightFlush, straight.into_iter());
    }
    let ranks_with = |count_min: u8| -> u16 {
        (0..13_u32)
            .filter(|ordinal| {
                usize::try_from(*ordinal)
                    .ok()
                    .and_then(|index| rank_counts.get(index))
                    .is_some_and(|count| *count >= count_min)
            })
            .fold(0, |mask, ordinal| mask | rank_bit(ordinal))
    };
    let quads = ranks_with(4);
    let trips = ranks_with(3);
    let pairs = ranks_with(2);

    if let Some(quad) = highest_ranks(quads).next() {
        let kickers = highest_ranks(rank_mask & !rank_bit(quad)).take(1);
        return pack(HandCategory::FourOfAKind, [quad].into_iter().chain(kickers));
    }
    if let Some(trip) = highest_ranks(trips).next()
        && let Some(pair) = highest_ranks(pairs & !rank_bit(trip)).next()
    {
        return pack(HandCategory::FullHouse, [trip, pair].into_iter());
    }
    if let Some(mask) = flush_mask {
        return pack(HandCategory::Flush, highest_ranks(mask).take(HAND_SIZE));
    }
    if let Some(straight) = straight_ranks(rank_mask) {
        return pack(HandCategory::Straight, straight.into_iter());
    }
    if let Some(trip) = highest_ranks(trips).next() {
        let kickers = highest_ranks(rank_mask & !rank_bit(trip)).take(2);
        return pack(
            HandCategory::ThreeOfAKind,
            [trip].into_iter().chain(kickers),
        );
    }
    let mut top_pairs = highest_ranks(pairs);
    match (top_pairs.next(), top_pairs.next()) {
        (Some(high), Some(low)) => {
            let kickers = highest_ranks(rank_mask & !rank_bit(high) & !rank_bit(low)).take(1);
            pack(
                HandCategory::TwoPair,
                [high, low].into_iter().chain(kickers),
            )
        }
        (Some(pair), None) => {
            let kickers = highest_ranks(rank_mask & !rank_bit(pair)).take(3);
            pack(HandCategory::Pair, [pair].into_iter().chain(kickers))
        }
        _ => pack(
            HandCategory::HighCard,
            highest_ranks(rank_mask).take(HAND_SIZE),
        ),
    }
}

fn rank_ordinal(rank: Rank) -> u32 {
    match rank {
        Rank::Two => 0,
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
    }
}

fn suit_ordinal(suit: Suit) -> usize {
    match suit {
        Suit::Clubs => 0,
        Suit::Diamonds => 1,
        Suit::Hearts => 2,
        Suit::Spades => 3,
    }
}

fn rank_bit(ordinal: u32) -> u16 {
    usize::try_from(ordinal)
        .ok()
        .and_then(|index| RANK_BITS.get(index))
        .copied()
        .unwrap_or_default()
}

// The rank ordinals present in `mask`, from the highest.
fn highest_ranks(mask: u16) -> impl Iterator<Item = u32> {
    (0..13_u32)
        .rev()
        .filter(move |ordinal| mask & rank_bit(*ordinal) != 0)
}

fn straight_ranks(mask: u16) -> Option<[u32; HAND_SIZE]> {
    STRAIGHT_MASKS
        .iter()
        .find(|(straight, _)| mask & straight == *straight)
        .map(|(_, ranks)| *ranks)
}

fn pack(
    category: HandCategory,
    tiebreakers: impl Iterator<Item = u32>,
) -> u32 {
    let category_value = match category {
        HandCategory::HighCard => 0,
        HandCategory::Pair => 1,
        HandCategory::TwoPair => 2,
        HandCategory::ThreeOfAKind => 3,
        HandCategory::Straight => 4,
        HandCategory::Flush => 5,
        HandCategory::FullHouse => 6,
        HandCategory::FourOfAKind => 7,
        HandCategory::StraightFlush => 8,
    };
    tiebreakers
        .chain(std::iter::repeat(0))
        .take(HAND_SIZE)
        .fold(category_value, |packed: u32, rank| {
            packed.saturating_mul(16).saturating_add(rank)
        })
}

fn rank(
    category: HandCategory,
    tiebreakers: Vec<Rank>,
) -> HandRank {
    HandRank {
        category,
        tiebreakers,
    }
}

struct RankGroup {
    rank: Rank,
    count: usize,
}

// Groups of equal rank, the largest group first and higher ranks first among
// groups of the same size.
fn rank_groups(cards: &[Card]) -> Vec<RankGroup> {
    let mut groups: Vec<RankGroup> = Rank::ALL_DESCENDING
        .into_iter()
        .map(|rank| RankGroup {
            rank,
            count: cards.iter().filter(|card| card.rank == rank).count(),
        })
        .filter(|group| group.count > 0)
        .collect();
    groups.sort_by(|left, right| {
        right
            .count
            .cmp(&left.count)
            .then(right.rank.cmp(&left.rank))
    });
    groups
}

// The ranks of the leading `group_count` groups, followed by the highest
// `kicker_count` ranks among the other cards.
fn grouped_ranks(
    groups: &[RankGroup],
    group_count: usize,
    kicker_count: usize,
) -> Vec<Rank> {
    let (leading, rest) = groups.split_at(group_count.min(groups.len()));
    let mut kickers: Vec<Rank> = rest.iter().map(|group| group.rank).collect();
    kickers.sort_by(|left, right| right.cmp(left));
    leading
        .iter()
        .map(|group| group.rank)
        .chain(kickers.into_iter().take(kicker_count))
        .collect()
}

fn distinct_ranks(cards: &[Card]) -> Vec<Rank> {
    Rank::ALL_DESCENDING
        .into_iter()
        .filter(|rank| cards.iter().any(|card| card.rank == *rank))
        .collect()
}

// The ranks of the flush suit from the highest, when at least five cards share
// a suit.
fn flush_ranks(cards: &[Card]) -> Option<Vec<Rank>> {
    Suit::ALL.into_iter().find_map(|suit| {
        let suited: Vec<Card> = cards
            .iter()
            .copied()
            .filter(|card| card.suit == suit)
            .collect();
        (suited.len() >= HAND_SIZE).then(|| distinct_ranks(&suited))
    })
}

fn best_straight(ranks: &[Rank]) -> Option<Vec<Rank>> {
    STRAIGHTS
        .iter()
        .find(|straight| straight.iter().all(|rank| ranks.contains(rank)))
        .map(|straight| straight.to_vec())
}

#[cfg(test)]
mod tests {
    use std::cmp::Ordering;

    use rand::SeedableRng;
    use rand::rngs::StdRng;
    use rand::seq::SliceRandom;

    use super::{
        Error,
        HandCategory,
        HandRank,
        evaluate,
        strength,
    };
    use crate::cards::{
        self,
        Card,
    };

    fn hand(notation: &str) -> HandRank {
        let cards: Vec<Card> = notation
            .split_whitespace()
            .map(|card| card.parse().expect("valid notation"))
            .collect();
        evaluate(&cards).expect("valid card count")
    }

    #[test]
    fn detects_every_category() {
        let cases = [
            ("As Kd 9h 7c 4s 3d 2h", HandCategory::HighCard),
            ("As Ad 9h 7c 4s 3d 2h", HandCategory::Pair),
            ("As Ad 9h 9c 4s 3d 2h", HandCategory::TwoPair),
            ("As Ad Ah 9c 4s 3d 2h", HandCategory::ThreeOfAKind),
            ("9s 8d 7h 6c 5s Kd 2h", HandCategory::Straight),
            ("As Js 9s 7s 4s 3d 2h", HandCategory::Flush),
            ("As Ad Ah 9c 9s 3d 2h", HandCategory::FullHouse),
            ("As Ad Ah Ac 9s 3d 2h", HandCategory::FourOfAKind),
            ("9s 8s 7s 6s 5s Kd 2h", HandCategory::StraightFlush),
        ];
        for (notation, category) in cases {
            assert_eq!(hand(notation).category(), category, "{notation}");
        }
    }

    #[test]
    fn categories_rank_in_poker_order() {
        let ascending = [
            "As Kd 9h 7c 4s",
            "2s 2d 3h 4c 5d",
            "2s 2d 3h 3c 4d",
            "2s 2d 2h 3c 4d",
            "Ad 2s 3h 4c 5d",
            "2s 3s 4s 5s 7s",
            "2s 2d 2h 3c 3d",
            "2s 2d 2h 2c 3d",
            "As 2s 3s 4s 5s",
        ];
        let ranks: Vec<HandRank> = ascending.into_iter().map(hand).collect();
        assert!(ranks.windows(2).all(|pair| pair[0] < pair[1]));
    }

    #[test]
    fn kickers_break_ties() {
        assert!(hand("As Ad Kh 7c 4s") > hand("Ah Ac Qh 7d 4d"));
        assert!(hand("Ks Kd 9h 9c As") > hand("Kh Kc 9s 9d Qs"));
        assert!(hand("As Ad 9h 7c 5s") > hand("Ah Ac 9s 7d 4d"));
    }

    #[test]
    fn identical_values_tie_whatever_the_suits() {
        assert_eq!(
            hand("As Kd 9h 7c 4s").cmp(&hand("Ah Kc 9s 7d 4d")),
            Ordering::Equal
        );
    }

    #[test]
    fn wheel_is_the_lowest_straight() {
        let wheel = hand("As 2d 3h 4c 5s Kd Kh");
        assert_eq!(wheel.category(), HandCategory::Straight);
        assert!(wheel < hand("2s 3d 4h 5c 6s"));
        assert_eq!(wheel.to_string(), "straight, five high");
    }

    #[test]
    fn best_five_of_seven_are_used() {
        // A board pair plus a better pocket pair makes two pair with the best
        // kicker.
        let two_pair = hand("Qs Qd 8h 8c As 2d 3h");
        assert_eq!(two_pair.category(), HandCategory::TwoPair);
        assert_eq!(two_pair.to_string(), "two pair, queens and eights");
        // Three pairs: only the best two count, the third can serve as kicker.
        assert_eq!(hand("Ks Kd 9h 9c 7s 7d 2h"), hand("Kh Kc 9s 9d 7h 3c 2d"));
        // Two sets make a full house with the higher set on top.
        assert_eq!(
            hand("9s 9d 9h 4c 4s 4d 2h").to_string(),
            "full house, nines full of fours"
        );
    }

    #[test]
    fn best_five_are_the_cards_of_the_best_hand() {
        let cards: Vec<Card> = "Ks Kd 9h 9c 7s 7d 2h"
            .split_whitespace()
            .map(|card| card.parse().expect("valid notation"))
            .collect();
        let five = super::best_five(&cards).expect("seven cards");
        assert_eq!(evaluate(&five), evaluate(&cards));
        for card in ["Ks", "Kd", "9h", "9c"] {
            assert!(
                five.contains(&card.parse().expect("valid notation")),
                "{card}"
            );
        }
        assert!(super::best_five(&cards[..4]).is_err());
    }

    #[test]
    fn flush_uses_the_five_highest_suited_cards() {
        assert_eq!(hand("As Ks 9s 7s 4s 3s 2s"), hand("Ah Kh 9h 7h 4h"));
    }

    #[test]
    fn straight_flush_beats_a_bigger_flush_on_the_board() {
        let straight_flush = hand("5h 6h 7h 8h 9h Ah Kh");
        assert_eq!(straight_flush.category(), HandCategory::StraightFlush);
        assert_eq!(straight_flush.to_string(), "straight flush, nine high");
        assert_eq!(hand("As Ks Qs Js Ts").to_string(), "royal flush");
    }

    #[test]
    fn rejects_invalid_card_counts() {
        let four: Vec<Card> = ["As", "Kd", "9h", "7c"]
            .into_iter()
            .map(|card| card.parse().expect("valid notation"))
            .collect();
        assert_eq!(
            evaluate(&four),
            Err(Error::InvalidCardCount {
                card_count: 4
            })
        );
    }

    #[test]
    fn strength_orders_hands_exactly_like_evaluate() {
        let mut rng = StdRng::seed_from_u64(11);
        let mut deck = cards::full_deck();
        let hands: Vec<([Card; 7], HandRank, u32)> = (0..4_000)
            .map(|_| {
                deck.shuffle(&mut rng);
                let seven: [Card; 7] = deck[..7].try_into().expect("seven cards");
                let rank = evaluate(&seven).expect("valid card count");
                (seven, rank, strength(&seven))
            })
            .collect();
        for pair in hands.windows(2) {
            let (left_cards, left_rank, left_strength) = &pair[0];
            let (right_cards, right_rank, right_strength) = &pair[1];
            assert_eq!(
                left_rank.cmp(right_rank),
                left_strength.cmp(right_strength),
                "{left_cards:?} vs {right_cards:?}"
            );
        }
        let categories: std::collections::HashSet<HandCategory> =
            hands.iter().map(|(_, rank, _)| rank.category()).collect();
        assert!(categories.len() >= 7, "{categories:?}");
    }

    #[test]
    fn strength_matches_evaluate_on_edge_cases() {
        let cases = [
            ("As 2d 3h 4c 5s Kd Kh", "2s 3d 4h 5c 6s 9d 9h"),
            ("Ks Kd 9h 9c 7s 7d 2h", "Kh Kc 9s 9d 7h 3c 2d"),
            ("9s 9d 9h 4c 4s 4d 2h", "9c 9d 9h 5c 5s 2d 3h"),
            ("5h 6h 7h 8h 9h Ah Kh", "As Ks Qs Js 9s 2d 3h"),
            ("As Ad Ah Ac Ks 2d 3h", "As Ad Ah Ac Qs Qd Qh"),
        ];
        for (left, right) in cases {
            let seven = |notation: &str| -> [Card; 7] {
                notation
                    .split_whitespace()
                    .map(|card| card.parse().expect("valid notation"))
                    .collect::<Vec<Card>>()
                    .try_into()
                    .expect("seven cards")
            };
            let (left, right) = (seven(left), seven(right));
            assert_eq!(
                evaluate(&left)
                    .expect("valid")
                    .cmp(&evaluate(&right).expect("valid")),
                strength(&left).cmp(&strength(&right)),
                "{left:?} vs {right:?}"
            );
        }
    }
}
