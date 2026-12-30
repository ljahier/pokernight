use rand::{
    Rng,
    RngExt,
};

use crate::cards::Card;
use crate::game::{
    Action,
    LegalActions,
};
use crate::solver::Solution;

// One action of a mixed strategy with the probability the solver gives it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Choice {
    pub action: Action,
    pub probability: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Decision {
    pub action: Action,
    // The whole mixed strategy for the hand, in the solver's action order.
    pub strategy: Vec<Choice>,
    // Equity against the opponents' estimated ranges.
    pub equity: f64,
}

impl Decision {
    // The most passive legal action, used when no strategy can be computed.
    pub fn fallback(legal: &LegalActions) -> Self {
        let action = if legal.can_check() {
            Action::Check
        } else {
            Action::Fold
        };
        Self {
            action,
            strategy: Vec::new(),
            equity: 0.0,
        }
    }
}

fn strategy(
    solution: &Solution,
    hole_cards: [Card; 2],
) -> Vec<Choice> {
    solution
        .actions()
        .iter()
        .zip(solution.strategy(hole_cards))
        .map(|(action, probability)| Choice {
            action: *action,
            probability,
        })
        .collect()
}

// Draws the action at random with the strategy's probabilities, which is what
// makes an equilibrium strategy impossible to read from a single action.
pub fn draw<R: Rng + ?Sized>(
    solution: &Solution,
    hole_cards: [Card; 2],
    equity: f64,
    rng: &mut R,
) -> Option<Decision> {
    let strategy = strategy(solution, hole_cards);
    let mut remaining: f64 = rng.random_range(0.0..1.0);
    let positive = strategy.iter().filter(|choice| choice.probability > 0.0);
    let action = positive
        .clone()
        .find(|choice| {
            remaining -= choice.probability;
            remaining < 0.0
        })
        // Rounding can leave a sliver above the last action.
        .or_else(|| positive.clone().next_back())?
        .action;
    Some(Decision {
        action,
        strategy,
        equity,
    })
}

// The most probable action, used to advise the human player.
pub fn most_likely(
    solution: &Solution,
    hole_cards: [Card; 2],
    equity: f64,
) -> Option<Decision> {
    let strategy = strategy(solution, hole_cards);
    let action = strategy
        .iter()
        .max_by(|left, right| left.probability.total_cmp(&right.probability))?
        .action;
    Some(Decision {
        action,
        strategy,
        equity,
    })
}

#[cfg(test)]
mod tests {
    use rand::SeedableRng;
    use rand::rngs::StdRng;

    use super::{
        draw,
        most_likely,
    };
    use crate::cards::{
        Card,
        Deck,
    };
    use crate::chips::Chips;
    use crate::game::{
        Blinds,
        Table,
    };
    use crate::solver::{
        self,
        Budget,
        Range,
        Solution,
    };

    fn solved_preflop() -> (Table, Solution, [Card; 2]) {
        let blinds = Blinds::build(Chips::new(5), Chips::new(10)).expect("valid blinds");
        let mut table = Table::build(vec![Chips::new(1000); 3], blinds).expect("valid table");
        let mut rng = StdRng::seed_from_u64(3);
        table
            .start_hand(Deck::shuffled(&mut rng))
            .expect("hand starts");
        let ranges = vec![Range::uniform(); 3];
        let budget = Budget {
            iteration_max: 2_000,
            time_limit: None,
        };
        let solution = solver::solve(&table, &ranges, budget, &mut rng).expect("solvable");
        let seat = table.to_act().expect("someone acts");
        let hole_cards = table
            .seat(seat)
            .expect("seat exists")
            .hole_cards()
            .expect("dealt");
        (table, solution, hole_cards)
    }

    #[test]
    fn draws_legal_actions_from_a_complete_strategy() {
        let (table, solution, hole_cards) = solved_preflop();
        let legal = table.legal_actions().expect("someone acts");
        let mut rng = StdRng::seed_from_u64(11);
        for _ in 0..200 {
            let decision = draw(&solution, hole_cards, 0.5, &mut rng).expect("a strategy");
            assert!(legal.allows(decision.action), "{decision:?}");
            let total: f64 = decision
                .strategy
                .iter()
                .map(|choice| choice.probability)
                .sum();
            assert!((total - 1.0).abs() < 1e-6, "{total}");
        }
    }

    #[test]
    fn advises_the_most_probable_action() {
        let (_, solution, hole_cards) = solved_preflop();
        let decision = most_likely(&solution, hole_cards, 0.5).expect("a strategy");
        let best = decision
            .strategy
            .iter()
            .map(|choice| choice.probability)
            .fold(0.0, f64::max);
        let chosen = decision
            .strategy
            .iter()
            .find(|choice| choice.action == decision.action)
            .expect("chosen action is in the strategy");
        assert!((chosen.probability - best).abs() < f64::EPSILON);
    }
}
