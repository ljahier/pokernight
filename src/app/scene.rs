// What the table screen shows, built from the snapshot of the player's seat.

use super::wording;
use crate::cards::Card;
use crate::chips::Chips;
use crate::evaluator;
use crate::game::{
    SeatId,
    SeatStatus,
};
use crate::net::Lobby;
use crate::paint::Persona;
use crate::play::{
    End,
    Move,
    Phase,
    Seating,
    Snapshot,
};
use crate::room::Rules;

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
    // The letter on the avatar.
    pub initial: char,
    pub name: String,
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
    // What a table with friends takes from the settings: all but the bots.
    pub fn rules(self) -> Rules {
        Rules {
            big_blind: self.big_blind,
            stack_big_blinds: self.stack_big_blinds,
            hand_limit: self.hand_limit,
            turn_seconds: self.turn_seconds,
        }
    }

    // The settings of a table with friends of `player_count` seats.
    pub fn of_rules(
        rules: Rules,
        player_count: usize,
    ) -> Self {
        Self {
            bot_count: player_count.saturating_sub(1),
            big_blind: rules.big_blind,
            stack_big_blinds: rules.stack_big_blinds,
            hand_limit: rules.hand_limit,
            turn_seconds: rules.turn_seconds,
        }
    }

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

// How a seat looks at the table: its avatar's colours and letter, its name
// and its place around the felt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Look {
    pub persona: Persona,
    pub initial: char,
    pub name: String,
    pub place: Place,
}

// The viewer sits at the bottom. Against the bots, they follow in their
// order; between players, the others follow clockwise from the viewer, each
// with the colours of a bot and their own name.
pub fn seat_look(
    snapshot: &Snapshot,
    seat: SeatId,
) -> Look {
    look_of(
        &snapshot.seating,
        snapshot.viewer,
        snapshot.seats.len(),
        seat,
    )
}

// The players of a lobby as they will sit, the receiver at the bottom.
pub fn lobby_looks(lobby: &Lobby) -> Vec<Look> {
    let seating = Seating::Players(lobby.players.clone());
    let count = lobby.players.len();
    (0..count)
        .map(|seat| look_of(&seating, SeatId::new(lobby.you), count, SeatId::new(seat)))
        .collect()
}

// `seat` at a table of `count` seats seen by `viewer`.
fn look_of(
    seating: &Seating,
    viewer: SeatId,
    count: usize,
    seat: SeatId,
) -> Look {
    let hero = |initial| Look {
        persona: Persona::Hero,
        initial,
        name: wording::persona(Persona::Hero).to_owned(),
        place: Place::HERO,
    };
    let opponent = |offset: usize, count: usize, name: Option<&String>| {
        let persona = Persona::BOTS.get(offset).copied().unwrap_or(Persona::Ada);
        let name = name
            .cloned()
            .unwrap_or_else(|| wording::persona(persona).to_owned());
        Look {
            persona,
            initial: initial_of(&name).unwrap_or_else(|| persona.initial()),
            name,
            place: Place(bot_places(count).get(offset).copied().unwrap_or(3)),
        }
    };
    match seating {
        Seating::Bots => match seat.index().checked_sub(1) {
            None => hero(Persona::Hero.initial()),
            Some(bot) => opponent(bot, count.saturating_sub(1), None),
        },
        Seating::Players(names) => {
            let offset = seat
                .index()
                .checked_add(count)
                .and_then(|shifted| shifted.checked_sub(viewer.index()))
                .and_then(|shifted| shifted.checked_rem(count))
                .unwrap_or_default();
            match offset.checked_sub(1) {
                None => hero(
                    names
                        .get(seat.index())
                        .and_then(|name| initial_of(name))
                        .unwrap_or_else(|| Persona::Hero.initial()),
                ),
                Some(other) => opponent(other, count.saturating_sub(1), names.get(seat.index())),
            }
        }
    }
}

fn initial_of(name: &str) -> Option<char> { name.chars().next()?.to_uppercase().next() }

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

