use std::fmt;
use std::str::FromStr;

use rand::Rng;
use rand::seq::SliceRandom;

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum Error {
    #[error("the deck is empty")]
    EmptyDeck,
    #[error(
        "invalid card notation {notation:?}, expected a rank and a suit such as \"As\" or \"Td\""
    )]
    InvalidNotation { notation: String },
}

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize,
)]
pub enum Suit {
    Clubs,
    Diamonds,
    Hearts,
    Spades,
}

impl Suit {
    pub const ALL: [Self; 4] = [Self::Clubs, Self::Diamonds, Self::Hearts, Self::Spades];

    pub fn symbol(self) -> char {
        match self {
            Self::Clubs => 'c',
            Self::Diamonds => 'd',
            Self::Hearts => 'h',
            Self::Spades => 's',
        }
    }

    fn from_symbol(symbol: char) -> Option<Self> {
        Self::ALL.into_iter().find(|suit| suit.symbol() == symbol)
    }
}

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize,
)]
pub enum Rank {
    Two,
    Three,
    Four,
    Five,
    Six,
    Seven,
    Eight,
    Nine,
    Ten,
    Jack,
    Queen,
    King,
    Ace,
}

impl Rank {
    pub const ALL_DESCENDING: [Self; 13] = [
        Self::Ace,
        Self::King,
        Self::Queen,
        Self::Jack,
        Self::Ten,
        Self::Nine,
        Self::Eight,
        Self::Seven,
        Self::Six,
        Self::Five,
        Self::Four,
        Self::Three,
        Self::Two,
    ];

    pub fn symbol(self) -> char {
        match self {
            Self::Two => '2',
            Self::Three => '3',
            Self::Four => '4',
            Self::Five => '5',
            Self::Six => '6',
            Self::Seven => '7',
            Self::Eight => '8',
            Self::Nine => '9',
            Self::Ten => 'T',
            Self::Jack => 'J',
            Self::Queen => 'Q',
            Self::King => 'K',
            Self::Ace => 'A',
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Two => "two",
            Self::Three => "three",
            Self::Four => "four",
            Self::Five => "five",
            Self::Six => "six",
            Self::Seven => "seven",
            Self::Eight => "eight",
            Self::Nine => "nine",
            Self::Ten => "ten",
            Self::Jack => "jack",
            Self::Queen => "queen",
            Self::King => "king",
            Self::Ace => "ace",
        }
    }

    pub fn plural_name(self) -> &'static str {
        match self {
            Self::Two => "twos",
            Self::Three => "threes",
            Self::Four => "fours",
            Self::Five => "fives",
            Self::Six => "sixes",
            Self::Seven => "sevens",
            Self::Eight => "eights",
            Self::Nine => "nines",
            Self::Ten => "tens",
            Self::Jack => "jacks",
            Self::Queen => "queens",
            Self::King => "kings",
            Self::Ace => "aces",
        }
    }

    fn from_symbol(symbol: char) -> Option<Self> {
        Self::ALL_DESCENDING
            .into_iter()
            .find(|rank| rank.symbol() == symbol.to_ascii_uppercase())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct Card {
    pub rank: Rank,
    pub suit: Suit,
}

impl Card {
    pub fn new(
        rank: Rank,
        suit: Suit,
    ) -> Self {
        Self {
            rank,
            suit,
        }
    }
}

impl fmt::Display for Card {
    fn fmt(
        &self,
        formatter: &mut fmt::Formatter<'_>,
    ) -> fmt::Result {
        write!(formatter, "{}{}", self.rank.symbol(), self.suit.symbol())
    }
}

impl FromStr for Card {
    type Err = Error;

    fn from_str(notation: &str) -> Result<Self, Self::Err> {
        let invalid = || Error::InvalidNotation {
            notation: notation.to_owned(),
        };
        let mut symbols = notation.chars();
        let (Some(rank_symbol), Some(suit_symbol), None) =
            (symbols.next(), symbols.next(), symbols.next())
        else {
            return Err(invalid());
        };
        let rank = Rank::from_symbol(rank_symbol).ok_or_else(invalid)?;
        let suit = Suit::from_symbol(suit_symbol).ok_or_else(invalid)?;
        Ok(Self::new(rank, suit))
    }
}

pub fn full_deck() -> Vec<Card> {
    Suit::ALL
        .into_iter()
        .flat_map(|suit| {
            Rank::ALL_DESCENDING
                .into_iter()
                .map(move |rank| Card::new(rank, suit))
        })
        .collect()
}

#[derive(Debug, Clone)]
pub struct Deck {
    // The next card to draw is at the end, so drawing is a cheap pop.
    remaining: Vec<Card>,
}

impl Deck {
    pub fn shuffled<R: Rng + ?Sized>(rng: &mut R) -> Self {
        let mut remaining = full_deck();
        remaining.shuffle(rng);
        Self {
            remaining,
        }
    }

    // Deals `cards` in the given order, for scripted hands.
    pub fn stacked(cards: Vec<Card>) -> Self {
        let mut remaining = cards;
        remaining.reverse();
        Self {
            remaining,
        }
    }

    pub fn draw(&mut self) -> Result<Card, Error> { self.remaining.pop().ok_or(Error::EmptyDeck) }

    pub fn len(&self) -> usize { self.remaining.len() }

    pub fn is_empty(&self) -> bool { self.remaining.is_empty() }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use rand::SeedableRng;
    use rand::rngs::StdRng;

    use super::{
        Card,
        Deck,
        Error,
        Rank,
        Suit,
    };

    #[test]
    fn parses_and_displays_card_notation() {
        let card: Card = "Td".parse().expect("valid notation");
        assert_eq!(card, Card::new(Rank::Ten, Suit::Diamonds));
        assert_eq!(card.to_string(), "Td");
    }

    #[test]
    fn rejects_invalid_card_notation() {
        for notation in ["", "A", "Asx", "1s", "Ax"] {
            assert_eq!(
                notation.parse::<Card>(),
                Err(Error::InvalidNotation {
                    notation: notation.to_owned()
                })
            );
        }
    }

    #[test]
    fn shuffled_deck_holds_52_distinct_cards() {
        let mut deck = Deck::shuffled(&mut StdRng::seed_from_u64(7));
        let cards: HashSet<Card> = (0..52)
            .map(|_| deck.draw().expect("deck has 52 cards"))
            .collect();
        assert_eq!(cards.len(), 52);
        assert_eq!(deck.draw(), Err(Error::EmptyDeck));
    }

    #[test]
    fn stacked_deck_deals_in_order() {
        let first: Card = "As".parse().expect("valid notation");
        let second: Card = "Kh".parse().expect("valid notation");
        let mut deck = Deck::stacked(vec![first, second]);
        assert_eq!(deck.draw(), Ok(first));
        assert_eq!(deck.draw(), Ok(second));
        assert!(deck.is_empty());
    }
}
