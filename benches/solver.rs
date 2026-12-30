// How fast the solver runs a fixed number of iterations on two spots: a
// six-handed preflop, the largest tree a bot faces, and a heads-up river.
// Run with `cargo bench --bench solver`.

use std::error::Error;
use std::hint::black_box;

use criterion::Criterion;
use poker::cards::{
    Card,
    Deck,
};
use poker::chips::Chips;
use poker::game::{
    Action,
    Blinds,
    SeatId,
    Table,
};
use poker::solver::{
    Budget,
    Range,
    solve,
};
use rand::SeedableRng;
use rand::rngs::StdRng;

const BUDGET: Budget = Budget {
    iteration_max: 2_000,
    time_limit: None,
};

fn table(stacks: &[u64]) -> Result<Table, Box<dyn Error>> {
    let blinds = Blinds::build(Chips::new(5), Chips::new(10))?;
    Ok(Table::build(
        stacks.iter().copied().map(Chips::new).collect(),
        blinds,
    )?)
}

fn cards(notation: &str) -> Result<Vec<Card>, Box<dyn Error>> {
    Ok(notation
        .split_whitespace()
        .map(str::parse)
        .collect::<Result<_, _>>()?)
}

fn six_max_preflop() -> Result<Table, Box<dyn Error>> {
    let mut table = table(&[2_000; 6])?;
    table.start_hand(Deck::shuffled(&mut StdRng::seed_from_u64(13)))?;
    Ok(table)
}

// Pocket aces against 5-4 offsuit, checked down to the river.
fn heads_up_river() -> Result<Table, Box<dyn Error>> {
    let mut table = table(&[1_000, 1_000])?;
    let mut deck = cards("5c As 4d Ad")?;
    deck.extend(cards("Kh Td 7c 3s 2h")?);
    table.start_hand(Deck::stacked(deck))?;
    let (button, big_blind) = (SeatId::new(0), SeatId::new(1));
    table.apply(button, Action::Call)?;
    table.apply(big_blind, Action::Check)?;
    for _ in 0..2 {
        table.apply(big_blind, Action::Check)?;
        table.apply(button, Action::Check)?;
    }
    Ok(table)
}

fn main() -> Result<(), Box<dyn Error>> {
    let spots = [
        ("6-max preflop", six_max_preflop()?),
        ("heads-up river", heads_up_river()?),
    ];
    let mut criterion = Criterion::default().configure_from_args();
    for (name, table) in &spots {
        let ranges = vec![Range::uniform(); table.seats().len()];
        criterion.bench_function(name, |bencher| {
            bencher.iter(|| {
                let mut rng = StdRng::seed_from_u64(12);
                black_box(solve(table, &ranges, BUDGET, &mut rng))
            });
        });
    }
    criterion.final_summary();
    Ok(())
}
