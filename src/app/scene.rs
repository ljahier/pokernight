// What the table screen shows, built from the game.

use super::wording;
use crate::cards::Card;
use crate::chips::Chips;
use crate::evaluator;
use crate::game::{
    SeatId,
    SeatStatus,
};
use crate::paint::Persona;
use crate::play::{
    End,
    Game,
    HERO,
    Move,
    Phase,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EndReason {
    Busted,
    WonAll,
    HandLimit,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Badge {
    Bet,
    Raise,
    AllIn,
    Call,
    Check,
    Fold,
    Wins,
    Shows,
    Out,
}

// One of the six places around the felt, clockwise from the bottom where the
// player sits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Place(pub usize);

impl Place {
    pub const HERO: Self = Self(0);

    pub fn is_hero(self) -> bool { self == Self::HERO }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SeatView {
    pub persona: Persona,
    pub place: Place,
    pub stack: u32,
    pub badge: Option<Badge>,
    // The amount of the move the badge shows, if it has one.
    pub badge_amount: Option<u32>,
    pub acting: bool,
    pub winner: bool,
    pub folded: bool,
    // Face-up cards; a seat in the hand without them shows two backs.
    pub cards: Option<[Card; 2]>,
    pub hand_name: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MarkerKind {
    Dealer,
    SmallBlind,
    BigBlind,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Dock {
    pub kind: DockKind,
    pub headline: String,
    pub summary: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DockKind {
    Turn {
        to_call: u32,
        current_bet: u32,
        // The lowest and highest raise, when raising is allowed.
        raise: Option<(u32, u32)>,
    },
    Waiting,
    Showdown {
        can_rebuy: bool,
    },
    Over {
        can_rebuy: bool,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TableView {
    // The number of the hand, from 1.
    pub hand: u32,
    pub seats: Vec<SeatView>,
    pub board: Vec<Card>,
    // The winning five at a showdown.
    pub best: Option<Vec<Card>>,
    pub pot_label: String,
    pub pot: u32,
    pub bets: Vec<(Place, u32)>,
    pub markers: Vec<(MarkerKind, Place, Option<u32>)>,
    pub dock: Dock,
}

impl TableView {
    pub fn hand_over(&self) -> bool {
        matches!(
            self.dock.kind,
            DockKind::Showdown { .. } | DockKind::Over { .. }
        )
    }

    pub fn seat(
        &self,
        place: Place,
    ) -> Option<&SeatView> {
        self.seats.iter().find(|seat| seat.place == place)
    }

    // Where the dealer button sits.
    pub fn dealer(&self) -> Option<Place> {
        self.markers
            .iter()
            .find(|(kind, ..)| *kind == MarkerKind::Dealer)
            .map(|(_, place, _)| *place)
    }

    pub fn bet(
        &self,
        place: Place,
    ) -> u32 {
        self.bets
            .iter()
            .find(|(at, _)| *at == place)
            .map_or(0, |(_, amount)| *amount)
    }
}

// The choices of the setup screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Settings {
    pub bot_count: usize,
    pub big_blind: u32,
    pub stack_big_blinds: u32,
    pub hand_limit: Option<u32>,
    pub turn_seconds: Option<u32>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            bot_count: 3,
            big_blind: 10,
            stack_big_blinds: 100,
            hand_limit: Some(50),
            turn_seconds: Some(30),
        }
    }
}

impl Settings {
    pub fn small_blind(self) -> u32 { self.big_blind / 2 }

    pub fn stack(self) -> u32 { self.big_blind.saturating_mul(self.stack_big_blinds) }
}

// The places the bots take for each table size, so the table stays balanced.
pub fn bot_places(bot_count: usize) -> &'static [usize] {
    match bot_count {
        1 => &[3],
        2 => &[2, 4],
        3 => &[1, 3, 5],
        4 => &[1, 2, 4, 5],
        _ => &[1, 2, 3, 4, 5],
    }
}

// The persona and the place around the felt of an engine seat: the player
// at the bottom, the bots in their order.
pub fn seat_look(
    seat: SeatId,
    bot_count: usize,
) -> (Persona, Place) {
    match seat.index().checked_sub(1) {
        None => (Persona::Hero, Place::HERO),
        Some(bot) => (
            Persona::BOTS.get(bot).copied().unwrap_or(Persona::Ada),
            Place(bot_places(bot_count).get(bot).copied().unwrap_or(3)),
        ),
    }
}

fn shown(amount: Chips) -> u32 { u32::try_from(amount.amount()).unwrap_or(u32::MAX) }

fn badge(played: Move) -> Badge {
    match played {
        Move::Fold => Badge::Fold,
        Move::Check => Badge::Check,
        Move::Call => Badge::Call,
        Move::Bet => Badge::Bet,
        Move::Raise => Badge::Raise,
        Move::AllIn => Badge::AllIn,
    }
}

// The name of the best hand `hole_cards` make with the board, once it can be
// named: a pocket pair before the flop, any hand after it.
fn hand_name(
    hole_cards: [Card; 2],
    board: &[Card],
) -> Option<String> {
    if board.is_empty() {
        let [first, second] = hole_cards;
        return (first.rank == second.rank).then(|| wording::pocket_pair(first.rank));
    }
    let cards: Vec<Card> = hole_cards.iter().chain(board).copied().collect();
    evaluator::evaluate(&cards)
        .ok()
        .map(|hand| wording::hand(&hand))
}

// What the table screen shows of `game`.
pub fn table_view(game: &Game) -> TableView {
    let table = game.table();
    let config = game.config();
    let phase = game.phase();
    let hand_over = matches!(phase, Phase::HandOver | Phase::Over(_));
    let outcome = game.outcome();
    let to_act = table.to_act();
    let board = table.board().to_vec();

    let seats = table
        .seats()
        .iter()
        .enumerate()
        .map(|(index, seat)| {
            let id = SeatId::new(index);
            let (persona, place) = seat_look(id, config.bot_count);
            let hero = id == HERO;
            let shown_cards = outcome
                .shown
                .iter()
                .find(|shown| shown.seat == id)
                .map(|shown| shown.hole_cards);
            let won = hand_over && outcome.wins.iter().any(|win| win.seat == id);
            let out = seat.status() == SeatStatus::Out;
            let cards = if hero { seat.hole_cards() } else { shown_cards };
            let last_move = game.last_move(id);
            let (badge, badge_amount) = if out {
                (Some(Badge::Out), None)
            } else if won {
                (Some(Badge::Wins), None)
            } else if hand_over && shown_cards.is_some() {
                (Some(Badge::Shows), None)
            } else {
                (
                    last_move.map(|played| badge(played.kind)),
                    last_move.and_then(|played| played.amount).map(shown),
                )
            };
            SeatView {
                persona,
                place,
                stack: shown(seat.stack()),
                badge,
                badge_amount,
                acting: to_act == Some(id),
                winner: won,
                folded: out || seat.status() == SeatStatus::Folded,
                cards,
                hand_name: cards.and_then(|cards| hand_name(cards, &board)),
            }
        })
        .collect();

    let street_bets: Chips = table.seats().iter().map(|seat| seat.street_bet()).sum();
    let bets = table
        .seats()
        .iter()
        .enumerate()
        .filter(|(_, seat)| !seat.street_bet().is_zero())
        .map(|(index, seat)| {
            (
                seat_look(SeatId::new(index), config.bot_count).1,
                shown(seat.street_bet()),
            )
        })
        .collect();
    let won_total: Chips = outcome.wins.iter().map(|win| win.amount).sum();
    let pot = if hand_over {
        won_total
    } else {
        table.pot().saturating_sub(street_bets)
    };

    let mut markers = Vec::new();
    if let Some(dealer) = table.dealer() {
        markers.push((
            MarkerKind::Dealer,
            seat_look(dealer, config.bot_count).1,
            None,
        ));
    }
    if !hand_over {
        for (kind, (seat, amount)) in [MarkerKind::SmallBlind, MarkerKind::BigBlind]
            .into_iter()
            .zip(game.blinds_posted())
        {
            markers.push((
                kind,
                seat_look(*seat, config.bot_count).1,
                Some(shown(*amount)),
            ));
        }
    }

    // The winning five light up when a hand was shown down.
    let best = hand_over
        .then(|| {
            let win = outcome.wins.iter().find(|win| win.hand.is_some())?;
            let hole_cards = table.seat(win.seat).ok()?.hole_cards()?;
            let cards: Vec<Card> = hole_cards.iter().chain(&board).copied().collect();
            evaluator::best_five(&cards).ok().map(|five| five.to_vec())
        })
        .flatten();

    let dock = dock(game, &phase, shown(pot));
    TableView {
        hand: game.hand_number(),
        seats,
        board,
        best,
        pot_label: wording::POT.to_owned(),
        pot: shown(pot),
        bets,
        markers,
        dock,
    }
}

fn dock(
    game: &Game,
    phase: &Phase,
    pot: u32,
) -> Dock {
    let config = game.config();
    let table = game.table();
    match phase {
        Phase::HeroToAct(legal) => Dock {
            kind: DockKind::Turn {
                to_call: shown(legal.call_amount),
                current_bet: shown(table.current_bet()),
                raise: legal
                    .raise
                    .map(|range| (shown(range.min_to), shown(range.max_to))),
            },
            headline: String::new(),
            summary: wording::to_call(shown(legal.call_amount), pot),
        },
        Phase::BotToAct(seat) => Dock {
            kind: DockKind::Waiting,
            headline: wording::thinking(wording::persona(seat_look(*seat, config.bot_count).0)),
            summary: game.last_action().map_or_else(
                || wording::WAITING_DETAIL.to_owned(),
                |(actor, played)| {
                    wording::action_line(
                        seat_look(actor, config.bot_count).0,
                        badge(played.kind),
                        played.amount.map(shown),
                    )
                },
            ),
        },
        Phase::HandOver => {
            let outcome = game.outcome();
            let mut winners: Vec<(SeatId, Chips)> = Vec::new();
            for win in &outcome.wins {
                match winners.iter_mut().find(|(seat, _)| *seat == win.seat) {
                    Some((_, amount)) => *amount = amount.saturating_add(win.amount),
                    None => winners.push((win.seat, win.amount)),
                }
            }
            let names: Vec<(Persona, u32)> = winners
                .iter()
                .map(|(seat, amount)| (seat_look(*seat, config.bot_count).0, shown(*amount)))
                .collect();
            let winning_hand = outcome.wins.iter().find_map(|win| win.hand.as_ref());
            Dock {
                kind: DockKind::Showdown {
                    can_rebuy: game.can_rebuy(),
                },
                headline: wording::winners(&names),
                summary: wording::won_with(winning_hand),
            }
        }
        Phase::Over(end) => {
            let reason = match end {
                End::Busted => EndReason::Busted,
                End::WonAll => EndReason::WonAll,
                End::HandLimit => EndReason::HandLimit,
            };
            Dock {
                kind: DockKind::Over {
                    can_rebuy: *end == End::Busted,
                },
                headline: wording::GAME_OVER.to_owned(),
                summary: format!(
                    "{} {}",
                    wording::end_reason(reason, config.hand_limit.unwrap_or_default()),
                    wording::net_result(game.net(), shown(game.rebought()))
                ),
            }
        }
    }
}