// What the table screen shows of `snapshot`.
pub fn table_view(snapshot: &Snapshot) -> TableView {
    let hand_over = snapshot.hand_over();
    let outcome = &snapshot.outcome;
    let board = snapshot.board.clone();
    let place = |seat: SeatId| seat_look(snapshot, seat).place;

    let seats = snapshot
        .seats
        .iter()
        .enumerate()
        .map(|(index, seat)| {
            let id = SeatId::new(index);
            let look = seat_look(snapshot, id);
            let shown_cards = outcome
                .shown
                .iter()
                .find(|shown| shown.seat == id)
                .map(|shown| shown.hole_cards);
            let won = hand_over && outcome.wins.iter().any(|win| win.seat == id);
            let out = seat.status == SeatStatus::Out;
            let cards = seat.hole_cards;
            let last_move = seat.last_move;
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
                persona: look.persona,
                initial: look.initial,
                name: look.name,
                place: look.place,
                stack: shown(seat.stack),
                badge,
                badge_amount,
                acting: snapshot.to_act == Some(id),
                winner: won,
                folded: out || seat.status == SeatStatus::Folded,
                cards,
                hand_name: cards.and_then(|cards| hand_name(cards, &board)),
            }
        })
        .collect();

    let bets = snapshot
        .seats
        .iter()
        .enumerate()
        .filter(|(_, seat)| !seat.street_bet.is_zero())
        .map(|(index, seat)| (place(SeatId::new(index)), shown(seat.street_bet)))
        .collect();
    let won_total: Chips = outcome.wins.iter().map(|win| win.amount).sum();
    // Everything put in so far, the bets of the current street included.
    let pot = if hand_over { won_total } else { snapshot.pot };

    let mut markers = Vec::new();
    if let Some(dealer) = snapshot.dealer {
        markers.push((MarkerKind::Dealer, place(dealer), None));
    }
    if !hand_over {
        for (kind, (seat, amount)) in [MarkerKind::SmallBlind, MarkerKind::BigBlind]
            .into_iter()
            .zip(&snapshot.blinds_posted)
        {
            markers.push((kind, place(*seat), Some(shown(*amount))));
        }
    }

    // The winning five light up when a hand was shown down.
    let best = hand_over
        .then(|| {
            let win = outcome.wins.iter().find(|win| win.hand.is_some())?;
            let hole_cards = outcome
                .shown
                .iter()
                .find(|shown| shown.seat == win.seat)?
                .hole_cards;
            let cards: Vec<Card> = hole_cards.iter().chain(&board).copied().collect();
            evaluator::best_five(&cards).ok().map(|five| five.to_vec())
        })
        .flatten();

    let dock = dock(snapshot, shown(pot));
    TableView {
        hand: snapshot.hand_number,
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
    snapshot: &Snapshot,
    pot: u32,
) -> Dock {
    match &snapshot.phase {
        Phase::HeroToAct(legal) => Dock {
            kind: DockKind::Turn {
                to_call: shown(legal.call_amount),
                current_bet: shown(snapshot.current_bet),
                raise: legal
                    .raise
                    .map(|range| (shown(range.min_to), shown(range.max_to))),
            },
            headline: String::new(),
            summary: wording::to_call(shown(legal.call_amount), pot),
        },
        Phase::OpponentToAct(seat) => Dock {
            kind: DockKind::Waiting,
            headline: wording::thinking(&seat_look(snapshot, *seat).name),
            summary: snapshot.last_action.map_or_else(
                || wording::WAITING_DETAIL.to_owned(),
                |(actor, played)| {
                    let look = seat_look(snapshot, actor);
                    wording::action_line(
                        &look.name,
                        look.place.is_hero(),
                        badge(played.kind),
                        played.amount.map(shown),
                    )
                },
            ),
        },
        Phase::HandOver => {
            let outcome = &snapshot.outcome;
            let mut winners: Vec<(SeatId, Chips)> = Vec::new();
            for win in &outcome.wins {
                match winners.iter_mut().find(|(seat, _)| *seat == win.seat) {
                    Some((_, amount)) => *amount = amount.saturating_add(win.amount),
                    None => winners.push((win.seat, win.amount)),
                }
            }
            let names: Vec<(String, bool, u32)> = winners
                .iter()
                .map(|(seat, amount)| {
                    let look = seat_look(snapshot, *seat);
                    (look.name, look.place.is_hero(), shown(*amount))
                })
                .collect();
            let winning_hand = outcome.wins.iter().find_map(|win| win.hand.as_ref());
            Dock {
                kind: DockKind::Showdown {
                    can_rebuy: snapshot.can_rebuy,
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
                    can_rebuy: snapshot.can_rebuy && *end == End::Busted,
                },
                headline: wording::GAME_OVER.to_owned(),
                summary: format!(
                    "{} {}",
                    wording::end_reason(reason, snapshot.hand_number),
                    wording::net_result(snapshot.net, shown(snapshot.rebought))
                ),
            }
        }
    }
}
