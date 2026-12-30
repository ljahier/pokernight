// What the table screen shows, independent of where it comes from. For now
// the scenes are fixed samples; the game engine will produce the same view.

use crate::cards::{
    Card,
    Rank,
    Suit,
};
use crate::paint::Persona;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scene {
    Turn,
    Waiting,
    Showdown,
    Over(EndReason),
}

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

#[derive(Debug, Clone)]
pub struct SeatView {
    pub persona: Persona,
    pub place: Place,
    pub stack: u32,
    pub badge: Option<Badge>,
    pub acting: bool,
    pub winner: bool,
    pub folded: bool,
    // Face-up cards; a seat in the hand without them shows two backs.
    pub cards: Option<[Card; 2]>,
    pub hand_name: Option<&'static str>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MarkerKind {
    Dealer,
    SmallBlind,
    BigBlind,
}

#[derive(Debug, Clone)]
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
        min_raise_to: u32,
        max_raise_to: u32,
    },
    Waiting,
    Showdown {
        can_rebuy: bool,
    },
    Over {
        can_rebuy: bool,
    },
}

#[derive(Debug, Clone)]
pub struct TableView {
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

fn card(
    rank: Rank,
    suit: Suit,
) -> Card {
    Card::new(rank, suit)
}

const HERO_CARDS: [(Rank, Suit); 2] = [(Rank::Ace, Suit::Hearts), (Rank::King, Suit::Clubs)];
const ADA_CARDS: [(Rank, Suit); 2] = [(Rank::Queen, Suit::Spades), (Rank::Jack, Suit::Spades)];
const BOARD: [(Rank, Suit); 5] = [
    (Rank::King, Suit::Hearts),
    (Rank::Seven, Suit::Spades),
    (Rank::Two, Suit::Diamonds),
    (Rank::Nine, Suit::Clubs),
    (Rank::King, Suit::Diamonds),
];

fn cards<const N: usize>(cards: [(Rank, Suit); N]) -> [Card; N] {
    cards.map(|(rank, suit)| card(rank, suit))
}

// Every card the samples can show, for painting them in advance.
pub fn sample_cards() -> (Vec<Card>, Vec<Card>) {
    let hands = [cards(HERO_CARDS), cards(ADA_CARDS)].concat();
    (hands, cards(BOARD).to_vec())
}

// The sample table for `scene`, at the table size and stakes of `settings`.
pub fn sample(
    scene: Scene,
    settings: Settings,
    rebought: u32,
) -> TableView {
    let big = settings.big_blind;
    let stack = settings.stack();
    let bet = big.saturating_mul(6);
    let raise = big.saturating_mul(18);
    let preflop_pot = big.saturating_mul(15);
    let board = cards(BOARD);
    let hero_cards = cards(HERO_CARDS);
    let won = preflop_pot.saturating_add(raise.saturating_mul(2));

    let places = bot_places(settings.bot_count);
    let bots = Persona::BOTS
        .iter()
        .zip(places)
        .enumerate()
        .map(|(index, (persona, place))| {
            let first = index == 0;
            let second = index == 1;
            let third = index == 2;
            let (badge, folded, cards) = match scene {
                Scene::Turn if first => (Some(Badge::Bet), false, None),
                Scene::Turn if second => (Some(Badge::Call), false, None),
                Scene::Waiting if second => (Some(Badge::Call), false, None),
                Scene::Waiting if first => (Some(Badge::Bet), false, None),
                Scene::Turn if third => (Some(Badge::Check), false, None),
                Scene::Waiting if third => (Some(Badge::AllIn), false, None),
                Scene::Showdown | Scene::Over(_) if first => {
                    (Some(Badge::Shows), false, Some(self::cards(ADA_CARDS)))
                }
                Scene::Over(EndReason::WonAll) => (Some(Badge::Out), true, None),
                _ => (Some(Badge::Fold), true, None),
            };
            SeatView {
                persona: *persona,
                place: Place(*place),
                stack: stack.saturating_sub(if first || second {
                    bet.saturating_add(big)
                } else {
                    big
                }),
                badge,
                acting: scene == Scene::Waiting && first,
                winner: false,
                folded,
                cards,
                hand_name: (cards.is_some()).then_some("Paire de rois"),
            }
        });

    let hero_won = matches!(
        scene,
        Scene::Showdown | Scene::Over(EndReason::WonAll | EndReason::HandLimit)
    );
    let hero_stack = match scene {
        Scene::Over(EndReason::Busted) => 0,
        Scene::Over(EndReason::WonAll) => stack.saturating_mul(
            u32::try_from(settings.bot_count)
                .unwrap_or(1)
                .saturating_add(1),
        ),
        _ if hero_won => stack.saturating_add(won),
        _ => stack.saturating_sub(big),
    };
    let hero = SeatView {
        persona: Persona::Hero,
        place: Place(0),
        stack: hero_stack,
        badge: match scene {
            Scene::Turn => None,
            Scene::Waiting => Some(Badge::Raise),
            Scene::Over(EndReason::Busted) => Some(Badge::Out),
            _ => Some(Badge::Wins),
        },
        acting: scene == Scene::Turn,
        winner: hero_won,
        folded: false,
        cards: Some(hero_cards),
        hand_name: Some(match scene {
            Scene::Turn | Scene::Waiting => "Paire de rois",
            _ => "Brelan de rois",
        }),
    };

    let flop = board.iter().take(3).copied().collect();
    let (shown_board, bets, pot) = match scene {
        Scene::Turn => (
            flop,
            vec![
                (Place(places.first().copied().unwrap_or(3)), bet),
                (Place(places.get(1).copied().unwrap_or(3)), bet),
            ],
            preflop_pot,
        ),
        Scene::Waiting => (
            flop,
            vec![
                (Place(0), raise),
                (Place(places.get(1).copied().unwrap_or(3)), bet),
            ],
            preflop_pot,
        ),
        _ => (board.to_vec(), Vec::new(), won),
    };
    let best = matches!(scene, Scene::Showdown)
        .then(|| vec![hero_cards[0], hero_cards[1], board[0], board[4], board[3]]);
    let dealer_place = places.last().copied().unwrap_or(3);
    let markers = match scene {
        Scene::Turn | Scene::Waiting => vec![
            (MarkerKind::Dealer, Place(dealer_place), None),
            (
                MarkerKind::SmallBlind,
                Place(0),
                Some(settings.small_blind()),
            ),
            (
                MarkerKind::BigBlind,
                Place(places.first().copied().unwrap_or(3)),
                Some(big),
            ),
        ],
        _ => vec![(MarkerKind::Dealer, Place(dealer_place), None)],
    };
    let dock = match scene {
        Scene::Turn => Dock {
            kind: DockKind::Turn {
                to_call: bet,
                current_bet: bet,
                min_raise_to: bet.saturating_mul(2),
                max_raise_to: hero_stack,
            },
            headline: String::new(),
            summary: String::new(),
        },
        Scene::Waiting => Dock {
            kind: DockKind::Waiting,
            headline: super::wording::thinking("Ada"),
            summary: super::wording::WAITING_DETAIL.to_owned(),
        },
        Scene::Showdown => Dock {
            kind: DockKind::Showdown {
                can_rebuy: hero_stack < stack,
            },
            headline: format!("Vous gagnez {}", super::wording::chips(won)),
            summary: "Brelan de rois, as et neuf en kickers. Bat la paire de rois d'Ada."
                .to_owned(),
        },
        Scene::Over(reason) => {
            let net = i64::from(hero_stack)
                .saturating_sub(i64::from(stack))
                .saturating_sub(i64::from(rebought));
            Dock {
                kind: DockKind::Over {
                    can_rebuy: reason == EndReason::Busted,
                },
                headline: super::wording::GAME_OVER.to_owned(),
                summary: format!(
                    "{} {}",
                    super::wording::end_reason(reason, settings.hand_limit.unwrap_or(0)),
                    super::wording::net_result(net, rebought)
                ),
            }
        }
    };
    let pot_label = if hero_won {
        "Vous gagnez".to_owned()
    } else {
        super::wording::POT.to_owned()
    };
    TableView {
        seats: std::iter::once(hero).chain(bots).collect(),
        board: shown_board,
        best,
        pot_label,
        pot,
        bets,
        markers,
        dock,
    }
}
