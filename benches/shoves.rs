// How the bots play against three simple players: one who always checks or
// calls, one who bets the pot whenever it can, one who goes all-in at every
// decision. Balanced bots beat all three. Each run also counts how often the
// bots go all-in on each street. Run with `cargo bench --bench shoves`.

use std::error::Error;
use std::io::{
    self,
    Write,
};

use poker::chips::Chips;
use poker::game::{
    Action,
    Blinds,
};
use poker::play::{
    Config,
    Game,
    Move,
    Phase,
    decide,
};
use poker::solver::Budget;

const HANDS: u32 = 100;
const STACK: u64 = 1_000;
const FIRST_SEED: u64 = 201;
// Smaller than a real bot's, so hundreds of hands run in minutes.
const BUDGET: Budget = Budget {
    iteration_max: 20_000,
    time_limit: None,
};
const STREET_NAMES: [&str; 4] = ["preflop", "flop", "turn", "river"];

#[derive(Debug, Clone, Copy)]
enum Player {
    Station,
    PotBettor,
    Shover,
}

impl Player {
    fn name(self) -> &'static str {
        match self {
            Self::Station => "always calls",
            Self::PotBettor => "bets the pot",
            Self::Shover => "always all-in",
        }
    }

    fn action(
        self,
        game: &Game,
    ) -> Option<Action> {
        let Phase::HeroToAct(legal) = game.phase() else {
            return None;
        };
        let passive = if legal.can_check() {
            Action::Check
        } else {
            Action::Call
        };
        let table = game.table();
        Some(match (self, legal.raise) {
            (Self::Station, _) | (_, None) => passive,
            (Self::PotBettor, Some(range)) => {
                let pot = table.pot().saturating_add(legal.call_amount);
                Action::Raise {
                    to: table
                        .current_bet()
                        .saturating_add(pot)
                        .clamp(range.min_to, range.max_to),
                }
            }
            (Self::Shover, Some(range)) => Action::Raise {
                to: range.max_to,
            },
        })
    }
}

struct Run {
    // What the player won over the hands, rebuys excluded.
    net: i128,
    // The bots' decisions and their all-ins, by street.
    decisions: [u32; 4],
    all_ins: [u32; 4],
}

fn config(bot_count: usize) -> Result<Config, Box<dyn Error>> {
    Ok(Config {
        bot_count,
        blinds: Blinds::build(Chips::new(5), Chips::new(10))?,
        stack: Chips::new(STACK),
        hand_limit: None,
    })
}

fn street_of(game: &Game) -> usize {
    match game.table().board().len() {
        0 => 0,
        3 => 1,
        4 => 2,
        _ => 3,
    }
}

fn play(
    bot_count: usize,
    player: Player,
) -> Result<Run, Box<dyn Error>> {
    let mut seed = FIRST_SEED;
    let mut game = Game::start(config(bot_count)?, seed)?;
    let mut run = Run {
        net: 0,
        decisions: [0; 4],
        all_ins: [0; 4],
    };
    let mut stack_before = i128::from(STACK);
    for _ in 0..HANDS {
        loop {
            match game.phase() {
                Phase::HeroToAct(_) => {
                    let action = player.action(&game).ok_or("the player acts")?;
                    let reading = decide(game.request().ok_or("the player acts")?, BUDGET);
                    game.act(action, Some(reading))?;
                }
                Phase::OpponentToAct(seat) => {
                    let street = street_of(&game);
                    let thought = decide(game.request().ok_or("a bot acts")?, BUDGET);
                    game.play(thought)?;
                    let all_in = game
                        .last_move(seat)
                        .is_some_and(|played| played.kind == Move::AllIn);
                    if let Some(count) = run.decisions.get_mut(street) {
                        *count = count.saturating_add(1);
                    }
                    if let Some(count) = run.all_ins.get_mut(street) {
                        *count = count.saturating_add(u32::from(all_in));
                    }
                }
                Phase::HandOver | Phase::Over(_) => break,
            }
        }
        run.net = run
            .net
            .saturating_add(i128::from(game.hero_stack().amount()).saturating_sub(stack_before));
        if game.can_rebuy() {
            game.rebuy()?;
        }
        stack_before = i128::from(game.hero_stack().amount());
        game.next_hand()?;
        // A finished game is started over with the next seed.
        if let Phase::Over(_) = game.phase() {
            seed = seed.saturating_add(1);
            game = Game::start(config(bot_count)?, seed)?;
            stack_before = i128::from(STACK);
        }
    }
    Ok(run)
}

fn main() -> Result<(), Box<dyn Error>> {
    // `cargo bench` passes `--bench`. Without it, the binary was built by a
    // test run (`--all-targets`) that only lists or runs tests: there is
    // nothing to measure then.
    if !std::env::args().any(|arg| arg == "--bench") {
        return Ok(());
    }
    let mut out = io::stdout().lock();
    writeln!(
        out,
        "{HANDS} hands per run, {STACK} chips, blinds 5/10, bot budget of {} iterations",
        BUDGET.iteration_max
    )?;
    for bot_count in [1, 3] {
        for player in [Player::Station, Player::PotBettor, Player::Shover] {
            let run = play(bot_count, player)?;
            write!(
                out,
                "{bot_count} bot(s) vs a player who {:<13}: player net {:>7} chips; bot all-ins",
                player.name(),
                run.net
            )?;
            for ((name, all_ins), decisions) in
                STREET_NAMES.iter().zip(run.all_ins).zip(run.decisions)
            {
                write!(out, " {name} {all_ins}/{decisions}")?;
            }
            writeln!(out)?;
        }
    }
    Ok(())
}
