// What happened in the current hand, kept from the table's events for a
// front end to show: each seat's last move and street bet, the blinds and
// how the hand ended. Games against the bots and between players share it.

use super::{
    LastMove,
    Move,
    Outcome,
    SeatSnapshot,
    Shown,
    Win,
};
use crate::chips::Chips;
use crate::game::{
    Event,
    SeatId,
    SeatStatus,
    Table,
};

#[derive(Debug, Clone)]
pub struct Ledger {
    moves: Vec<Option<LastMove>>,
    // The seat that moved last in the current betting round.
    last_actor: Option<SeatId>,
    // What each seat has put in on the current street.
    street_bets: Vec<Chips>,
    // The small then the big blind of the current hand.
    blinds_posted: Vec<(SeatId, Chips)>,
    outcome: Outcome,
}

impl Ledger {
    pub fn new(seat_count: usize) -> Self {
        Self {
            moves: vec![None; seat_count],
            last_actor: None,
            street_bets: vec![Chips::ZERO; seat_count],
            blinds_posted: Vec::new(),
            outcome: Outcome::default(),
        }
    }

    pub fn last_move(
        &self,
        seat: SeatId,
    ) -> Option<LastMove> {
        self.moves.get(seat.index()).copied().flatten()
    }

    // The latest move of the current betting round and who made it.
    pub fn last_action(&self) -> Option<(SeatId, LastMove)> {
        let seat = self.last_actor?;
        Some((seat, self.last_move(seat)?))
    }

    pub fn blinds_posted(&self) -> &[(SeatId, Chips)] { &self.blinds_posted }

    pub fn outcome(&self) -> &Outcome { &self.outcome }

    // Every seat as `viewer` may see it: its own cards, and the others' only
    // once they are shown down.
    pub fn seats_seen_by(
        &self,
        table: &Table,
        viewer: SeatId,
    ) -> Vec<SeatSnapshot> {
        table
            .seats()
            .iter()
            .enumerate()
            .map(|(index, seat)| {
                let id = SeatId::new(index);
                let shown = self
                    .outcome
                    .shown
                    .iter()
                    .find(|shown| shown.seat == id)
                    .map(|shown| shown.hole_cards);
                SeatSnapshot {
                    stack: seat.stack(),
                    status: seat.status(),
                    street_bet: seat.street_bet(),
                    last_move: self.last_move(id),
                    hole_cards: if id == viewer {
                        seat.hole_cards()
                    } else {
                        shown
                    },
                }
            })
            .collect()
    }

    // Takes in what `table` reported; `table` is its state after the events.
    pub fn record(
        &mut self,
        table: &Table,
        events: &[Event],
    ) {
        for event in events {
            match event {
                Event::HandStarted {
                    ..
                } => {
                    self.moves.fill(None);
                    self.last_actor = None;
                    self.street_bets.fill(Chips::ZERO);
                    self.blinds_posted.clear();
                    self.outcome = Outcome::default();
                }
                Event::BlindPosted {
                    seat,
                    amount,
                } => {
                    self.add_street_bet(*seat, *amount);
                    self.blinds_posted.push((*seat, *amount));
                }
                Event::Folded {
                    seat,
                } => self.set_move(*seat, Move::Fold, None),
                Event::Checked {
                    seat,
                } => self.set_move(*seat, Move::Check, None),
                Event::Called {
                    seat,
                    amount,
                    all_in,
                } => {
                    let total = self.add_street_bet(*seat, *amount);
                    if *all_in {
                        self.set_move(*seat, Move::AllIn, Some(total));
                    } else {
                        self.set_move(*seat, Move::Call, Some(*amount));
                    }
                }
                Event::Bet {
                    seat,
                    amount,
                    all_in,
                } => {
                    let total = self.add_street_bet(*seat, *amount);
                    self.set_move(
                        *seat,
                        if *all_in { Move::AllIn } else { Move::Bet },
                        Some(total),
                    );
                }
                Event::Raised {
                    seat,
                    to,
                    all_in,
                } => {
                    if let Some(bet) = self.street_bets.get_mut(seat.index()) {
                        *bet = *to;
                    }
                    self.set_move(
                        *seat,
                        if *all_in { Move::AllIn } else { Move::Raise },
                        Some(*to),
                    );
                }
                // A new round clears what the seats still in it did.
                Event::StreetDealt {
                    ..
                } => {
                    self.last_actor = None;
                    self.street_bets.fill(Chips::ZERO);
                    for (index, last) in self.moves.iter_mut().enumerate() {
                        let still_acting = table
                            .seat(SeatId::new(index))
                            .is_ok_and(|seat| seat.status() == SeatStatus::Active);
                        if still_acting {
                            *last = None;
                        }
                    }
                }
                Event::ShowedDown {
                    seat,
                    hole_cards,
                    hand,
                } => self.outcome.shown.push(Shown {
                    seat: *seat,
                    hole_cards: *hole_cards,
                    hand: hand.clone(),
                }),
                Event::PotWon {
                    seat,
                    amount,
                    hand,
                } => self.outcome.wins.push(Win {
                    seat: *seat,
                    amount: *amount,
                    hand: hand.clone(),
                }),
                Event::UncalledBetReturned {
                    ..
                }
                | Event::HandEnded => {}
            }
        }
    }

    // Adds `amount` to what `seat` put in on the street and returns the new
    // total.
    fn add_street_bet(
        &mut self,
        seat: SeatId,
        amount: Chips,
    ) -> Chips {
        self.street_bets
            .get_mut(seat.index())
            .map_or(amount, |bet| {
                *bet = bet.saturating_add(amount);
                *bet
            })
    }

    fn set_move(
        &mut self,
        seat: SeatId,
        kind: Move,
        amount: Option<Chips>,
    ) {
        if let Some(last) = self.moves.get_mut(seat.index()) {
            *last = Some(LastMove {
                kind,
                amount,
            });
            self.last_actor = Some(seat);
        }
    }
}
