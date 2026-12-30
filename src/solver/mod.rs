mod abstraction;
mod mccfr;
mod range;
mod tree;

use std::time::{
    Duration,
    Instant,
};

use rand::Rng;

use self::abstraction::{
    Abstraction,
    BUCKET_COUNT,
};
use self::mccfr::Mccfr;
pub use self::range::{
    COMBO_COUNT,
    Range,
    combo,
    combo_index,
};
use self::tree::Node;
use crate::cards::Card;
use crate::chips::Chips;
use crate::evaluator;
use crate::game::{
    self,
    Action,
    SEAT_COUNT_MAX,
    SeatId,
    Table,
};

// Probabilities below this share are dropped from a purified strategy.
const PURIFICATION_THRESHOLD: f64 = 0.02;
// Floor of an action's likelihood in a range update, so a range never dies.
const LIKELIHOOD_MIN: f64 = 0.001;
const BOARD_SIZE: usize = 5;
const OPPONENT_SAMPLE_ATTEMPT_MAX: u32 = 64;

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum Error {
    #[error("no decision to solve: no hand is in progress or nobody is to act")]
    NoDecision,
    #[error("the ranges do not match the seats or leave a player without possible hands")]
    InvalidRanges,
    #[error("the board holds at most {BOARD_SIZE} distinct cards, got {card_count}")]
    InvalidBoard { card_count: usize },
    #[error("card {card} appears twice")]
    DuplicateCard { card: Card },
    #[error("equity needs at least one iteration and 1 to 5 opponents")]
    InvalidEquityRequest,
    #[error("the betting tree exceeds {node_count_max} nodes")]
    TreeTooLarge { node_count_max: usize },
    #[error("engine failure while building the betting tree")]
    Game(#[source] game::Error),
}

impl From<game::Error> for Error {
    fn from(error: game::Error) -> Self { Self::Game(error) }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Budget {
    pub iteration_max: u32,
    pub time_limit: Option<Duration>,
}

#[derive(Debug, Clone)]
pub struct Solution {
    seat: SeatId,
    actions: Vec<Action>,
    // The root seat's bucket of every combo.
    buckets: Vec<u8>,
    // Average root strategy, bucket * action_count + action.
    root_strategies: Vec<f64>,
    iterations: u32,
    current_bet: Chips,
    // Pot plus the amount to call: the unit of raise sizes.
    raise_base: Chips,
}

impl Solution {
    pub fn seat(&self) -> SeatId { self.seat }

    pub fn actions(&self) -> &[Action] { &self.actions }

    pub fn iterations(&self) -> u32 { self.iterations }

    // The purified average strategy of the hand at the root, aligned with
    // `actions()`.
    pub fn strategy(
        &self,
        hole_cards: [Card; 2],
    ) -> Vec<f64> {
        let raw = self.raw_strategy(combo_index(hole_cards));
        let kept: Vec<f64> = raw
            .iter()
            .map(|probability| {
                if *probability < PURIFICATION_THRESHOLD {
                    0.0
                } else {
                    *probability
                }
            })
            .collect();
        let total: f64 = kept.iter().sum();
        if total > 0.0 {
            kept.iter().map(|probability| probability / total).collect()
        } else {
            raw
        }
    }

    // Bayesian update after `seat()` played `action`: each weight is
    // multiplied by the likelihood of the action with that hand.
    pub fn update_range(
        &self,
        range: &mut Range,
        action: Action,
    ) {
        let Some(mix) = self.action_mix(action) else {
            return;
        };
        range.scale_each(|combo| {
            let strategy = self.raw_strategy(combo);
            let likelihood: f64 = mix
                .iter()
                .map(|(index, share)| share * strategy.get(*index).copied().unwrap_or_default())
                .sum();
            likelihood.max(LIKELIHOOD_MIN)
        });
        *range = range.normalized();
    }

    fn raw_strategy(
        &self,
        combo: usize,
    ) -> Vec<f64> {
        let action_count = self.actions.len();
        let bucket = self
            .buckets
            .get(combo)
            .map_or(0, |bucket| usize::from(*bucket));
        let start = bucket.saturating_mul(action_count);
        self.root_strategies
            .get(start..start.saturating_add(action_count))
            .map(<[f64]>::to_vec)
            .unwrap_or_else(|| uniform(action_count))
    }

    // The abstract actions standing for `action`, each with its share. An
    // off-tree raise is split between its two nearest abstract sizes with
    // pseudo-harmonic action translation.
    fn action_mix(
        &self,
        action: Action,
    ) -> Option<Vec<(usize, f64)>> {
        let position = |wanted: fn(&Action) -> bool| self.actions.iter().position(wanted);
        match action {
            Action::Fold => Some(vec![(position(|action| *action == Action::Fold)?, 1.0)]),
            Action::Check | Action::Call => Some(vec![(
                position(|action| matches!(action, Action::Check | Action::Call))?,
                1.0,
            )]),
            Action::Raise {
                to,
            } => {
                let raises: Vec<(usize, Chips)> = self
                    .actions
                    .iter()
                    .enumerate()
                    .filter_map(|(index, action)| match action {
                        Action::Raise {
                            to,
                        } => Some((index, *to)),
                        _ => None,
                    })
                    .collect();
                let below = raises.iter().rev().find(|(_, size)| *size <= to);
                let above = raises.iter().find(|(_, size)| *size >= to);
                match (below, above) {
                    (Some((index, size)), _) if *size == to => Some(vec![(*index, 1.0)]),
                    (Some((low_index, low)), Some((high_index, high))) => {
                        let fraction = |size: Chips| {
                            size.saturating_sub(self.current_bet)
                                .ratio_to(self.raise_base)
                        };
                        let (low, high, actual) = (fraction(*low), fraction(*high), fraction(to));
                        let low_share = if high > low {
                            ((high - actual) * (1.0 + low) / ((high - low) * (1.0 + actual)))
                                .clamp(0.0, 1.0)
                        } else {
                            1.0
                        };
                        Some(vec![
                            (*low_index, low_share),
                            (*high_index, 1.0 - low_share),
                        ])
                    }
                    (Some((index, _)), None) | (None, Some((index, _))) => {
                        Some(vec![(*index, 1.0)])
                    }
                    (None, None) => None,
                }
            }
        }
    }
}

fn uniform(action_count: usize) -> Vec<f64> {
    let count = u32::try_from(action_count).unwrap_or(1).max(1);
    vec![1.0 / f64::from(count); action_count]
}

// Solves the current street from the table's public state only: stacks,
// bets, statuses, board, legal actions and the seat to act. No seat's hole
// cards are read.
pub fn solve<R: Rng + ?Sized>(
    table: &Table,
    ranges: &[Range],
    budget: Budget,
    rng: &mut R,
) -> Result<Solution, Error> {
    let started = Instant::now();
    let legal = table.legal_actions().ok_or(Error::NoDecision)?;
    if ranges.len() != table.seats().len() || ranges.len() > SEAT_COUNT_MAX {
        return Err(Error::InvalidRanges);
    }
    let contenders: Vec<usize> = table
        .seats()
        .iter()
        .enumerate()
        .filter(|(_, seat)| tree::is_contender(seat))
        .map(|(index, _)| index)
        .collect();
    let tree = tree::build(table)?;
    let abstraction = Abstraction::build(table.board(), ranges, &contenders, rng)?;
    let mut mccfr = Mccfr::new(&tree, &abstraction);
    let iterations = mccfr.run(budget, started, rng);

    let Some(Node::Decision(root)) = tree.nodes.get(tree::ROOT) else {
        return Err(Error::NoDecision);
    };
    let root_strategies: Vec<f64> = (0..BUCKET_COUNT)
        .flat_map(|bucket| mccfr.average_strategy(root, bucket))
        .collect();
    let seat = root.seat;
    let buckets = (0..COMBO_COUNT)
        .map(|combo| u8::try_from(abstraction.bucket(seat, combo)).unwrap_or_default())
        .collect();
    Ok(Solution {
        seat: legal.seat,
        actions: root.actions.clone(),
        buckets,
        root_strategies,
        iterations,
        current_bet: table.current_bet(),
        raise_base: table.pot().saturating_add(legal.call_amount),
    })
}

// Equity of `hole_cards` against the opponents' ranges, by Monte Carlo over
// conflict-free opponent hands drawn from the ranges and random runouts; ties
// count as a share of the pot.
pub fn equity<R: Rng + ?Sized>(
    hole_cards: [Card; 2],
    board: &[Card],
    opponent_ranges: &[Range],
    iteration_count: u32,
    rng: &mut R,
) -> Result<f64, Error> {
    if iteration_count == 0 || opponent_ranges.is_empty() || opponent_ranges.len() >= SEAT_COUNT_MAX
    {
        return Err(Error::InvalidEquityRequest);
    }
    if board.len() > BOARD_SIZE {
        return Err(Error::InvalidBoard {
            card_count: board.len(),
        });
    }
    let mut dead_mask = 0_u64;
    for card in hole_cards.iter().chain(board) {
        let mask = range::card_mask(range::card_index(*card));
        if dead_mask & mask != 0 {
            return Err(Error::DuplicateCard {
                card: *card,
            });
        }
        dead_mask |= mask;
    }
    let cumulative_weights: Vec<Vec<f64>> = opponent_ranges
        .iter()
        .map(|range| {
            let mut total = 0.0;
            let cumulative: Vec<f64> = range
                .weights()
                .iter()
                .enumerate()
                .map(|(combo, weight)| {
                    if range::combo_mask(combo) & dead_mask == 0 {
                        total += weight;
                    }
                    total
                })
                .collect();
            if total > 0.0 {
                Ok(cumulative)
            } else {
                Err(Error::InvalidRanges)
            }
        })
        .collect::<Result<_, Error>>()?;

    let [filler, _] = hole_cards;
    let mut seven = [filler; 7];
    let mut score = 0.0;
    let mut sample_count = 0_u32;
    for _ in 0..iteration_count {
        let Some(opponents) = sample_opponents(&cumulative_weights, dead_mask, rng) else {
            continue;
        };
        let mut used_mask = opponents
            .iter()
            .fold(dead_mask, |mask, combo| mask | range::combo_mask(*combo));
        let mut full_board = [filler; BOARD_SIZE];
        let mut complete = true;
        for (position, slot) in full_board.iter_mut().enumerate() {
            if let Some(card) = board.get(position) {
                *slot = *card;
                continue;
            }
            let Some(card) = abstraction::draw_card(used_mask, rng).and_then(|index| {
                used_mask |= range::card_mask(index);
                range::card_at(index)
            }) else {
                complete = false;
                break;
            };
            *slot = card;
        }
        if !complete {
            continue;
        }
        let strength_with = |pair: [Card; 2], seven: &mut [Card; 7]| {
            for (slot, card) in seven.iter_mut().zip(pair.iter().chain(&full_board)) {
                *slot = *card;
            }
            evaluator::strength(seven)
        };
        let hero = strength_with(hole_cards, &mut seven);
        let mut tied_count = 1_u32;
        let mut beaten = false;
        for opponent in &opponents {
            let Some(pair) = combo(*opponent) else {
                continue;
            };
            let strength = strength_with(pair, &mut seven);
            if strength > hero {
                beaten = true;
                break;
            }
            if strength == hero {
                tied_count = tied_count.saturating_add(1);
            }
        }
        if !beaten {
            score += 1.0 / f64::from(tied_count);
        }
        sample_count = sample_count.saturating_add(1);
    }
    if sample_count == 0 {
        return Err(Error::InvalidRanges);
    }
    Ok(score / f64::from(sample_count))
}

fn sample_opponents<R: Rng + ?Sized>(
    cumulative_weights: &[Vec<f64>],
    dead_mask: u64,
    rng: &mut R,
) -> Option<Vec<usize>> {
    'attempt: for _ in 0..OPPONENT_SAMPLE_ATTEMPT_MAX {
        let mut used_mask = dead_mask;
        let mut combos = Vec::with_capacity(cumulative_weights.len());
        for cumulative in cumulative_weights {
            let total = cumulative.last().copied()?;
            let target = rand::RngExt::random::<f64>(rng) * total;
            let combo = cumulative.partition_point(|weight| *weight <= target);
            let mask = range::combo_mask(combo);
            if combo >= COMBO_COUNT || used_mask & mask != 0 {
                continue 'attempt;
            }
            used_mask |= mask;
            combos.push(combo);
        }
        return Some(combos);
    }
    None
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use rand::rngs::StdRng;
    use rand::{
        RngExt,
        SeedableRng,
    };

    use super::abstraction::{
        Abstraction,
        Deal,
    };
    use super::mccfr::{
        self,
        Mccfr,
    };
    use super::{
        Action,
        Budget,
        COMBO_COUNT,
        Range,
        Solution,
        combo,
        combo_index,
        equity,
        solve,
        tree,
    };
    use crate::cards::{
        Card,
        Deck,
    };
    use crate::chips::Chips;
    use crate::game::{
        Blinds,
        SeatId,
        Table,
    };

    fn cards(notation: &str) -> Vec<Card> {
        notation
            .split_whitespace()
            .map(|card| card.parse().expect("valid notation"))
            .collect()
    }

    fn hole(notation: &str) -> [Card; 2] { cards(notation).try_into().expect("two cards") }

    fn table(stacks: &[u64]) -> Table {
        let blinds = Blinds::build(Chips::new(5), Chips::new(10)).expect("valid blinds");
        Table::build(stacks.iter().copied().map(Chips::new).collect(), blinds).expect("valid table")
    }

    fn budget(iteration_max: u32) -> Budget {
        Budget {
            iteration_max,
            time_limit: None,
        }
    }

    fn act(
        table: &mut Table,
        seat: usize,
        action: Action,
    ) {
        table
            .apply(SeatId::new(seat), action)
            .unwrap_or_else(|error| panic!("seat {seat} cannot {action:?}: {error}"));
    }

    // A range holding the listed hands with the given weights.
    fn range_of(hands: &[(&str, f64)]) -> Range {
        let mut range = Range::empty();
        for (notation, weight) in hands {
            range.set_weight(hole(notation), *weight);
        }
        range
    }

    // Every combo of two ranks, skipping the listed dead cards.
    fn hands_of(
        first_rank: char,
        second_rank: char,
        dead: &str,
    ) -> Vec<String> {
        let dead = cards(dead);
        let suits = ['c', 'd', 'h', 's'];
        let mut hands = Vec::new();
        for (first_position, first_suit) in suits.iter().enumerate() {
            for (second_position, second_suit) in suits.iter().enumerate() {
                if first_rank == second_rank && second_position <= first_position {
                    continue;
                }
                let notation = format!("{first_rank}{first_suit} {second_rank}{second_suit}");
                let pair = hole(&notation);
                if pair.iter().any(|card| dead.contains(card)) {
                    continue;
                }
                hands.push(notation);
            }
        }
        hands
    }

    fn range_from_groups(groups: &[(Vec<String>, f64)]) -> Range {
        let mut range = Range::empty();
        for (hands, weight) in groups {
            for hand in hands {
                range.set_weight(hole(hand), *weight);
            }
        }
        range
    }

    const RIVER_BOARD: &str = "Kh Td 7c 3s 2h";

    // Heads-up, checked down to the river of a board where no straight or flush
    // is possible; seat 1 acts first after the flop. Seat 0 holds `seat_0`.
    fn heads_up_river(seat_0: &str) -> Table {
        let mut table = table(&[1000, 1000]);
        let seat_0 = cards(seat_0);
        let seat_1 = cards("5c 4d");
        let mut deck = vec![seat_1[0], seat_0[0], seat_1[1], seat_0[1]];
        deck.extend(cards(RIVER_BOARD));
        table.start_hand(Deck::stacked(deck)).expect("hand starts");
        act(&mut table, 0, Action::Call);
        act(&mut table, 1, Action::Check);
        for _ in 0..2 {
            act(&mut table, 1, Action::Check);
            act(&mut table, 0, Action::Check);
        }
        assert_eq!(table.board(), cards(RIVER_BOARD).as_slice());
        table
    }

    fn raise_probability(
        solution: &Solution,
        strategy: &[f64],
    ) -> f64 {
        solution
            .actions()
            .iter()
            .zip(strategy)
            .filter(|(action, _)| matches!(action, Action::Raise { .. }))
            .map(|(_, probability)| probability)
            .sum()
    }

    fn probability_of(
        solution: &Solution,
        strategy: &[f64],
        wanted: Action,
    ) -> f64 {
        solution
            .actions()
            .iter()
            .zip(strategy)
            .filter(|(action, _)| **action == wanted)
            .map(|(_, probability)| probability)
            .sum()
    }

    fn assert_distribution(strategy: &[f64]) {
        let total: f64 = strategy.iter().sum();
        assert!((total - 1.0).abs() < 1e-9, "{strategy:?}");
        assert!(
            strategy.iter().all(|probability| *probability >= 0.0),
            "{strategy:?}"
        );
    }

    #[test]
    fn combo_index_round_trips_every_combo() {
        let mut seen = HashSet::new();
        for index in 0..COMBO_COUNT {
            let [first, second] = combo(index).expect("valid index");
            assert_ne!(first, second);
            assert_eq!(combo_index([first, second]), index);
            assert_eq!(combo_index([second, first]), index);
            assert!(seen.insert((first, second)));
        }
        assert_eq!(combo(COMBO_COUNT), None);
    }

    #[test]
    fn range_normalization_keeps_a_vanished_range() {
        let range = range_of(&[("As Ad", 2.0), ("Ks Kd", 6.0)]);
        let normalized = range.normalized();
        assert!((normalized.weight(hole("Ad As")) - 0.25).abs() < 1e-12);
        assert!((normalized.total() - 1.0).abs() < 1e-12);
        assert_eq!(Range::empty().normalized(), Range::empty());
    }

    #[test]
    fn rejects_tables_without_a_decision_and_mismatched_ranges() {
        let idle = table(&[1000, 1000]);
        let mut rng = StdRng::seed_from_u64(1);
        assert_eq!(
            solve(
                &idle,
                &[Range::uniform(), Range::uniform()],
                budget(10),
                &mut rng
            )
            .map(|_| ()),
            Err(super::Error::NoDecision)
        );
        let river = heads_up_river("As Ad");
        assert_eq!(
            solve(&river, &[Range::uniform()], budget(10), &mut rng).map(|_| ()),
            Err(super::Error::InvalidRanges)
        );
        assert_eq!(
            solve(
                &river,
                &[Range::uniform(), Range::empty()],
                budget(10),
                &mut rng
            )
            .map(|_| ()),
            Err(super::Error::InvalidRanges)
        );
    }

    // The streets a tree has decisions on.
    fn tree_streets(tree: &tree::Tree) -> HashSet<usize> {
        tree.nodes
            .iter()
            .filter_map(|node| match node {
                tree::Node::Decision(decision) => Some(decision.street),
                _ => None,
            })
            .collect()
    }

    // Preflop trees stay within the node limit and go as deep as they fit:
    // at a hundred big blinds, heads-up and three-handed to the river,
    // six-handed less deep.
    #[test]
    fn preflop_trees_go_as_deep_as_the_node_limit_allows() {
        let preflop = |seat_count: usize| {
            let mut table = table(&vec![1_000; seat_count]);
            table
                .start_hand(Deck::shuffled(&mut StdRng::seed_from_u64(2)))
                .expect("hand starts");
            let tree = tree::build(&table).expect("tree builds");
            assert!(tree.nodes.len() < tree::NODE_COUNT_MAX);
            tree_streets(&tree)
        };
        for seat_count in [2, 3] {
            assert_eq!(preflop(seat_count), HashSet::from([0, 1, 2, 3]));
        }
        assert!(!preflop(6).contains(&3));
    }

    #[test]
    fn root_actions_are_legal_and_strategies_sum_to_one_on_random_tables() {
        let mut rng = StdRng::seed_from_u64(4);
        for round in 0..16 {
            let seat_count = rng.random_range(2..=6);
            let stacks: Vec<u64> = (0..seat_count)
                .map(|_| rng.random_range(20..3_000))
                .collect();
            let mut table = table(&stacks);
            table
                .start_hand(Deck::shuffled(&mut rng))
                .expect("hand starts");
            let step_count = rng.random_range(0..8);
            for _ in 0..step_count {
                let Some(legal) = table.legal_actions() else {
                    break;
                };
                let mut candidate = table.clone();
                let action = match (rng.random_range(0..4), legal.raise) {
                    (0, Some(range)) => Action::Raise {
                        to: range.min_to,
                    },
                    (1, _) if !legal.can_check() => Action::Fold,
                    _ if legal.can_check() => Action::Check,
                    _ => Action::Call,
                };
                candidate.apply(legal.seat, action).expect("legal action");
                if candidate.legal_actions().is_none() {
                    break;
                }
                table = candidate;
            }
            let Some(legal) = table.legal_actions() else {
                continue;
            };
            let ranges = vec![Range::uniform(); seat_count];
            let solution = solve(&table, &ranges, budget(40), &mut rng).expect("solvable");
            assert_eq!(solution.seat(), legal.seat, "round {round}");
            assert!(!solution.actions().is_empty());
            for action in solution.actions() {
                assert!(
                    legal.allows(*action),
                    "round {round}: {action:?} in {legal:?}"
                );
            }
            let raises: Vec<Chips> = solution
                .actions()
                .iter()
                .filter_map(|action| match action {
                    Action::Raise {
                        to,
                    } => Some(*to),
                    _ => None,
                })
                .collect();
            assert!(
                raises.windows(2).all(|pair| pair[0] < pair[1]),
                "{raises:?}"
            );
            // Raises go to round amounts, unless the limits of the raise
            // leave no round amount.
            let range = legal.raise;
            for to in &raises {
                let is_round = to.amount() % 10 == 0;
                let limit = range.is_some_and(|range| *to == range.min_to || *to == range.max_to);
                assert!(is_round || limit, "round {round}: raise to {to}");
            }
            for index in (0..COMBO_COUNT).step_by(97) {
                let strategy = solution.strategy(combo(index).expect("valid index"));
                assert_eq!(strategy.len(), solution.actions().len());
                assert_distribution(&strategy);
            }
        }
    }

    #[test]
    fn solve_ignores_hole_cards() {
        let solve_with = |seat_0: &str| {
            let table = heads_up_river(seat_0);
            let ranges = vec![Range::uniform(), Range::uniform()];
            let mut rng = StdRng::seed_from_u64(9);
            solve(&table, &ranges, budget(300), &mut rng).expect("solvable")
        };
        let first = solve_with("As Ad");
        let second = solve_with("9c 8c");
        assert_eq!(first.actions(), second.actions());
        for hand in ["As Ad", "9c 8c", "Qs Js", "5d 4h"] {
            assert_eq!(
                first.strategy(hole(hand)),
                second.strategy(hole(hand)),
                "{hand}"
            );
        }
    }

    // The bettor's range on the river: three sets of kings as value and
    // queen-jack as air, twice as heavy as the value.
    fn polarised_range() -> Range {
        range_from_groups(&[
            (hands_of('K', 'K', RIVER_BOARD), 1.0),
            (hands_of('Q', 'J', RIVER_BOARD), 6.0 / 16.0),
        ])
    }

    #[test]
    fn river_caller_defends_the_nuts_and_folds_trash() {
        let mut table = heads_up_river("Kc Kd");
        act(
            &mut table,
            1,
            Action::Raise {
                to: Chips::new(20),
            },
        );
        let caller = range_from_groups(&[
            (vec!["Kc Kd".to_owned()], 1.0),
            (hands_of('K', '9', RIVER_BOARD), 1.0),
            (hands_of('5', '4', RIVER_BOARD), 1.0),
        ]);
        let ranges = vec![caller.clone(), polarised_range()];
        let mut rng = StdRng::seed_from_u64(5);
        let solution = solve(&table, &ranges, budget(20_000), &mut rng).expect("solvable");
        assert_eq!(solution.seat(), SeatId::new(0));

        let nuts = solution.strategy(hole("Kc Kd"));
        assert_distribution(&nuts);
        assert!(
            probability_of(&solution, &nuts, Action::Fold) < 1e-12,
            "{nuts:?}"
        );
        let trash = solution.strategy(hole("5c 4c"));
        assert!(
            probability_of(&solution, &trash, Action::Fold) > 0.7,
            "{trash:?}"
        );

        // Folding is likelier with trash than with the nuts, so after a fold
        // the trash gains weight relative to the nuts.
        let mut range = caller.normalized();
        let ratio_before = range.weight(hole("5c 4c")) / range.weight(hole("Kc Kd"));
        solution.update_range(&mut range, Action::Fold);
        let ratio_after = range.weight(hole("5c 4c")) / range.weight(hole("Kc Kd"));
        assert!(
            ratio_after > ratio_before,
            "{ratio_before} then {ratio_after}"
        );
        assert!(range.weight(hole("Kc Kd")) > 0.0);

        // An off-tree raise and an unlikely action never empty the range.
        let mut range = caller.normalized();
        solution.update_range(
            &mut range,
            Action::Raise {
                to: Chips::new(150),
            },
        );
        solution.update_range(&mut range, Action::Fold);
        solution.update_range(&mut range, Action::Fold);
        assert!(range.total() > 0.0);
        assert!(range.weights().iter().all(|weight| weight.is_finite()));
    }

    #[test]
    fn river_bettor_values_the_nuts_and_mixes_bluffs() {
        let table = heads_up_river("Kc 9c");
        let caller = range_from_groups(&[(hands_of('K', '9', RIVER_BOARD), 1.0)]);
        let ranges = vec![caller, polarised_range()];
        let mut rng = StdRng::seed_from_u64(6);
        let solution = solve(&table, &ranges, budget(30_000), &mut rng).expect("solvable");
        assert_eq!(solution.seat(), SeatId::new(1));

        let value = solution.strategy(hole("Ks Kd"));
        assert!(raise_probability(&solution, &value) > 0.8, "{value:?}");
        let air = solution.strategy(hole("Qs Jd"));
        let bluff = raise_probability(&solution, &air);
        assert!((0.05..0.95).contains(&bluff), "{air:?}");
    }

    fn offers_all_in(
        solution: &super::Solution,
        max_to: Chips,
    ) -> bool {
        solution.actions().iter().any(|action| {
            *action
                == Action::Raise {
                    to: max_to,
                }
        })
    }

    // A tree that plays the hand out weighs a deep all-in against the betting
    // that follows, so it always offers it. A tree that stops earlier, as
    // six-handed preflop, offers it only at a low stack-to-pot ratio.
    #[test]
    fn all_in_is_offered_deep_only_when_the_tree_reaches_the_river() {
        let mut rng = StdRng::seed_from_u64(5);
        let ranges = vec![Range::uniform(); 2];
        let solve_offers_all_in = |table: &Table, rng: &mut StdRng| {
            let legal = table.legal_actions().expect("someone acts");
            let max_to = legal.raise.expect("a bet is possible").max_to;
            let solution = solve(table, &ranges, budget(200), rng).expect("solvable");
            offers_all_in(&solution, max_to)
        };

        let mut flop = table(&[1000, 1000]);
        flop.start_hand(Deck::shuffled(&mut rng))
            .expect("hand starts");
        act(&mut flop, 0, Action::Call);
        act(&mut flop, 1, Action::Check);
        assert!(solve_offers_all_in(&flop, &mut rng));

        assert!(solve_offers_all_in(&heads_up_river("Ah Kh"), &mut rng));

        let mut heads_up = table(&[1000, 1000]);
        heads_up
            .start_hand(Deck::shuffled(&mut rng))
            .expect("hand starts");
        assert!(solve_offers_all_in(&heads_up, &mut rng));

        let six_ranges = vec![Range::uniform(); 6];
        let mut six_handed = table(&[1000; 6]);
        six_handed
            .start_hand(Deck::shuffled(&mut rng))
            .expect("hand starts");
        let legal = six_handed.legal_actions().expect("someone acts");
        let max_to = legal.raise.expect("a raise is possible").max_to;
        let solution = solve(&six_handed, &six_ranges, budget(50), &mut rng).expect("solvable");
        assert!(
            !offers_all_in(&solution, max_to),
            "{:?}",
            solution.actions()
        );

        let mut short = table(&[40, 40]);
        short
            .start_hand(Deck::shuffled(&mut rng))
            .expect("hand starts");
        assert!(solve_offers_all_in(&short, &mut rng));
    }

    // A flop after the blinds were called, at `seat_count` seats of 1000.
    fn flop(seat_count: usize) -> Table {
        let mut table = table(&vec![1000; seat_count]);
        table
            .start_hand(Deck::shuffled(&mut StdRng::seed_from_u64(31)))
            .expect("hand starts");
        while table.board().is_empty() {
            let legal = table.legal_actions().expect("someone acts");
            let action = if legal.can_check() {
                Action::Check
            } else {
                Action::Call
            };
            table.apply(legal.seat, action).expect("legal action");
        }
        table
    }

    // The streets a flop tree at `seat_count` seats has decisions on.
    fn flop_tree_streets(seat_count: usize) -> HashSet<usize> {
        let tree = tree::build(&flop(seat_count)).expect("tree builds");
        assert!(tree.nodes.len() < tree::NODE_COUNT_MAX);
        tree_streets(&tree)
    }

    // From the flop the tree plays the hand out to the river, on the flop,
    // the turn and the river, up to four players. With more, it keeps the
    // streets that fit within the node limit.
    #[test]
    fn a_flop_tree_plays_the_hand_out_within_bounds() {
        for seat_count in [2, 3, 4] {
            assert_eq!(
                flop_tree_streets(seat_count),
                HashSet::from([0, 1, 2]),
                "{seat_count} seats"
            );
        }
        assert_eq!(flop_tree_streets(5), HashSet::from([0, 1]));
        assert_eq!(flop_tree_streets(6), HashSet::from([0]));
    }

    // What `seat` wins, summed over `deals` with their weights, when it plays
    // the best response to the other seats' average strategies. Its choice
    // at a decision depends only on its bucket there, as in the solve.
    fn best_response(
        tree: &tree::Tree,
        solver: &Mccfr,
        node: usize,
        seat: usize,
        deals: &[(Deal, f64)],
    ) -> f64 {
        match tree.nodes.get(node).expect("a node") {
            tree::Node::FoldOut {
                values,
            } => {
                let total: f64 = deals.iter().map(|(_, weight)| weight).sum();
                total * values.get(seat).copied().unwrap_or_default()
            }
            tree::Node::Showdown {
                contributions,
                layer_start,
                layer_end,
            } => {
                let layers = tree
                    .layers
                    .get(*layer_start..*layer_end)
                    .unwrap_or_default();
                let paid = contributions.get(seat).copied().unwrap_or_default();
                deals
                    .iter()
                    .map(|(deal, weight)| {
                        weight * (mccfr::showdown_winnings(layers, seat, deal) - paid)
                    })
                    .sum()
            }
            tree::Node::Decision(decision) => {
                let bucket_of = |deal: &Deal| {
                    deal.buckets
                        .get(decision.seat)
                        .and_then(|streets| streets.get(decision.street))
                        .copied()
                        .unwrap_or_default()
                };
                if decision.seat == seat {
                    let buckets: HashSet<usize> =
                        deals.iter().map(|(deal, _)| bucket_of(deal)).collect();
                    buckets
                        .into_iter()
                        .map(|bucket| {
                            let group: Vec<(Deal, f64)> = deals
                                .iter()
                                .filter(|(deal, _)| bucket_of(deal) == bucket)
                                .copied()
                                .collect();
                            decision
                                .children
                                .iter()
                                .map(|child| best_response(tree, solver, *child, seat, &group))
                                .fold(f64::NEG_INFINITY, f64::max)
                        })
                        .sum()
                } else {
                    decision
                        .children
                        .iter()
                        .enumerate()
                        .map(|(action, child)| {
                            let reached: Vec<(Deal, f64)> = deals
                                .iter()
                                .map(|(deal, weight)| {
                                    let strategy =
                                        solver.average_strategy(decision, bucket_of(deal));
                                    (
                                        *deal,
                                        weight * strategy.get(action).copied().unwrap_or_default(),
                                    )
                                })
                                .collect();
                            best_response(tree, solver, *child, seat, &reached)
                        })
                        .sum()
                }
            }
        }
    }

    // Heads-up, the mean of what each seat gains by best-responding, in big
    // blinds per hand: zero at an equilibrium of the abstract game.
    fn exploitability(
        tree: &tree::Tree,
        solver: &Mccfr,
        deals: &[(Deal, f64)],
    ) -> f64 {
        let count = f64::from(u32::try_from(deals.len()).expect("a few deals"));
        let gains: f64 = (0..2)
            .map(|seat| best_response(tree, solver, tree::ROOT, seat, deals))
            .sum();
        gains / count / 2.0
    }

    // The solver converges on a whole hand: on a heads-up turn, its
    // strategies grow much harder to exploit as it iterates.
    #[test]
    fn solving_a_turn_drives_exploitability_down() {
        let mut table = flop(2);
        while table.board().len() < 4 {
            let legal = table.legal_actions().expect("someone acts");
            table.apply(legal.seat, Action::Check).expect("legal check");
        }
        let ranges = vec![Range::uniform(); 2];
        let tree = tree::build(&table).expect("tree builds");
        assert!(tree.nodes.iter().any(|node| matches!(
            node,
            tree::Node::Decision(decision) if decision.street == 1
        )));
        let mut rng = StdRng::seed_from_u64(41);
        let abstraction = Abstraction::build(table.board(), &ranges, &[0, 1], &mut rng)
            .expect("abstraction builds");
        let deals: Vec<(Deal, f64)> = (0..1_500)
            .filter_map(|_| abstraction.sample_deal(&mut rng))
            .map(|deal| (deal, 1.0))
            .collect();
        let exploitability_after = |iterations: u32| {
            let mut solver = Mccfr::new(&tree, &abstraction);
            solver.run(
                budget(iterations),
                std::time::Instant::now(),
                &mut StdRng::seed_from_u64(42),
            );
            exploitability(&tree, &solver, &deals)
        };
        let early = exploitability_after(50);
        let late = exploitability_after(20_000);
        assert!(late >= -1e-9, "{late}");
        assert!(late < early / 3.0, "after 50: {early}, after 20000: {late}");
    }

    // A river tree is unchanged: one street, no later decision.
    #[test]
    fn a_river_tree_has_one_street() {
        let tree = tree::build(&heads_up_river("As Ad")).expect("tree builds");
        assert!(tree.nodes.iter().all(|node| match node {
            tree::Node::Decision(decision) => decision.street == 0,
            _ => true,
        }));
    }

    #[test]
    fn update_range_ignores_an_impossible_fold() {
        let table = heads_up_river("Kc 9c");
        let ranges = vec![Range::uniform(), Range::uniform()];
        let mut rng = StdRng::seed_from_u64(7);
        let solution = solve(&table, &ranges, budget(200), &mut rng).expect("solvable");
        assert_eq!(solution.actions().first(), Some(&Action::Check));
        let mut range = Range::uniform().normalized();
        let before = range.clone();
        solution.update_range(&mut range, Action::Fold);
        assert_eq!(range, before);
    }

    #[test]
    fn pocket_aces_equity_against_ranges() {
        let mut rng = StdRng::seed_from_u64(8);
        let uniform = equity(hole("As Ad"), &[], &[Range::uniform()], 4_000, &mut rng)
            .expect("valid request");
        assert!((0.80..0.89).contains(&uniform), "{uniform}");
        let kings = range_from_groups(&[(hands_of('K', 'K', ""), 1.0)]);
        let against_kings =
            equity(hole("As Ad"), &[], &[kings], 4_000, &mut rng).expect("valid request");
        assert!((0.78..0.86).contains(&against_kings), "{against_kings}");
    }

    #[test]
    fn equity_rejects_invalid_requests() {
        let mut rng = StdRng::seed_from_u64(10);
        assert_eq!(
            equity(
                hole("As Ad"),
                &cards("As 2c 3d"),
                &[Range::uniform()],
                10,
                &mut rng
            ),
            Err(super::Error::DuplicateCard {
                card: hole("As Ad")[0]
            })
        );
        let blocked = range_of(&[("As Kd", 1.0)]);
        assert_eq!(
            equity(hole("As Ad"), &[], &[blocked], 10, &mut rng),
            Err(super::Error::InvalidRanges)
        );
        assert_eq!(
            equity(hole("As Ad"), &[], &[], 10, &mut rng),
            Err(super::Error::InvalidEquityRequest)
        );
    }
}
