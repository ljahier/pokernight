// How often the bots give up to a player who bets a fixed share of the pot
// on every street with any two cards. A bet of p% of the pot breaks even when
// it takes the pot at once p / (100 + p) of the time: above that, betting
// blindly wins. Run with `cargo bench --bench steals`.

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

const HANDS: u32 = 120;
const STACK: u64 = 1_000;
const FIRST_SEED: u64 = 101;
// Smaller than a real bot's, so hundreds of hands run in minutes.
const BUDGET: Budget = Budget {
    iteration_max: 20_000,
    time_limit: None,
};

struct Steals {
    bets: u32,
    // Bets that took the pot at once, every bot folding.
    steals: u32,
    // What the player won over the hands, rebuys excluded.
    net: i128,
}

fn config(bot_count: usize) -> Result<Config, Box<dyn Error>> {
    Ok(Config {
        bot_count,
        blinds: Blinds::build(Chips::new(5), Chips::new(10))?,
        stack: Chips::new(STACK),
        hand_limit: None,
    })
}

// The player's move: a bet of `pot_percent` of the pot when opening or
// before the flop, a check or a call otherwise.
fn player_action(
    game: &Game,
    pot_percent: u32,
) -> Option<Action> {
    let Phase::HeroToAct(legal) = game.phase() else {
        return None;
    };
    let table = game.table();
    let opens = legal.call_amount.is_zero() || table.board().is_empty();
    Some(match legal.raise {
        Some(range) if opens => {
            let pot = table.pot().saturating_add(legal.call_amount).amount();
            let bet = Chips::new(pot.saturating_mul(u64::from(pot_percent)) / 100);
            Action::Raise {
                to: table
                    .current_bet()
                    .saturating_add(bet)
                    .clamp(range.min_to, range.max_to),
            }
        }
        _ if legal.can_check() => Action::Check,
        _ => Action::Call,
    })
}

fn measure(
    bot_count: usize,
    pot_percent: u32,
) -> Result<Steals, Box<dyn Error>> {
    let mut seed = FIRST_SEED;
    let mut game = Game::start(config(bot_count)?, seed)?;
    let mut steals = Steals {
        bets: 0,
        steals: 0,
        net: 0,
    };
    let mut stack_before = i128::from(STACK);
    for _ in 0..HANDS {
        // Whether the player's last bet still stands, no bot having gone on.
        let mut standing = false;
        loop {
            match game.phase() {
                Phase::HeroToAct(_) => {
                    let action = player_action(&game, pot_percent).ok_or("the player acts")?;
                    let reading = decide(game.request().ok_or("the player acts")?, BUDGET);
                    standing = matches!(action, Action::Raise { .. });
                    steals.bets = steals.bets.saturating_add(u32::from(standing));
                    game.act(action, Some(reading))?;
                }
                Phase::OpponentToAct(seat) => {
                    let thought = decide(game.request().ok_or("a bot acts")?, BUDGET);
                    game.play(thought)?;
                    if game
                        .last_move(seat)
                        .is_some_and(|played| played.kind != Move::Fold)
                    {
                        standing = false;
                    }
                }
                Phase::HandOver | Phase::Over(_) => break,
            }
        }
        steals.steals = steals.steals.saturating_add(u32::from(standing));
        steals.net = steals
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
    Ok(steals)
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
        "{HANDS} hands per run, bot budget of {} iterations",
        BUDGET.iteration_max
    )?;
    for bot_count in [1, 3] {
        for pot_percent in [33, 50, 100] {
            let result = measure(bot_count, pot_percent)?;
            let rate = f64::from(result.steals) / f64::from(result.bets.max(1));
            let percent = f64::from(pot_percent);
            let break_even = percent / (100.0 + percent);
            writeln!(
                out,
                "{bot_count} bot(s), bets of {pot_percent:>3}% pot: {} of {} took the pot \
                 ({rate:.2}, break-even {break_even:.2}), net {} chips",
                result.steals, result.bets, result.net
            )?;
        }
    }
    Ok(())
}
