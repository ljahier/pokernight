use crate::chips::Chips;
use crate::game::{
    Action,
    Event,
    LegalActions,
    SEAT_COUNT_MAX,
    Seat,
    SeatStatus,
    Street,
    Table,
};
use crate::solver::Error;

// Fold, call, two raise sizes and all-in.
pub(super) const ACTION_COUNT_MAX: usize = 5;
pub(super) const NODE_COUNT_MAX: usize = 50_000;
const RAISE_COUNT_MAX_HEADS_UP: u32 = 3;
const RAISE_COUNT_MAX_MULTIWAY: u32 = 2;
// The streets after the current one are played out in the tree with fewer
// choices, so that it stays small: one bet size plus all-in, and fewer
// raises.
const LATER_RAISE_COUNT_MAX_HEADS_UP: u32 = 2;
const LATER_RAISE_COUNT_MAX_MULTIWAY: u32 = 1;
const LATER_FRACTION: (u64, u64) = (3, 4);
const CONTENDER_COUNT_THREE_WAY: usize = 3;
// When the tree stops before the river, as in pots of many players, all-in
// is offered only when the effective stack is at most this many pots: deeper
// all-ins would look like the only way to win more than one bet.
const ALL_IN_STACK_TO_POT_MAX: (u64, u64) = (5, 2);
// How many streets a tree can span: the current one and up to three more.
pub(super) const STREET_COUNT: usize = 4;

// A pot layer of a showdown, in big blinds, that only the seats of the
// `eligible` bit mask can win.
#[derive(Debug, Clone, Copy)]
pub(super) struct Layer {
    pub amount: f64,
    pub eligible: u8,
}

#[derive(Debug, Clone)]
pub(super) struct Decision {
    pub seat: usize,
    // How many streets after the current one this decision is played on.
    pub street: usize,
    pub actions: Vec<Action>,
    pub children: Vec<usize>,
    // Offset of the node's first action among all the decision actions of
    // the tree; infosets are laid out as `slot * bucket_count + bucket *
    // action_count + action`.
    pub slot: usize,
}

#[derive(Debug, Clone)]
pub(super) enum Node {
    Decision(Decision),
    // Everybody else folded: each seat's net result in big blinds.
    FoldOut {
        values: [f64; SEAT_COUNT_MAX],
    },
    // The street ended or every contender is all-in: the remaining
    // contenders show down on the sampled runout.
    Showdown {
        contributions: [f64; SEAT_COUNT_MAX],
        layer_start: usize,
        layer_end: usize,
    },
}

#[derive(Debug, Clone)]
pub(super) struct Tree {
    pub nodes: Vec<Node>,
    pub layers: Vec<Layer>,
    pub slot_count: usize,
    // Bit mask of the seats that act somewhere in the tree.
    pub acting_seats: u8,
}

pub(super) const ROOT: usize = 0;

pub(super) fn seat_bit(seat: usize) -> u8 {
    u32::try_from(seat)
        .ok()
        .and_then(|shift| 1_u8.checked_shl(shift))
        .unwrap_or_default()
}

pub(super) fn is_contender(seat: &Seat) -> bool {
    matches!(seat.status(), SeatStatus::Active | SeatStatus::AllIn)
}

pub(super) fn build(table: &Table) -> Result<Tree, Error> {
    let mut contributions = [Chips::ZERO; SEAT_COUNT_MAX];
    for (contribution, seat) in contributions.iter_mut().zip(table.seats()) {
        *contribution = seat.hand_contribution();
    }
    let root_street = table.street().ok_or(Error::NoDecision)?;
    // The deepest tree within the node limit: to the river when it fits, a
    // street less otherwise, as in pots of many players. Trees are built from
    // the shallowest, which is cheap, until one is too large.
    let deepest = street_index(Street::River).saturating_sub(street_index(root_street));
    let mut fitting = None;
    for depth in 0..=deepest {
        let mut builder = Builder {
            tree: Tree {
                nodes: Vec::new(),
                layers: Vec::new(),
                slot_count: 0,
                acting_seats: 0,
            },
            big_blind: table.blinds().big(),
            root_street,
            last_street: street_index(root_street).saturating_add(depth),
        };
        match builder.decision(table, contributions, 0) {
            Ok(_) => fitting = Some(builder.tree),
            Err(Error::TreeTooLarge {
                ..
            }) => break,
            Err(error) => return Err(error),
        }
    }
    fitting.ok_or(Error::TreeTooLarge {
        node_count_max: NODE_COUNT_MAX,
    })
}

