// What one seat may see of a game: the public state of the table, its own
// cards and the cards shown down. A front end draws the table from it alone,
// and a host sends it to each player, so nothing hidden ever leaves the host.

use std::time::Duration;

use super::{
    LastMove,
    Ledger,
    Outcome,
    Phase,
};
use crate::cards::Card;
use crate::chips::Chips;
use crate::game::{
    SeatId,
    SeatStatus,
    Table,
};

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Seating {
    // The player against the bots, who follow in their order.
    Bots,
    // People, named by seat.
    Players(Vec<String>),
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct SeatSnapshot {
    pub stack: Chips,
    pub status: SeatStatus,
    pub street_bet: Chips,
    pub last_move: Option<LastMove>,
    // The viewer's own cards, or cards shown down.
    pub hole_cards: Option<[Card; 2]>,
}

// In a snapshot the hero is the viewer: `Phase::HeroToAct` means it is the
// viewer's turn.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Snapshot {
    pub viewer: SeatId,
    pub seating: Seating,
    // The number of the current or last hand, from 1.
    pub hand_number: u32,
    pub seats: Vec<SeatSnapshot>,
    pub board: Vec<Card>,
    pub dealer: Option<SeatId>,
    pub to_act: Option<SeatId>,
    pub current_bet: Chips,
    pub pot: Chips,
    pub blinds_posted: Vec<(SeatId, Chips)>,
    pub last_action: Option<(SeatId, LastMove)>,
    pub outcome: Outcome,
    pub phase: Phase,
    pub can_rebuy: bool,
    // The viewer's chips minus the starting stack and their rebuys.
    pub net: i128,
    pub rebought: Chips,
    // Time already spent on the current decision or result.
    pub elapsed: Duration,
}

// What the game adds to the table and its ledger for a snapshot.
#[derive(Debug, Clone)]
pub struct Standing {
    pub viewer: SeatId,
    pub seating: Seating,
    pub hand_number: u32,
    pub phase: Phase,
    pub can_rebuy: bool,
    pub net: i128,
    pub rebought: Chips,
    pub elapsed: Duration,
}

impl Snapshot {
    pub fn build(
        table: &Table,
        ledger: &Ledger,
        standing: Standing,
    ) -> Self {
        Self {
            viewer: standing.viewer,
            seating: standing.seating,
            hand_number: standing.hand_number,
            seats: ledger.seats_seen_by(table, standing.viewer),
            board: table.board().to_vec(),
            dealer: table.dealer(),
            to_act: table.to_act(),
            current_bet: table.current_bet(),
            pot: table.pot(),
            blinds_posted: ledger.blinds_posted().to_vec(),
            last_action: ledger.last_action(),
            outcome: ledger.outcome().clone(),
            phase: standing.phase,
            can_rebuy: standing.can_rebuy,
            net: standing.net,
            rebought: standing.rebought,
            elapsed: standing.elapsed,
        }
    }

    pub fn seat(
        &self,
        seat: SeatId,
    ) -> Option<&SeatSnapshot> {
        self.seats.get(seat.index())
    }

    pub fn hand_over(&self) -> bool { matches!(self.phase, Phase::HandOver | Phase::Over(_)) }
}
