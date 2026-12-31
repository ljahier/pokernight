mod error;

use std::fmt;

pub use self::error::Error;
use crate::cards::{
    Card,
    Deck,
};
use crate::chips::Chips;
use crate::evaluator::{
    self,
    HandRank,
};

pub const SEAT_COUNT_MIN: usize = 2;
pub const SEAT_COUNT_MAX: usize = 6;

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize,
)]
pub struct SeatId(usize);

impl SeatId {
    pub const fn new(index: usize) -> Self { Self(index) }

    pub const fn index(self) -> usize { self.0 }
}

impl fmt::Display for SeatId {
    fn fmt(
        &self,
        formatter: &mut fmt::Formatter<'_>,
    ) -> fmt::Result {
        self.0.fmt(formatter)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Blinds {
    small: Chips,
    big: Chips,
}

impl Blinds {
    pub fn build(
        small: Chips,
        big: Chips,
    ) -> Result<Self, Error> {
        if small.is_zero() || small > big {
            return Err(Error::InvalidBlinds {
                small,
                big,
            });
        }
        Ok(Self {
            small,
            big,
        })
    }

    pub fn small(self) -> Chips { self.small }

    pub fn big(self) -> Chips { self.big }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Street {
    Preflop,
    Flop,
    Turn,
    River,
}

impl Street {
    fn next(self) -> Option<Self> {
        match self {
            Self::Preflop => Some(Self::Flop),
            Self::Flop => Some(Self::Turn),
            Self::Turn => Some(Self::River),
            Self::River => None,
        }
    }

    fn card_count(self) -> usize {
        match self {
            Self::Preflop => 0,
            Self::Flop => 3,
            Self::Turn | Self::River => 1,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Action {
    Fold,
    Check,
    Call,
    // Bets and raises are both expressed as the street total the seat goes to.
    Raise { to: Chips },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum SeatStatus {
    Active,
    Folded,
    AllIn,
    // No chips left when the hand started.
    Out,
}

#[derive(Debug, Clone)]
pub struct Seat {
    stack: Chips,
    status: SeatStatus,
    hole_cards: Option<[Card; 2]>,
    street_bet: Chips,
    hand_contribution: Chips,
    needs_action: bool,
    can_raise: bool,
}

impl Seat {
    fn new(stack: Chips) -> Self {
        Self {
            stack,
            status: SeatStatus::Out,
            hole_cards: None,
            street_bet: Chips::ZERO,
            hand_contribution: Chips::ZERO,
            needs_action: false,
            can_raise: false,
        }
    }

    pub fn stack(&self) -> Chips { self.stack }

    pub fn status(&self) -> SeatStatus { self.status }

    pub fn hole_cards(&self) -> Option<[Card; 2]> { self.hole_cards }

    pub fn street_bet(&self) -> Chips { self.street_bet }

    pub fn hand_contribution(&self) -> Chips { self.hand_contribution }

    fn is_contender(&self) -> bool { matches!(self.status, SeatStatus::Active | SeatStatus::AllIn) }

    // Moves chips from the stack to the pot, capped at the stack, and returns
    // the amount actually committed.
    fn commit(
        &mut self,
        amount: Chips,
    ) -> Chips {
        let committed = amount.min(self.stack);
        self.stack = self.stack.saturating_sub(committed);
        self.street_bet = self.street_bet.saturating_add(committed);
        self.hand_contribution = self.hand_contribution.saturating_add(committed);
        if self.stack.is_zero() {
            self.status = SeatStatus::AllIn;
        }
        committed
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct RaiseRange {
    pub min_to: Chips,
    pub max_to: Chips,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct LegalActions {
    pub seat: SeatId,
    // What calling costs, capped at the stack; zero means the seat can check.
    pub call_amount: Chips,
    pub raise: Option<RaiseRange>,
}

impl LegalActions {
    pub fn can_check(&self) -> bool { self.call_amount.is_zero() }

    pub fn allows(
        &self,
        action: Action,
    ) -> bool {
        match action {
            Action::Fold => true,
            Action::Check => self.can_check(),
            Action::Call => !self.can_check(),
            Action::Raise {
                to,
            } => self
                .raise
                .is_some_and(|range| (range.min_to..=range.max_to).contains(&to)),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    HandStarted {
        dealer: SeatId,
    },
    BlindPosted {
        seat: SeatId,
        amount: Chips,
    },
    Folded {
        seat: SeatId,
    },
    Checked {
        seat: SeatId,
    },
    Called {
        seat: SeatId,
        amount: Chips,
        all_in: bool,
    },
    Bet {
        seat: SeatId,
        amount: Chips,
        all_in: bool,
    },
    Raised {
        seat: SeatId,
        to: Chips,
        all_in: bool,
    },
    StreetDealt {
        street: Street,
        cards: Vec<Card>,
    },
    UncalledBetReturned {
        seat: SeatId,
        amount: Chips,
    },
    ShowedDown {
        seat: SeatId,
        hole_cards: [Card; 2],
        hand: HandRank,
    },
    PotWon {
        seat: SeatId,
        amount: Chips,
        hand: Option<HandRank>,
    },
    HandEnded,
}

#[derive(Debug, Clone)]
struct Betting {
    deck: Deck,
    street: Street,
    current_bet: Chips,
    // Size of the last full bet or raise; the next raise must be at least as
    // large.
    raise_min: Chips,
    to_act: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Pot {
    amount: Chips,
    eligible: Vec<usize>,
}

#[derive(Debug, Clone)]
pub struct Table {
    seats: Vec<Seat>,
    blinds: Blinds,
    dealer: Option<usize>,
    board: Vec<Card>,
    betting: Option<Betting>,
}

impl Table {
    pub fn build(
        stacks: Vec<Chips>,
        blinds: Blinds,
    ) -> Result<Self, Error> {
        let seat_count = stacks.len();
        if !(SEAT_COUNT_MIN..=SEAT_COUNT_MAX).contains(&seat_count) {
            return Err(Error::InvalidSeatCount {
                seat_count,
            });
        }
        if let Some(index) = stacks.iter().position(|stack| stack.is_zero()) {
            return Err(Error::EmptyStack {
                seat: SeatId(index),
            });
        }
        stacks
            .iter()
            .try_fold(Chips::ZERO, |total, stack| total.checked_add(*stack))
            .ok_or(Error::ChipOverflow)?;
        Ok(Self {
            seats: stacks.into_iter().map(Seat::new).collect(),
            blinds,
            dealer: None,
            board: Vec::new(),
            betting: None,
        })
    }

    pub fn seats(&self) -> &[Seat] { &self.seats }

    pub fn seat(
        &self,
        seat: SeatId,
    ) -> Result<&Seat, Error> {
        self.seats.get(seat.0).ok_or(Error::SeatNotFound {
            seat,
        })
    }

    pub fn blinds(&self) -> Blinds { self.blinds }

    pub fn dealer(&self) -> Option<SeatId> { self.dealer.map(SeatId) }

    pub fn board(&self) -> &[Card] { &self.board }

    pub fn is_hand_in_progress(&self) -> bool { self.betting.is_some() }

    pub fn street(&self) -> Option<Street> { self.betting.as_ref().map(|betting| betting.street) }

    pub fn to_act(&self) -> Option<SeatId> {
        self.betting.as_ref().map(|betting| SeatId(betting.to_act))
    }

    pub fn current_bet(&self) -> Chips {
        self.betting
            .as_ref()
            .map_or(Chips::ZERO, |betting| betting.current_bet)
    }

    pub fn pot(&self) -> Chips { self.seats.iter().map(|seat| seat.hand_contribution).sum() }

    // Tops a seat up to `stack` between hands, as a cash-game rebuy, and
    // returns the chips added. A seat already at or above `stack` is left
    // unchanged.
    pub fn top_up(
        &mut self,
        seat: SeatId,
        stack: Chips,
    ) -> Result<Chips, Error> {
        if self.betting.is_some() {
            return Err(Error::HandInProgress);
        }
        let total = self.seats.iter().map(|seat| seat.stack).sum::<Chips>();
        let target = self.seats.get_mut(seat.0).ok_or(Error::SeatNotFound {
            seat,
        })?;
        let added = stack.saturating_sub(target.stack);
        total.checked_add(added).ok_or(Error::ChipOverflow)?;
        target.stack = target.stack.max(stack);
        Ok(added)
    }

    pub fn seats_with_chips(&self) -> usize {
        self.seats
            .iter()
            .filter(|seat| !seat.stack.is_zero())
            .count()
    }

    pub fn start_hand(
        &mut self,
        mut deck: Deck,
    ) -> Result<Vec<Event>, Error> {
        if self.betting.is_some() {
            return Err(Error::HandInProgress);
        }
        if self.seats_with_chips() < SEAT_COUNT_MIN {
            return Err(Error::NotEnoughPlayers);
        }
        for seat in &mut self.seats {
            *seat = Seat {
                status: if seat.stack.is_zero() {
                    SeatStatus::Out
                } else {
                    SeatStatus::Active
                },
                ..Seat::new(seat.stack)
            };
        }
        self.board.clear();

        let dealer = match self.dealer {
            Some(previous) => self.next_active_after(previous)?,
            None => self
                .seats
                .iter()
                .position(|seat| seat.status == SeatStatus::Active)
                .ok_or(Error::NotEnoughPlayers)?,
        };
        self.dealer = Some(dealer);
        let first_after_dealer = self.next_active_after(dealer)?;
        let (small_blind, big_blind) = if self.seats_with_chips() == SEAT_COUNT_MIN {
            // Heads-up, the dealer posts the small blind and acts first
            // preflop.
            (dealer, first_after_dealer)
        } else {
            (
                first_after_dealer,
                self.next_active_after(first_after_dealer)?,
            )
        };

        let mut events = vec![Event::HandStarted {
            dealer: SeatId(dealer),
        }];
        for (index, amount) in [
            (small_blind, self.blinds.small),
            (big_blind, self.blinds.big),
        ] {
            let posted = self.seat_mut(index)?.commit(amount);
            events.push(Event::BlindPosted {
                seat: SeatId(index),
                amount: posted,
            });
        }

        let dealing_order: Vec<usize> = self
            .seat_order_after(dealer)
            .filter(|index| self.seats.get(*index).is_some_and(Seat::is_contender))
            .collect();
        let first_cards = dealing_order
            .iter()
            .map(|index| Ok((*index, deck.draw()?)))
            .collect::<Result<Vec<_>, Error>>()?;
        for (index, first_card) in first_cards {
            let second_card = deck.draw()?;
            self.seat_mut(index)?.hole_cards = Some([first_card, second_card]);
        }

        for seat in &mut self.seats {
            seat.needs_action = seat.status == SeatStatus::Active;
            seat.can_raise = seat.needs_action;
        }
        let current_bet = self
            .seats
            .iter()
            .map(|seat| seat.street_bet)
            .max()
            .unwrap_or_default();
        self.betting = Some(Betting {
            deck,
            street: Street::Preflop,
            current_bet,
            raise_min: self.blinds.big,
            to_act: big_blind,
        });
        self.advance(&mut events)?;
        Ok(events)
    }

    pub fn legal_actions(&self) -> Option<LegalActions> {
        let betting = self.betting.as_ref()?;
        let seat = self.seats.get(betting.to_act)?;
        let call_amount = betting
            .current_bet
            .saturating_sub(seat.street_bet)
            .min(seat.stack);
        let max_to = seat.street_bet.saturating_add(seat.stack);
        let opponent_can_respond =
            self.seats.iter().enumerate().any(|(index, other)| {
                index != betting.to_act && other.status == SeatStatus::Active
            });
        let raise =
            (seat.can_raise && opponent_can_respond && max_to > betting.current_bet).then(|| {
                RaiseRange {
                    min_to: betting
                        .current_bet
                        .saturating_add(betting.raise_min)
                        .min(max_to),
                    max_to,
                }
            });
        Some(LegalActions {
            seat: SeatId(betting.to_act),
            call_amount,
            raise,
        })
    }

    pub fn apply(
        &mut self,
        seat: SeatId,
        action: Action,
    ) -> Result<Vec<Event>, Error> {
        let legal = self.legal_actions().ok_or(Error::NoHandInProgress)?;
        if legal.seat != seat {
            return Err(Error::NotYourTurn {
                expected: legal.seat,
                actual: seat,
            });
        }
        let Some(betting) = self.betting.as_mut() else {
            return Err(Error::NoHandInProgress);
        };
        let actor = self.seats.get_mut(seat.0).ok_or(Error::SeatNotFound {
            seat,
        })?;

        let event = match action {
            Action::Fold => {
                actor.status = SeatStatus::Folded;
                Event::Folded {
                    seat,
                }
            }
            Action::Check if legal.can_check() => Event::Checked {
                seat,
            },
            Action::Check => {
                return Err(Error::CannotCheck {
                    call_amount: legal.call_amount,
                });
            }
            Action::Call if legal.can_check() => return Err(Error::NothingToCall),
            Action::Call => {
                let amount = actor.commit(legal.call_amount);
                Event::Called {
                    seat,
                    amount,
                    all_in: actor.status == SeatStatus::AllIn,
                }
            }
            Action::Raise {
                to,
            } => {
                let range = legal.raise.ok_or(Error::RaiseNotAllowed)?;
                if !(range.min_to..=range.max_to).contains(&to) {
                    return Err(Error::InvalidRaise {
                        to,
                        min_to: range.min_to,
                        max_to: range.max_to,
                    });
                }
                actor.commit(to.saturating_sub(actor.street_bet));
                let all_in = actor.status == SeatStatus::AllIn;
                let increment = to.saturating_sub(betting.current_bet);
                let is_full_raise = increment >= betting.raise_min;
                let event = if betting.current_bet.is_zero() {
                    Event::Bet {
                        seat,
                        amount: to,
                        all_in,
                    }
                } else {
                    Event::Raised {
                        seat,
                        to,
                        all_in,
                    }
                };
                if is_full_raise {
                    betting.raise_min = increment;
                }
                betting.current_bet = to;
                for (index, other) in self.seats.iter_mut().enumerate() {
                    if index == seat.0 || other.status != SeatStatus::Active {
                        continue;
                    }
                    // An all-in raise smaller than a full raise does not reopen
                    // the betting for seats that have already acted.
                    other.can_raise = is_full_raise || other.needs_action;
                    other.needs_action = true;
                }
                event
            }
        };
        self.seat_mut(seat.0)?.needs_action = false;

        let mut events = vec![event];
        self.advance(&mut events)?;
        Ok(events)
    }

    // Moves the hand forward until a seat must act or the hand is over.
    fn advance(
        &mut self,
        events: &mut Vec<Event>,
    ) -> Result<(), Error> {
        // A hand goes through at most four streets.
        for _ in 0..4 {
            let contenders = self.seats.iter().filter(|seat| seat.is_contender()).count();
            if contenders == 1 {
                return self.award_uncontested(events);
            }
            if let Some(next) = self.next_to_act() {
                if let Some(betting) = self.betting.as_mut() {
                    betting.to_act = next;
                }
                return Ok(());
            }
            let Some(next_street) = self.street().and_then(Street::next) else {
                return self.showdown(events);
            };
            self.deal_street(next_street, events)?;
        }
        self.showdown(events)
    }

    fn next_to_act(&self) -> Option<usize> {
        let betting = self.betting.as_ref()?;
        let active: Vec<&Seat> = self
            .seats
            .iter()
            .filter(|seat| seat.status == SeatStatus::Active)
            .collect();
        let alone_and_matched = matches!(
            active.as_slice(),
            [seat] if seat.street_bet >= betting.current_bet
        );
        if alone_and_matched {
            return None;
        }
        self.seat_order_after(betting.to_act).find(|index| {
            self.seats
                .get(*index)
                .is_some_and(|seat| seat.status == SeatStatus::Active && seat.needs_action)
        })
    }

    fn deal_street(
        &mut self,
        street: Street,
        events: &mut Vec<Event>,
    ) -> Result<(), Error> {
        let dealer = self.dealer.unwrap_or_default();
        let Some(betting) = self.betting.as_mut() else {
            return Err(Error::NoHandInProgress);
        };
        let cards = (0..street.card_count())
            .map(|_| betting.deck.draw())
            .collect::<Result<Vec<Card>, _>>()?;
        self.board.extend(cards.iter().copied());
        betting.street = street;
        betting.current_bet = Chips::ZERO;
        betting.raise_min = self.blinds.big;
        betting.to_act = dealer;
        for seat in &mut self.seats {
            seat.street_bet = Chips::ZERO;
            seat.needs_action = seat.status == SeatStatus::Active;
            seat.can_raise = seat.needs_action;
        }
        events.push(Event::StreetDealt {
            street,
            cards,
        });
        Ok(())
    }

    fn award_uncontested(
        &mut self,
        events: &mut Vec<Event>,
    ) -> Result<(), Error> {
        let pot = self.pot();
        let winner = self
            .seats
            .iter()
            .position(Seat::is_contender)
            .ok_or(Error::NoHandInProgress)?;
        let seat = self.seat_mut(winner)?;
        seat.stack = seat.stack.saturating_add(pot);
        events.push(Event::PotWon {
            seat: SeatId(winner),
            amount: pot,
            hand: None,
        });
        self.finish_hand(events);
        Ok(())
    }

    fn showdown(
        &mut self,
        events: &mut Vec<Event>,
    ) -> Result<(), Error> {
        self.return_uncalled_bet(events)?;
        let dealer = self.dealer.unwrap_or_default();
        let contenders: Vec<(usize, HandRank)> = self
            .seat_order_after(dealer)
            .filter_map(|index| {
                let seat = self.seats.get(index)?;
                let hole_cards = seat.hole_cards.filter(|_| seat.is_contender())?;
                Some((index, hole_cards))
            })
            .map(|(index, hole_cards)| {
                let cards: Vec<Card> = hole_cards
                    .into_iter()
                    .chain(self.board.iter().copied())
                    .collect();
                let hand = evaluator::evaluate(&cards)?;
                events.push(Event::ShowedDown {
                    seat: SeatId(index),
                    hole_cards,
                    hand: hand.clone(),
                });
                Ok((index, hand))
            })
            .collect::<Result<_, Error>>()?;

        for pot in self.pots() {
            let best = contenders
                .iter()
                .filter(|(index, _)| pot.eligible.contains(index))
                .map(|(_, hand)| hand)
                .max();
            let winners: Vec<&(usize, HandRank)> = contenders
                .iter()
                .filter(|(index, hand)| pot.eligible.contains(index) && Some(hand) == best)
                .collect();
            let (share, remainder) = pot.amount.split(winners.len()).unwrap_or_default();
            // Odd chips go one at a time to the winners closest to the dealer's
            // left.
            let odd_chip_count = usize::try_from(remainder.amount()).unwrap_or_default();
            for (position, (index, hand)) in winners.into_iter().enumerate() {
                let odd_chip = if position < odd_chip_count {
                    Chips::new(1)
                } else {
                    Chips::ZERO
                };
                let amount = share.saturating_add(odd_chip);
                let seat = self.seat_mut(*index)?;
                seat.stack = seat.stack.saturating_add(amount);
                events.push(Event::PotWon {
                    seat: SeatId(*index),
                    amount,
                    hand: Some(hand.clone()),
                });
            }
        }
        self.finish_hand(events);
        Ok(())
    }

    // Gives back the part of the largest contribution that nobody matched.
    fn return_uncalled_bet(
        &mut self,
        events: &mut Vec<Event>,
    ) -> Result<(), Error> {
        let Some((top_index, top)) = self
            .seats
            .iter()
            .map(|seat| seat.hand_contribution)
            .enumerate()
            .max_by_key(|(_, contribution)| *contribution)
        else {
            return Ok(());
        };
        let second = self
            .seats
            .iter()
            .enumerate()
            .filter(|(index, _)| *index != top_index)
            .map(|(_, seat)| seat.hand_contribution)
            .max()
            .unwrap_or_default();
        let excess = top.saturating_sub(second);
        if excess.is_zero() {
            return Ok(());
        }
        let seat = self.seat_mut(top_index)?;
        seat.hand_contribution = second;
        seat.stack = seat.stack.saturating_add(excess);
        events.push(Event::UncalledBetReturned {
            seat: SeatId(top_index),
            amount: excess,
        });
        Ok(())
    }

    // Splits the contributions into a main pot and side pots. Each layer holds
    // what every seat put in between two consecutive contender contribution
    // levels, and only contenders who reached the top of the layer can win it.
    fn pots(&self) -> Vec<Pot> {
        let mut levels: Vec<Chips> = self
            .seats
            .iter()
            .filter(|seat| seat.is_contender())
            .map(|seat| seat.hand_contribution)
            .collect();
        levels.sort();
        levels.dedup();

        let mut pots: Vec<Pot> = Vec::with_capacity(levels.len());
        let mut floor = Chips::ZERO;
        for (position, level) in levels.iter().enumerate() {
            let is_top_level = position.checked_add(1) == Some(levels.len());
            let amount = self
                .seats
                .iter()
                .map(|seat| {
                    // Chips above the top contender level, from folded seats,
                    // join the last pot.
                    let ceiling = if is_top_level {
                        seat.hand_contribution
                    } else {
                        seat.hand_contribution.min(*level)
                    };
                    ceiling.saturating_sub(floor.min(seat.hand_contribution))
                })
                .sum();
            let eligible: Vec<usize> = self
                .seats
                .iter()
                .enumerate()
                .filter(|(_, seat)| seat.is_contender() && seat.hand_contribution >= *level)
                .map(|(index, _)| index)
                .collect();
            match pots.last_mut() {
                Some(last) if last.eligible == eligible => {
                    last.amount = last.amount.saturating_add(amount);
                }
                _ if amount.is_zero() => {}
                _ => pots.push(Pot {
                    amount,
                    eligible,
                }),
            }
            floor = *level;
        }
        pots
    }

    fn finish_hand(
        &mut self,
        events: &mut Vec<Event>,
    ) {
        for seat in &mut self.seats {
            seat.street_bet = Chips::ZERO;
            seat.hand_contribution = Chips::ZERO;
            seat.needs_action = false;
        }
        self.betting = None;
        events.push(Event::HandEnded);
    }

    // Every seat index once, starting just after `index` and ending with it.
    fn seat_order_after(
        &self,
        index: usize,
    ) -> impl Iterator<Item = usize> + use<> {
        let seat_count = self.seats.len();
        (index..seat_count)
            .chain(0..=index)
            .skip(1)
            .filter(move |next| *next < seat_count)
    }

    fn next_active_after(
        &self,
        index: usize,
    ) -> Result<usize, Error> {
        self.seat_order_after(index)
            .find(|next| {
                self.seats
                    .get(*next)
                    .is_some_and(|seat| seat.status == SeatStatus::Active)
            })
            .ok_or(Error::NotEnoughPlayers)
    }

    fn seat_mut(
        &mut self,
        index: usize,
    ) -> Result<&mut Seat, Error> {
        self.seats.get_mut(index).ok_or(Error::SeatNotFound {
            seat: SeatId(index),
        })
    }
}

#[cfg(test)]
mod tests {
    use std::assert_matches;

    use rand::rngs::StdRng;
    use rand::{
        RngExt,
        SeedableRng,
    };

    use super::{
        Action,
        Blinds,
        Error,
        Event,
        LegalActions,
        RaiseRange,
        SeatId,
        SeatStatus,
        Street,
        Table,
    };
    use crate::cards::{
        Card,
        Deck,
    };
    use crate::chips::Chips;

    fn chips(amount: u64) -> Chips { Chips::new(amount) }

    fn seat(index: usize) -> SeatId { SeatId::new(index) }

    fn cards(notation: &str) -> Vec<Card> {
        notation
            .split_whitespace()
            .map(|card| card.parse().expect("valid notation"))
            .collect()
    }

    fn table(stacks: &[u64]) -> Table {
        let blinds = Blinds::build(chips(5), chips(10)).expect("valid blinds");
        Table::build(stacks.iter().copied().map(chips).collect(), blinds).expect("valid table")
    }

    fn stacks(table: &Table) -> Vec<u64> {
        table
            .seats()
            .iter()
            .map(|seat| seat.stack().amount())
            .collect()
    }

    fn chips_in_play(table: &Table) -> u64 {
        table
            .seats()
            .iter()
            .map(|seat| seat.stack())
            .sum::<Chips>()
            .saturating_add(table.pot())
            .amount()
    }

    fn shuffled_deck(seed: u64) -> Deck { Deck::shuffled(&mut StdRng::seed_from_u64(seed)) }

    fn act(
        table: &mut Table,
        index: usize,
        action: Action,
    ) -> Vec<Event> {
        table
            .apply(seat(index), action)
            .unwrap_or_else(|error| panic!("seat {index} cannot {action:?}: {error}"))
    }

    #[test]
    fn rejects_invalid_tables() {
        let blinds = Blinds::build(chips(5), chips(10)).expect("valid blinds");
        assert_eq!(
            Table::build(vec![chips(100)], blinds).map(|_| ()),
            Err(Error::InvalidSeatCount {
                seat_count: 1
            })
        );
        assert_eq!(
            Table::build(vec![chips(100); 7], blinds).map(|_| ()),
            Err(Error::InvalidSeatCount {
                seat_count: 7
            })
        );
        assert_eq!(
            Table::build(vec![chips(100), Chips::ZERO], blinds).map(|_| ()),
            Err(Error::EmptyStack {
                seat: seat(1)
            })
        );
        assert_eq!(
            Table::build(vec![chips(u64::MAX), chips(1)], blinds).map(|_| ()),
            Err(Error::ChipOverflow)
        );
        assert_eq!(
            Blinds::build(chips(20), chips(10)),
            Err(Error::InvalidBlinds {
                small: chips(20),
                big: chips(10)
            })
        );
        assert_matches!(
            Blinds::build(Chips::ZERO, chips(10)),
            Err(Error::InvalidBlinds { .. })
        );
    }

    #[test]
    fn posts_blinds_left_of_the_dealer() {
        let mut table = table(&[1000, 1000, 1000]);
        let events = table.start_hand(shuffled_deck(1)).expect("hand starts");

        assert_eq!(
            events,
            vec![
                Event::HandStarted {
                    dealer: seat(0)
                },
                Event::BlindPosted {
                    seat: seat(1),
                    amount: chips(5)
                },
                Event::BlindPosted {
                    seat: seat(2),
                    amount: chips(10)
                },
            ]
        );
        assert_eq!(table.to_act(), Some(seat(0)));
        assert_eq!(table.pot(), chips(15));
        assert_eq!(table.street(), Some(Street::Preflop));
        assert!(table.seats().iter().all(|seat| seat.hole_cards().is_some()));
    }

    #[test]
    fn heads_up_dealer_posts_small_blind_and_acts_first_only_preflop() {
        let mut table = table(&[1000, 1000]);
        let events = table.start_hand(shuffled_deck(2)).expect("hand starts");

        assert_eq!(
            events.get(1),
            Some(&Event::BlindPosted {
                seat: seat(0),
                amount: chips(5)
            })
        );
        assert_eq!(table.to_act(), Some(seat(0)));
        act(&mut table, 0, Action::Call);
        act(&mut table, 1, Action::Check);
        assert_eq!(table.street(), Some(Street::Flop));
        assert_eq!(table.board().len(), 3);
        assert_eq!(table.to_act(), Some(seat(1)));
    }

    #[test]
    fn big_blind_gets_an_option_when_everyone_limps() {
        let mut table = table(&[1000, 1000, 1000]);
        table.start_hand(shuffled_deck(3)).expect("hand starts");
        act(&mut table, 0, Action::Call);
        act(&mut table, 1, Action::Call);

        assert_eq!(
            table.legal_actions(),
            Some(LegalActions {
                seat: seat(2),
                call_amount: Chips::ZERO,
                raise: Some(RaiseRange {
                    min_to: chips(20),
                    max_to: chips(1000)
                }),
            })
        );
        assert_eq!(
            table.apply(seat(2), Action::Call),
            Err(Error::NothingToCall)
        );
    }

    #[test]
    fn rejects_illegal_actions_without_changing_the_table() {
        let mut table = table(&[1000, 1000, 1000]);
        assert_eq!(
            table.apply(seat(0), Action::Fold),
            Err(Error::NoHandInProgress)
        );
        table.start_hand(shuffled_deck(4)).expect("hand starts");

        assert_eq!(
            table.start_hand(shuffled_deck(5)).map(|_| ()),
            Err(Error::HandInProgress)
        );
        assert_eq!(
            table.apply(seat(1), Action::Call),
            Err(Error::NotYourTurn {
                expected: seat(0),
                actual: seat(1)
            })
        );
        assert_eq!(
            table.apply(seat(0), Action::Check),
            Err(Error::CannotCheck {
                call_amount: chips(10)
            })
        );
        assert_eq!(
            table.apply(
                seat(0),
                Action::Raise {
                    to: chips(1001)
                }
            ),
            Err(Error::InvalidRaise {
                to: chips(1001),
                min_to: chips(20),
                max_to: chips(1000)
            })
        );
        assert_eq!(table.to_act(), Some(seat(0)));
        assert_eq!(table.pot(), chips(15));
    }

    #[test]
    fn a_raise_must_be_at_least_the_previous_raise() {
        let mut table = table(&[1000, 1000, 1000]);
        table.start_hand(shuffled_deck(6)).expect("hand starts");

        assert_eq!(
            table.apply(
                seat(0),
                Action::Raise {
                    to: chips(15)
                }
            ),
            Err(Error::InvalidRaise {
                to: chips(15),
                min_to: chips(20),
                max_to: chips(1000)
            })
        );
        act(
            &mut table,
            0,
            Action::Raise {
                to: chips(40),
            },
        );
        let range = table.legal_actions().and_then(|legal| legal.raise);
        assert_eq!(
            range,
            Some(RaiseRange {
                min_to: chips(70),
                max_to: chips(1000)
            })
        );
    }

    #[test]
    fn a_short_all_in_raise_does_not_reopen_the_betting() {
        let mut table = table(&[1000, 150, 1000]);
        table.start_hand(shuffled_deck(7)).expect("hand starts");
        act(
            &mut table,
            0,
            Action::Raise {
                to: chips(100),
            },
        );
        act(
            &mut table,
            1,
            Action::Raise {
                to: chips(150),
            },
        );

        let big_blind = table.legal_actions().expect("big blind to act");
        assert_eq!(big_blind.seat, seat(2));
        assert!(big_blind.raise.is_some(), "big blind has not acted yet");
        act(&mut table, 2, Action::Call);

        let raiser = table.legal_actions().expect("first raiser to act");
        assert_eq!(raiser.seat, seat(0));
        assert_eq!(raiser.call_amount, chips(50));
        assert_eq!(raiser.raise, None);
    }

    #[test]
    fn folding_to_the_last_player_awards_the_pot_without_showdown() {
        let mut table = table(&[1000, 1000, 1000]);
        table.start_hand(shuffled_deck(8)).expect("hand starts");
        act(&mut table, 0, Action::Fold);
        let events = act(&mut table, 1, Action::Fold);

        assert_eq!(
            events,
            vec![
                Event::Folded {
                    seat: seat(1)
                },
                Event::PotWon {
                    seat: seat(2),
                    amount: chips(15),
                    hand: None
                },
                Event::HandEnded,
            ]
        );
        assert!(!table.is_hand_in_progress());
        assert_eq!(stacks(&table), vec![1000, 995, 1005]);
    }

    #[test]
    fn the_dealer_button_moves_each_hand() {
        let mut table = table(&[1000, 1000, 1000]);
        for expected_dealer in [0, 1, 2, 0] {
            table.start_hand(shuffled_deck(9)).expect("hand starts");
            assert_eq!(table.dealer(), Some(seat(expected_dealer)));
            let first = table.to_act().expect("someone acts").index();
            act(&mut table, first, Action::Fold);
            let second = table.to_act().expect("someone acts").index();
            act(&mut table, second, Action::Fold);
        }
    }

    #[test]
    fn the_best_hand_wins_at_showdown() {
        let mut table = table(&[1000, 1000]);
        // Dealing order starts left of the dealer: seat 1, seat 0, then the
        // board.
        let deck = Deck::stacked(cards("Kc As Kd Ad 2h 7s 9d Jc 3h"));
        table.start_hand(deck).expect("hand starts");
        act(&mut table, 0, Action::Call);
        act(&mut table, 1, Action::Check);
        act(
            &mut table,
            1,
            Action::Raise {
                to: chips(20),
            },
        );
        act(&mut table, 0, Action::Call);
        act(&mut table, 1, Action::Check);
        act(&mut table, 0, Action::Check);
        act(&mut table, 1, Action::Check);
        let events = act(&mut table, 0, Action::Check);

        assert!(events.iter().any(|event| matches!(
            event,
            Event::PotWon { seat: winner, amount, hand: Some(hand) }
                if *winner == seat(0) && *amount == chips(60) && hand.to_string() == "pair of aces"
        )));
        assert_eq!(stacks(&table), vec![1030, 970]);
    }

    #[test]
    fn a_tied_pot_is_split_and_the_odd_chip_goes_left_of_the_dealer() {
        let mut table = table(&[1000, 1000, 1000]);
        let deck = Deck::stacked(cards("2c 3c 4c 2d 3d 4d Ts Js Qs Ks As"));
        table.start_hand(deck).expect("hand starts");
        act(&mut table, 0, Action::Call);
        act(&mut table, 1, Action::Fold);
        act(&mut table, 2, Action::Check);
        for _ in 0..3 {
            act(&mut table, 2, Action::Check);
            act(&mut table, 0, Action::Check);
        }

        assert_eq!(stacks(&table), vec![1002, 995, 1003]);
    }

    #[test]
    fn all_in_players_only_win_the_pots_they_contributed_to() {
        let mut table = table(&[100, 300, 500]);
        let deck = Deck::stacked(cards("Ks Qs As Kd Qd Ad 2c 7d 9h 3s 4c"));
        table.start_hand(deck).expect("hand starts");
        act(
            &mut table,
            0,
            Action::Raise {
                to: chips(100),
            },
        );
        act(
            &mut table,
            1,
            Action::Raise {
                to: chips(300),
            },
        );
        let events = act(&mut table, 2, Action::Call);

        let streets: Vec<Street> = events
            .iter()
            .filter_map(|event| match event {
                Event::StreetDealt {
                    street, ..
                } => Some(*street),
                _ => None,
            })
            .collect();
        assert_eq!(streets, vec![Street::Flop, Street::Turn, Street::River]);
        let winnings: Vec<(SeatId, Chips)> = events
            .iter()
            .filter_map(|event| match event {
                Event::PotWon {
                    seat,
                    amount,
                    ..
                } => Some((*seat, *amount)),
                _ => None,
            })
            .collect();
        assert_eq!(winnings, vec![(seat(0), chips(300)), (seat(1), chips(400))]);
        assert_eq!(stacks(&table), vec![300, 400, 200]);
    }

    #[test]
    fn an_unmatched_bet_is_returned_before_showdown() {
        let mut table = table(&[1000, 100]);
        let deck = Deck::stacked(cards("Ks As Kd Ad 2c 7d 9h 3s 4c"));
        table.start_hand(deck).expect("hand starts");
        act(
            &mut table,
            0,
            Action::Raise {
                to: chips(1000),
            },
        );
        let events = act(&mut table, 1, Action::Call);

        assert!(events.contains(&Event::UncalledBetReturned {
            seat: seat(0),
            amount: chips(900)
        }));
        assert_eq!(stacks(&table), vec![1100, 0]);
        assert_eq!(table.seats_with_chips(), 1);
        assert_eq!(
            table.start_hand(shuffled_deck(10)).map(|_| ()),
            Err(Error::NotEnoughPlayers)
        );
    }

    #[test]
    fn busted_seats_are_dealt_out_of_later_hands() {
        let mut table = table(&[1000, 100, 1000]);
        // Seat 1 goes all-in from the small blind and loses to seat 2.
        let deck = Deck::stacked(cards("7c As 2d 8d Ad 3h 2c Jd 9h 3s 4c"));
        table.start_hand(deck).expect("hand starts");
        act(&mut table, 0, Action::Fold);
        act(
            &mut table,
            1,
            Action::Raise {
                to: chips(100),
            },
        );
        act(&mut table, 2, Action::Call);
        assert_eq!(stacks(&table), vec![1000, 0, 1100]);

        table.start_hand(shuffled_deck(11)).expect("hand starts");
        assert_eq!(table.dealer(), Some(seat(2)));
        let busted = table.seat(seat(1)).expect("seat exists");
        assert_eq!(busted.status(), SeatStatus::Out);
        assert_eq!(busted.hole_cards(), None);
        // Heads-up now: the dealer posts the small blind.
        assert_eq!(
            table.seat(seat(2)).expect("seat exists").street_bet(),
            chips(5)
        );
    }

    #[test]
    fn random_play_conserves_chips_and_always_finishes_hands() {
        let mut rng = StdRng::seed_from_u64(42);
        let mut hands_played: u32 = 0;

        for game_number in 0..150 {
            let mut table = table(&[500, 800, 300, 1000, 50, 650]);
            let total = chips_in_play(&table);
            for hand_number in 0..100 {
                if table.seats_with_chips() < 2 {
                    break;
                }
                table
                    .start_hand(Deck::shuffled(&mut rng))
                    .expect("hand starts");
                hands_played = hands_played.saturating_add(1);
                // No-limit hands end long before this many actions.
                for _ in 0..200 {
                    let Some(legal) = table.legal_actions() else {
                        break;
                    };
                    let action = random_action(&mut rng, legal);
                    assert!(legal.allows(action));
                    table.apply(legal.seat, action).unwrap_or_else(|error| {
                        panic!("game {game_number}, hand {hand_number}, {action:?}: {error}")
                    });
                    assert_eq!(
                        chips_in_play(&table),
                        total,
                        "game {game_number}, hand {hand_number}"
                    );
                }
                assert!(!table.is_hand_in_progress());
                assert_eq!(table.pot(), Chips::ZERO);
            }
        }
        assert!(hands_played > 1000, "only {hands_played} hands played");
    }

    // Mostly passive with small raises and occasional all-ins, so games last
    // long enough to reach many different betting situations.
    fn random_action(
        rng: &mut StdRng,
        legal: LegalActions,
    ) -> Action {
        match (rng.random_range(0..20), legal.raise) {
            (0..=1, _) if !legal.can_check() => Action::Fold,
            (2..=3, Some(range)) => {
                let small_raise_max = range.min_to.saturating_add(range.min_to).min(range.max_to);
                Action::Raise {
                    to: chips(rng.random_range(range.min_to.amount()..=small_raise_max.amount())),
                }
            }
            (4, Some(range)) => Action::Raise {
                to: range.max_to,
            },
            _ if legal.can_check() => Action::Check,
            _ => Action::Call,
        }
    }

    #[test]
    fn top_up_refills_a_seat_between_hands_only() {
        let mut table = table(&[1000, 40, 1000]);
        assert_eq!(table.top_up(seat(1), chips(1000)), Ok(chips(960)));
        assert_eq!(stacks(&table), vec![1000, 1000, 1000]);
        assert_eq!(
            table.top_up(seat(0), chips(500)),
            Ok(Chips::ZERO),
            "never takes chips away"
        );
        assert_eq!(stacks(&table), vec![1000, 1000, 1000]);
        assert!(matches!(
            table.top_up(seat(9), chips(1000)),
            Err(Error::SeatNotFound { .. })
        ));

        table.start_hand(shuffled_deck(1)).expect("hand starts");
        assert_eq!(
            table.top_up(seat(0), chips(2000)),
            Err(Error::HandInProgress)
        );
    }
}