// The abstract actions of a decision, each legal in the engine, sorted as
// fold, check or call, then raises by increasing amount. `later` marks a
// street after the current one.
pub(super) fn abstract_actions(
    table: &Table,
    legal: &LegalActions,
    pot: Chips,
    raise_count: u32,
    later: bool,
    reaches_river: bool,
) -> Vec<Action> {
    let contender_count = table
        .seats()
        .iter()
        .filter(|seat| is_contender(seat))
        .count();
    let mut actions = Vec::with_capacity(ACTION_COUNT_MAX);
    if legal.can_check() {
        actions.push(Action::Check);
    } else {
        actions.push(Action::Fold);
        actions.push(Action::Call);
    }
    let raise_count_max = match (later, contender_count <= 2) {
        (false, true) => RAISE_COUNT_MAX_HEADS_UP,
        (false, false) => RAISE_COUNT_MAX_MULTIWAY,
        (true, true) => LATER_RAISE_COUNT_MAX_HEADS_UP,
        (true, false) => LATER_RAISE_COUNT_MAX_MULTIWAY,
    };
    let Some(range) = legal.raise.filter(|_| raise_count < raise_count_max) else {
        return actions;
    };
    let all_in_threshold = range.max_to.scaled(85, 100);
    let base = pot.saturating_add(legal.call_amount);
    // A tree that plays the hand out values a deep all-in against the
    // betting that follows, so it can always be offered. A tree that stops
    // earlier would see it as the only way to win more than one bet.
    let allows_all_in = reaches_river
        || effective_stack(table, legal)
            <= base.scaled(ALL_IN_STACK_TO_POT_MAX.0, ALL_IN_STACK_TO_POT_MAX.1);
    // Pot fractions as numerator and denominator: two sizes heads-up, one
    // size with more players, which keeps six-handed trees small.
    let fractions: &[(u64, u64)] = match contender_count {
        _ if later => &[LATER_FRACTION],
        0..=2 if legal.can_check() => &[(33, 100), (3, 4)],
        0..=2 => &[(1, 2), (1, 1)],
        CONTENDER_COUNT_THREE_WAY => &[(3, 4)],
        _ if raise_count == 0 => &[(3, 4)],
        _ => &[(1, 1)],
    };
    let includes_all_in = allows_all_in;
    let mut sizes: Vec<Chips> = fractions
        .iter()
        .map(|(numerator, denominator)| {
            // Round amounts, as a player would bet them.
            let to = table
                .current_bet()
                .saturating_add(base.scaled(*numerator, *denominator))
                .rounded_to(table.blinds().big())
                .clamp(range.min_to, range.max_to);
            if to >= all_in_threshold {
                range.max_to
            } else {
                to
            }
        })
        .chain(includes_all_in.then_some(range.max_to))
        .collect();
    sizes.sort();
    sizes.dedup();
    actions.extend(sizes.into_iter().map(|to| Action::Raise {
        to,
    }));
    actions
}

// What the actor can still put in after calling, capped by the deepest
// opponent who can still bet.
fn effective_stack(
    table: &Table,
    legal: &LegalActions,
) -> Chips {
    let own = table
        .seat(legal.seat)
        .map(|seat| seat.stack().saturating_sub(legal.call_amount))
        .unwrap_or_default();
    let deepest_opponent = table
        .seats()
        .iter()
        .enumerate()
        .filter(|(index, seat)| *index != legal.seat.index() && seat.status() == SeatStatus::Active)
        .map(|(_, seat)| seat.stack())
        .max()
        .unwrap_or_default();
    own.min(deepest_opponent)
}

fn street_index(street: Street) -> usize {
    match street {
        Street::Preflop => 0,
        Street::Flop => 1,
        Street::Turn => 2,
        Street::River => 3,
    }
}

struct Builder {
    tree: Tree,
    big_blind: Chips,
    // The street of the decision the tree is built for.
    root_street: Street,
    // The index of the last street the tree plays.
    last_street: usize,
}

