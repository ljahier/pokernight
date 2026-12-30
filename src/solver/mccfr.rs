use std::time::Instant;

use rand::{
    Rng,
    RngExt,
};

use crate::game::SEAT_COUNT_MAX;
use crate::solver::Budget;
use crate::solver::abstraction::{
    Abstraction,
    BUCKET_COUNT,
    Deal,
};
use crate::solver::tree::{
    self,
    ACTION_COUNT_MAX,
    Decision,
    Layer,
    Node,
    Tree,
};

// Iterations between two checks of the time limit.
const CLOCK_CHECK_PERIOD: u32 = 32;

// External-sampling Monte Carlo CFR with regret matching+ and linearly
// weighted average strategies.
pub(super) struct Mccfr<'a> {
    tree: &'a Tree,
    abstraction: &'a Abstraction,
    regrets: Vec<f64>,
    strategy_sums: Vec<f64>,
}

impl<'a> Mccfr<'a> {
    pub(super) fn new(
        tree: &'a Tree,
        abstraction: &'a Abstraction,
    ) -> Self {
        let slot_count = tree.slot_count.saturating_mul(BUCKET_COUNT);
        Self {
            tree,
            abstraction,
            regrets: vec![0.0; slot_count],
            strategy_sums: vec![0.0; slot_count],
        }
    }

    // Runs until the budget is spent and returns the number of iterations.
    pub(super) fn run<R: Rng + ?Sized>(
        &mut self,
        budget: Budget,
        started: Instant,
        rng: &mut R,
    ) -> u32 {
        let mut iteration_count = 0_u32;
        while iteration_count < budget.iteration_max {
            if iteration_count.is_multiple_of(CLOCK_CHECK_PERIOD)
                && budget
                    .time_limit
                    .is_some_and(|limit| started.elapsed() >= limit)
            {
                break;
            }
            iteration_count = iteration_count.saturating_add(1);
            let Some(deal) = self.abstraction.sample_deal(rng) else {
                continue;
            };
            let weight = f64::from(iteration_count);
            for traverser in 0..SEAT_COUNT_MAX {
                if self.tree.acting_seats & tree::seat_bit(traverser) != 0 {
                    self.traverse(tree::ROOT, traverser, &deal, weight, rng);
                }
            }
        }
        iteration_count
    }

    // The average strategy of `bucket` at a decision; the current strategy
    // when the infoset was never averaged.
    pub(super) fn average_strategy(
        &self,
        decision: &Decision,
        bucket: usize,
    ) -> Vec<f64> {
        let block = block_range(decision, bucket);
        let sums = self.strategy_sums.get(block.clone()).unwrap_or_default();
        let total: f64 = sums.iter().sum();
        if total > 0.0 {
            return sums.iter().map(|sum| sum / total).collect();
        }
        let mut current = [0.0; ACTION_COUNT_MAX];
        let regrets = self.regrets.get(block).unwrap_or_default();
        regret_matching(regrets, &mut current);
        current.into_iter().take(decision.actions.len()).collect()
    }

    fn traverse<R: Rng + ?Sized>(
        &mut self,
        node: usize,
        traverser: usize,
        deal: &Deal,
        weight: f64,
        rng: &mut R,
    ) -> f64 {
        let tree = self.tree;
        let Some(node) = tree.nodes.get(node) else {
            return 0.0;
        };
        let decision = match node {
            Node::FoldOut {
                values,
            } => return values.get(traverser).copied().unwrap_or_default(),
            Node::Showdown {
                contributions,
                layer_start,
                layer_end,
            } => {
                let layers = tree
                    .layers
                    .get(*layer_start..*layer_end)
                    .unwrap_or_default();
                let contribution = contributions.get(traverser).copied().unwrap_or_default();
                return showdown_winnings(layers, traverser, deal) - contribution;
            }
            Node::Decision(decision) => decision,
        };

        let bucket = deal
            .buckets
            .get(decision.seat)
            .and_then(|streets| streets.get(decision.street))
            .copied()
            .unwrap_or_default();
        let block = block_range(decision, bucket);
        let mut strategy = [0.0; ACTION_COUNT_MAX];
        regret_matching(
            self.regrets.get(block.clone()).unwrap_or_default(),
            &mut strategy,
        );

        if decision.seat != traverser {
            if let Some(sums) = self.strategy_sums.get_mut(block) {
                for (sum, probability) in sums.iter_mut().zip(strategy) {
                    *sum += weight * probability;
                }
            }
            let child = sample_index(&strategy, decision.children.len(), rng);
            let Some(child) = decision.children.get(child) else {
                return 0.0;
            };
            return self.traverse(*child, traverser, deal, weight, rng);
        }

        let mut values = [0.0; ACTION_COUNT_MAX];
        for (value, child) in values.iter_mut().zip(&decision.children) {
            *value = self.traverse(*child, traverser, deal, weight, rng);
        }
        let node_value: f64 = values
            .iter()
            .zip(strategy)
            .map(|(value, probability)| value * probability)
            .sum();
        if let Some(regrets) = self.regrets.get_mut(block) {
            for (regret, value) in regrets.iter_mut().zip(values) {
                *regret = (*regret + value - node_value).max(0.0);
            }
        }
        node_value
    }
}

fn block_range(
    decision: &Decision,
    bucket: usize,
) -> std::ops::Range<usize> {
    let action_count = decision.actions.len();
    let start = decision
        .slot
        .saturating_mul(BUCKET_COUNT)
        .saturating_add(bucket.saturating_mul(action_count));
    start..start.saturating_add(action_count)
}

fn regret_matching(
    regrets: &[f64],
    strategy: &mut [f64; ACTION_COUNT_MAX],
) {
    let total: f64 = regrets.iter().map(|regret| regret.max(0.0)).sum();
    let action_count = u32::try_from(regrets.len()).unwrap_or(1).max(1);
    for (probability, regret) in strategy.iter_mut().zip(regrets) {
        *probability = if total > 0.0 {
            regret.max(0.0) / total
        } else {
            1.0 / f64::from(action_count)
        };
    }
}

fn sample_index<R: Rng + ?Sized>(
    strategy: &[f64; ACTION_COUNT_MAX],
    action_count: usize,
    rng: &mut R,
) -> usize {
    let mut target = rng.random::<f64>();
    let last = action_count.saturating_sub(1);
    for (index, probability) in strategy.iter().take(last).enumerate() {
        if target < *probability {
            return index;
        }
        target -= probability;
    }
    last
}

// The traverser's share of every pot layer they can win.
pub(super) fn showdown_winnings(
    layers: &[Layer],
    traverser: usize,
    deal: &Deal,
) -> f64 {
    let traverser_bit = tree::seat_bit(traverser);
    let traverser_strength = deal.strengths.get(traverser).copied().unwrap_or_default();
    layers
        .iter()
        .filter(|layer| layer.eligible & traverser_bit != 0)
        .map(|layer| {
            let mut best = 0_u32;
            let mut winner_count = 0_u32;
            for (seat, strength) in deal.strengths.iter().enumerate() {
                if layer.eligible & tree::seat_bit(seat) == 0 {
                    continue;
                }
                if *strength > best {
                    best = *strength;
                    winner_count = 1;
                } else if *strength == best {
                    winner_count = winner_count.saturating_add(1);
                }
            }
            if traverser_strength == best {
                layer.amount / f64::from(winner_count.max(1))
            } else {
                0.0
            }
        })
        .sum()
}