impl Builder {
    fn decision(
        &mut self,
        table: &Table,
        contributions: [Chips; SEAT_COUNT_MAX],
        raise_count: u32,
    ) -> Result<usize, Error> {
        let legal = table.legal_actions().ok_or(Error::NoDecision)?;
        let seat = legal.seat.index();
        let actor = table.seat(legal.seat)?;
        let street_bet = actor.street_bet();
        let pot: Chips = contributions.iter().copied().sum();
        let street = table.street().map_or(0, |street| {
            street_index(street).saturating_sub(street_index(self.root_street))
        });
        let actions = abstract_actions(
            table,
            &legal,
            pot,
            raise_count,
            street > 0,
            self.last_street == street_index(Street::River),
        );

        let id = self.push(Node::Decision(Decision {
            seat,
            street,
            actions: Vec::new(),
            children: Vec::new(),
            slot: self.tree.slot_count,
        }))?;
        self.tree.slot_count = self.tree.slot_count.saturating_add(actions.len());
        self.tree.acting_seats |= seat_bit(seat);

        let mut children = Vec::with_capacity(actions.len());
        for action in &actions {
            let mut next = table.clone();
            let mut next_contributions = contributions;
            let added = match action {
                Action::Fold | Action::Check => Chips::ZERO,
                Action::Call => legal.call_amount,
                Action::Raise {
                    to,
                } => to.saturating_sub(street_bet),
            };
            if let Some(contribution) = next_contributions.get_mut(seat) {
                *contribution = contribution.saturating_add(added);
            }
            let events = next.apply(legal.seat, *action)?;
            let ends_hand = events.iter().any(|event| {
                matches!(
                    event,
                    Event::ShowedDown { .. } | Event::PotWon { .. } | Event::HandEnded
                )
            });
            let ends_street = events
                .iter()
                .any(|event| matches!(event, Event::StreetDealt { .. }));
            // The board the engine deals is never read: each iteration
            // brings its own sampled runout, so only the betting goes on.
            let plays_on = ends_street
                && !ends_hand
                && next
                    .street()
                    .is_some_and(|street| street_index(street) <= self.last_street);
            let child = if ends_hand || next.legal_actions().is_none() {
                self.terminal(&next, &next_contributions)?
            } else if plays_on {
                self.decision(&next, next_contributions, 0)?
            } else if ends_street {
                self.terminal(&next, &next_contributions)?
            } else {
                let next_raise_count = if matches!(action, Action::Raise { .. }) {
                    raise_count.saturating_add(1)
                } else {
                    raise_count
                };
                self.decision(&next, next_contributions, next_raise_count)?
            };
            children.push(child);
        }
        if let Some(Node::Decision(decision)) = self.tree.nodes.get_mut(id) {
            decision.actions = actions;
            decision.children = children;
        }
        Ok(id)
    }

    fn terminal(
        &mut self,
        table: &Table,
        contributions: &[Chips; SEAT_COUNT_MAX],
    ) -> Result<usize, Error> {
        let contenders: Vec<usize> = table
            .seats()
            .iter()
            .enumerate()
            .filter(|(_, seat)| is_contender(seat))
            .map(|(index, _)| index)
            .collect();
        let in_big_blinds = contributions.map(|chips| chips.ratio_to(self.big_blind));
        if let [winner] = contenders.as_slice() {
            let pot: f64 = in_big_blinds.iter().sum();
            let mut values = in_big_blinds.map(|contribution| -contribution);
            if let Some(value) = values.get_mut(*winner) {
                *value += pot;
            }
            return self.push(Node::FoldOut {
                values,
            });
        }

        let layer_start = self.tree.layers.len();
        self.push_layers(&contenders, contributions);
        let layer_end = self.tree.layers.len();
        self.push(Node::Showdown {
            contributions: in_big_blinds,
            layer_start,
            layer_end,
        })
    }

    // Splits the contributions into a main pot and side pots, like the
    // engine: each layer holds what every seat put in between two consecutive
    // contender levels, and chips above the top level join the last layer.
    fn push_layers(
        &mut self,
        contenders: &[usize],
        contributions: &[Chips; SEAT_COUNT_MAX],
    ) {
        let contribution_of = |seat: usize| contributions.get(seat).copied().unwrap_or_default();
        let mut levels: Vec<Chips> = contenders
            .iter()
            .map(|seat| contribution_of(*seat))
            .collect();
        levels.sort();
        levels.dedup();
        let mut floor = Chips::ZERO;
        for (position, level) in levels.iter().enumerate() {
            let is_top_level = position.checked_add(1) == Some(levels.len());
            let amount: Chips = contributions
                .iter()
                .map(|contribution| {
                    let ceiling = if is_top_level {
                        *contribution
                    } else {
                        (*contribution).min(*level)
                    };
                    ceiling.saturating_sub(floor.min(*contribution))
                })
                .sum();
            let eligible = contenders
                .iter()
                .filter(|seat| contribution_of(**seat) >= *level)
                .fold(0, |mask, seat| mask | seat_bit(*seat));
            if !amount.is_zero() {
                self.tree.layers.push(Layer {
                    amount: amount.ratio_to(self.big_blind),
                    eligible,
                });
            }
            floor = *level;
        }
    }

    fn push(
        &mut self,
        node: Node,
    ) -> Result<usize, Error> {
        let id = self.tree.nodes.len();
        if id >= NODE_COUNT_MAX {
            return Err(Error::TreeTooLarge {
                node_count_max: NODE_COUNT_MAX,
            });
        }
        self.tree.nodes.push(node);
        Ok(id)
    }
}
