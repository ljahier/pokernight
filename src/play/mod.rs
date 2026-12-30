// A game against the bots: the table, what the bots believe of each hand,
// the hand count and what happened in the current hand, for a front end to
// show and drive. Seat 0 is the player, the bots follow.

use std::time::Duration;

use rand::rngs::StdRng;
use rand::{
    RngExt,
    SeedableRng,
};

use crate::bot;
use crate::cards::{
    Card,
    Deck,
};
use crate::chips::Chips;
use crate::evaluator::HandRank;
use crate::game::{
    self,
    Action,
    Blinds,
    Event,
    LegalActions,
    SeatId,
    SeatStatus,
    Table,
};
use crate::solver::{
    self,
    Budget,
    Range,
    Solution,
};

pub const HERO: SeatId = SeatId::new(0);
// What one decision may spend; the time limit is what bounds it in practice.
const BOT_BUDGET: Budget = Budget {
    iteration_max: 2_000_000,
    time_limit: Some(Duration::from_millis(1_200)),
};

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum Error {
    #[error("a game needs 1 to 5 bots, got {bot_count}")]
    InvalidBotCount { bot_count: usize },
    #[error("the bot answered for seat {answered} while seat {expected} is to act")]
    StaleThought { expected: SeatId, answered: SeatId },
    #[error(transparent)]
    Game(#[from] game::Error),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Config {
    pub bot_count: usize,
    pub blinds: Blinds,
    pub stack: Chips,
    pub hand_limit: Option<u32>,
}

// The last thing a seat did in the current betting round.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Move {
    Fold,
    Check,
    Call,
    Bet,
    Raise,
    AllIn,
}

// A move and its amount: the total a bet or raise goes to, or the chips a
// call puts in; an all-in, the seat's whole bet of the street, so every
// all-in reads the same. Folds and checks have none.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LastMove {
    pub kind: Move,
    pub amount: Option<Chips>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum End {
    Busted,
    WonAll,
    HandLimit,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Phase {
    HeroToAct(LegalActions),
    BotToAct(SeatId),
    HandOver,
    Over(End),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Win {
    pub seat: SeatId,
    pub amount: Chips,
    // None when everyone else folded.
    pub hand: Option<HandRank>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shown {
    pub seat: SeatId,
    pub hole_cards: [Card; 2],
    pub hand: HandRank,
}

// How the last hand ended.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Outcome {
    pub wins: Vec<Win>,
    pub shown: Vec<Shown>,
}

// Everything needed to solve the spot of the seat to act, taken from the game
// so it can be computed away from it. For a bot it gives its move; for the
// player it gives the reading the bots make of their action.
#[derive(Debug, Clone)]
pub struct Request {
    pub seat: SeatId,
    table: Table,
    ranges: Vec<Range>,
    hole_cards: [Card; 2],
    seed: u64,
}

#[derive(Debug, Clone)]
pub struct Thought {
    pub seat: SeatId,
    action: Action,
    solution: Option<Solution>,
}

// Solves the spot and draws an action from the strategy; the most passive
// legal action stands in when no strategy can be computed.
pub fn think(request: Request) -> Thought { decide(request, BOT_BUDGET) }

// `think` within `budget`: a smaller one makes a weaker but faster bot, for
// measuring the bots over many hands.
pub fn decide(
    request: Request,
    budget: Budget,
) -> Thought {
    let mut rng = StdRng::seed_from_u64(request.seed);
    let legal = request.table.legal_actions();
    let solution = solver::solve(&request.table, &request.ranges, budget, &mut rng)
        .inspect_err(|error| tracing::warn!(message = "A bot could not solve its spot.", %error))
        .ok();
    let drawn = solution
        .as_ref()
        .and_then(|solution| bot::draw(solution, request.hole_cards, 0.0, &mut rng))
        .map(|decision| decision.action)
        .filter(|action| legal.is_some_and(|legal| legal.allows(*action)));
    let action = drawn
        .or_else(|| legal.map(|legal| bot::Decision::fallback(&legal).action))
        .unwrap_or(Action::Fold);
    Thought {
        seat: request.seat,
        action,
        solution,
    }
}

#[derive(Debug)]
pub struct Game {
    config: Config,
    table: Table,
    // What every seat is believed to hold, refined by the bots' actions.
    ranges: Vec<Range>,
    rng: StdRng,
    hands_dealt: u32,
    rebought: Chips,
    moves: Vec<Option<LastMove>>,
    // The seat that moved last in the current betting round.
    last_actor: Option<SeatId>,
    // What each seat has put in on the current street.
    street_bets: Vec<Chips>,
    // The small then the big blind of the current hand.
    blinds_posted: Vec<(SeatId, Chips)>,
    outcome: Outcome,
    end: Option<End>,
}

impl Game {
    // Seats the player and the bots and deals the first hand.
    pub fn start(
        config: Config,
        seed: u64,
    ) -> Result<Self, Error> {
        if !(1..game::SEAT_COUNT_MAX).contains(&config.bot_count) {
            return Err(Error::InvalidBotCount {
                bot_count: config.bot_count,
            });
        }
        let seat_count = config.bot_count.saturating_add(1);
        let table = Table::build(vec![config.stack; seat_count], config.blinds)?;
        let mut game = Self {
            config,
            table,
            ranges: vec![Range::uniform(); seat_count],
            rng: StdRng::seed_from_u64(seed),
            hands_dealt: 0,
            rebought: Chips::ZERO,
            moves: vec![None; seat_count],
            last_actor: None,
            street_bets: vec![Chips::ZERO; seat_count],
            blinds_posted: Vec::new(),
            outcome: Outcome::default(),
            end: None,
        };
        game.deal()?;
        Ok(game)
    }

    pub fn config(&self) -> Config { self.config }

    pub fn table(&self) -> &Table { &self.table }

    // The number of the current or last hand, from 1.
    pub fn hand_number(&self) -> u32 { self.hands_dealt }

    pub fn rebought(&self) -> Chips { self.rebought }

    pub fn last_move(
        &self,
        seat: SeatId,
    ) -> Option<LastMove> {
        self.moves.get(seat.index()).copied().flatten()
    }

    // The latest move of the current betting round and who made it.
    pub fn last_action(&self) -> Option<(SeatId, LastMove)> {
        let seat = self.last_actor?;
        Some((seat, self.last_move(seat)?))
    }

    pub fn blinds_posted(&self) -> &[(SeatId, Chips)] { &self.blinds_posted }

    pub fn outcome(&self) -> &Outcome { &self.outcome }

    pub fn phase(&self) -> Phase {
        if let Some(end) = self.end {
            return Phase::Over(end);
        }
        match self.table.legal_actions() {
            Some(legal) if legal.seat == HERO => Phase::HeroToAct(legal),
            Some(legal) => Phase::BotToAct(legal.seat),
            None => Phase::HandOver,
        }
    }

    pub fn hero_stack(&self) -> Chips { self.stack(HERO) }

    // The player's chips minus the starting stack and the rebuys.
    pub fn net(&self) -> i128 {
        i128::from(self.hero_stack().amount())
            .saturating_sub(i128::from(self.config.stack.amount()))
            .saturating_sub(i128::from(self.rebought.amount()))
    }

    // Plays the player's action. With the solved spot, the bots read it as
    // they read each other's: the hands that would play it become likelier.
    pub fn act(
        &mut self,
        action: Action,
        reading: Option<Thought>,
    ) -> Result<(), Error> {
        if let Some(reading) = reading
            && reading.seat == HERO
        {
            self.learn(&reading, action);
        }
        self.apply(HERO, action)
    }

    // What the seat to act needs to decide, if a hand is in progress.
    pub fn request(&mut self) -> Option<Request> {
        let seat = self.table.to_act()?;
        let hole_cards = self.table.seat(seat).ok()?.hole_cards()?;
        Some(Request {
            seat,
            table: self.table.clone(),
            ranges: self.ranges.clone(),
            hole_cards,
            seed: self.rng.random(),
        })
    }

    // Plays the bot's decision and lets its opponents learn from it.
    pub fn play(
        &mut self,
        thought: Thought,
    ) -> Result<(), Error> {
        let expected = self.table.to_act().ok_or(game::Error::NoHandInProgress)?;
        if expected != thought.seat {
            return Err(Error::StaleThought {
                expected,
                answered: thought.seat,
            });
        }
        self.learn(&thought, thought.action);
        self.apply(thought.seat, thought.action)
    }

    fn learn(
        &mut self,
        thought: &Thought,
        action: Action,
    ) {
        if let Some(solution) = &thought.solution
            && let Some(range) = self.ranges.get_mut(thought.seat.index())
        {
            solution.update_range(range, action);
        }
    }

    pub fn can_rebuy(&self) -> bool {
        !self.table.is_hand_in_progress() && self.hero_stack() < self.config.stack
    }

    // Tops the player up to the starting stack between hands.
    pub fn rebuy(&mut self) -> Result<(), Error> {
        let added = self.table.top_up(HERO, self.config.stack)?;
        self.rebought = self.rebought.saturating_add(added);
        if self.end == Some(End::Busted) {
            self.end = None;
        }
        Ok(())
    }

    // Deals the next hand, or ends the game when it cannot go on.
    pub fn next_hand(&mut self) -> Result<(), Error> {
        if self.table.is_hand_in_progress() || self.end.is_some() {
            return Ok(());
        }
        let limit_reached = self
            .config
            .hand_limit
            .is_some_and(|limit| self.hands_dealt >= limit);
        self.end = if self.hero_stack().is_zero() {
            Some(End::Busted)
        } else if self.table.seats_with_chips() < game::SEAT_COUNT_MIN {
            Some(End::WonAll)
        } else if limit_reached {
            Some(End::HandLimit)
        } else {
            None
        };
        if self.end.is_some() {
            return Ok(());
        }
        self.deal()
    }

    fn stack(
        &self,
        seat: SeatId,
    ) -> Chips {
        self.table
            .seat(seat)
            .map(|seat| seat.stack())
            .unwrap_or_default()
    }

    fn deal(&mut self) -> Result<(), Error> {
        self.ranges.fill(Range::uniform());
        let deck = Deck::shuffled(&mut self.rng);
        let events = self.table.start_hand(deck)?;
        self.hands_dealt = self.hands_dealt.saturating_add(1);
        self.record(&events);
        Ok(())
    }

    fn apply(
        &mut self,
        seat: SeatId,
        action: Action,
    ) -> Result<(), Error> {
        let events = self.table.apply(seat, action)?;
        self.record(&events);
        Ok(())
    }

    fn record(
        &mut self,
        events: &[Event],
    ) {
        for event in events {
            match event {
                Event::HandStarted {
                    ..
                } => {
                    self.moves.fill(None);
                    self.last_actor = None;
                    self.street_bets.fill(Chips::ZERO);
                    self.blinds_posted.clear();
                    self.outcome = Outcome::default();
                }
                Event::BlindPosted {
                    seat,
                    amount,
                } => {
                    self.add_street_bet(*seat, *amount);
                    self.blinds_posted.push((*seat, *amount));
                }
                Event::Folded {
                    seat,
                } => self.set_move(*seat, Move::Fold, None),
                Event::Checked {
                    seat,
                } => self.set_move(*seat, Move::Check, None),
                Event::Called {
                    seat,
                    amount,
                    all_in,
                } => {
                    let total = self.add_street_bet(*seat, *amount);
                    if *all_in {
                        self.set_move(*seat, Move::AllIn, Some(total));
                    } else {
                        self.set_move(*seat, Move::Call, Some(*amount));
                    }
                }
                Event::Bet {
                    seat,
                    amount,
                    all_in,
                } => {
                    let total = self.add_street_bet(*seat, *amount);
                    self.set_move(
                        *seat,
                        if *all_in { Move::AllIn } else { Move::Bet },
                        Some(total),
                    );
                }
                Event::Raised {
                    seat,
                    to,
                    all_in,
                } => {
                    if let Some(bet) = self.street_bets.get_mut(seat.index()) {
                        *bet = *to;
                    }
                    self.set_move(
                        *seat,
                        if *all_in { Move::AllIn } else { Move::Raise },
                        Some(*to),
                    );
                }
                // A new round clears what the seats still in it did.
                Event::StreetDealt {
                    ..
                } => {
                    self.last_actor = None;
                    self.street_bets.fill(Chips::ZERO);
                    for (index, last) in self.moves.iter_mut().enumerate() {
                        let still_acting = self
                            .table
                            .seat(SeatId::new(index))
                            .is_ok_and(|seat| seat.status() == SeatStatus::Active);
                        if still_acting {
                            *last = None;
                        }
                    }
                }
                Event::ShowedDown {
                    seat,
                    hole_cards,
                    hand,
                } => self.outcome.shown.push(Shown {
                    seat: *seat,
                    hole_cards: *hole_cards,
                    hand: hand.clone(),
                }),
                Event::PotWon {
                    seat,
                    amount,
                    hand,
                } => self.outcome.wins.push(Win {
                    seat: *seat,
                    amount: *amount,
                    hand: hand.clone(),
                }),
                Event::UncalledBetReturned {
                    ..
                }
                | Event::HandEnded => {}
            }
        }
    }

    // Adds `amount` to what `seat` put in on the street and returns the new
    // total.
    fn add_street_bet(
        &mut self,
        seat: SeatId,
        amount: Chips,
    ) -> Chips {
        self.street_bets
            .get_mut(seat.index())
            .map_or(amount, |bet| {
                *bet = bet.saturating_add(amount);
                *bet
            })
    }

    fn set_move(
        &mut self,
        seat: SeatId,
        kind: Move,
        amount: Option<Chips>,
    ) {
        if let Some(last) = self.moves.get_mut(seat.index()) {
            *last = Some(LastMove {
                kind,
                amount,
            });
            self.last_actor = Some(seat);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{
        Action,
        Budget,
        Chips,
        Config,
        End,
        Error,
        Game,
        HERO,
        LastMove,
        Move,
        Phase,
        SeatId,
        Thought,
        decide,
    };
    use crate::game::Blinds;

    fn config(
        bot_count: usize,
        hand_limit: Option<u32>,
    ) -> Config {
        Config {
            bot_count,
            blinds: Blinds::build(Chips::new(5), Chips::new(10)).expect("valid blinds"),
            stack: Chips::new(1_000),
            hand_limit,
        }
    }

    fn total_chips(game: &Game) -> u64 {
        game.table()
            .seats()
            .iter()
            .map(|seat| seat.stack().amount())
            .sum::<u64>()
            .saturating_add(game.table().pot().amount())
    }

    // Plays `action` for `seat`: the player's move, or a bot's answer.
    fn act_as(
        game: &mut Game,
        seat: SeatId,
        action: Action,
    ) {
        if seat == HERO {
            game.act(action, None).expect("legal action");
        } else {
            game.play(Thought {
                seat,
                action,
                solution: None,
            })
            .expect("legal action");
        }
    }

    // Checks when free to, calls otherwise.
    fn passive_action(game: &Game) -> (SeatId, Action) {
        let legal = game.table().legal_actions().expect("someone acts");
        let action = if legal.can_check() {
            Action::Check
        } else {
            Action::Call
        };
        (legal.seat, action)
    }

    // Plays the current hand to its end: everyone checks or calls, the player
    // as the bots, with the bots' moves sent as their answers.
    fn play_out_passively(game: &mut Game) {
        for _ in 0..200 {
            if let Phase::HandOver | Phase::Over(_) = game.phase() {
                return;
            }
            let (seat, action) = passive_action(game);
            act_as(game, seat, action);
        }
        panic!("the hand did not end");
    }

    #[test]
    fn starts_by_dealing_the_first_hand() {
        let game = Game::start(config(3, None), 7).expect("valid game");
        assert_eq!(game.hand_number(), 1);
        assert_eq!(game.table().seats().len(), 4);
        assert!(game.table().is_hand_in_progress());
        assert_eq!(game.blinds_posted().len(), 2);
        let hero = game.table().seat(HERO).expect("the player sits");
        assert!(hero.hole_cards().is_some());
        assert!(matches!(
            game.phase(),
            Phase::HeroToAct(_) | Phase::BotToAct(_)
        ));
    }

    #[test]
    fn rejects_a_table_without_bots_or_with_too_many() {
        for bot_count in [0, 6] {
            assert_eq!(
                Game::start(config(bot_count, None), 1).err(),
                Some(Error::InvalidBotCount {
                    bot_count
                })
            );
        }
    }

    #[test]
    fn a_hand_ends_with_its_winners_and_keeps_the_chips() {
        let mut game = Game::start(config(2, None), 3).expect("valid game");
        let before = total_chips(&game);
        play_out_passively(&mut game);
        assert_eq!(game.phase(), Phase::HandOver);
        assert_eq!(total_chips(&game), before);
        let outcome = game.outcome();
        assert!(!outcome.wins.is_empty());
        // Nobody folded, so every seat showed down.
        assert_eq!(outcome.shown.len(), 3);
        let won: u64 = outcome.wins.iter().map(|win| win.amount.amount()).sum();
        assert_eq!(won, 30);
    }

    #[test]
    fn the_next_hand_is_dealt_until_the_limit() {
        let mut game = Game::start(config(1, Some(2)), 5).expect("valid game");
        play_out_passively(&mut game);
        game.next_hand().expect("deals");
        assert_eq!(game.hand_number(), 2);
        assert!(game.table().is_hand_in_progress());
        play_out_passively(&mut game);
        game.next_hand().expect("ends");
        assert_eq!(game.phase(), Phase::Over(End::HandLimit));
    }

    #[test]
    fn a_rebuy_tops_the_player_up_and_counts_against_the_result() {
        let mut game = Game::start(config(1, None), 9).expect("valid game");
        // The player folds every spot of the hand until it ends.
        while let Phase::HeroToAct(_) | Phase::BotToAct(_) = game.phase() {
            match game.phase() {
                Phase::HeroToAct(_) => game.act(Action::Fold, None).expect("legal"),
                Phase::BotToAct(seat) => game
                    .play(Thought {
                        seat,
                        action: Action::Call,
                        solution: None,
                    })
                    .or_else(|_| {
                        game.play(Thought {
                            seat,
                            action: Action::Check,
                            solution: None,
                        })
                    })
                    .expect("legal"),
                Phase::HandOver | Phase::Over(_) => {}
            }
        }
        assert_eq!(
            game.last_move(HERO),
            Some(LastMove {
                kind: Move::Fold,
                amount: None,
            })
        );
        assert!(game.can_rebuy());
        let lost = 1_000_u64.saturating_sub(game.hero_stack().amount());
        game.rebuy().expect("between hands");
        assert_eq!(game.hero_stack(), Chips::new(1_000));
        assert_eq!(game.rebought(), Chips::new(lost));
        assert_eq!(game.net(), -i128::from(lost));
        assert!(!game.can_rebuy());
    }

    #[test]
    fn an_answer_for_the_wrong_seat_is_refused() {
        let mut game = Game::start(config(2, None), 11).expect("valid game");
        let to_act = game.table().to_act().expect("someone acts");
        let other = game
            .table()
            .seats()
            .iter()
            .enumerate()
            .map(|(index, _)| crate::game::SeatId::new(index))
            .find(|seat| *seat != to_act)
            .expect("another seat");
        let refused = game.play(Thought {
            seat: other,
            action: Action::Fold,
            solution: None,
        });
        assert!(matches!(refused, Err(Error::StaleThought { .. })));
    }

    #[test]
    fn the_bots_read_the_players_action() {
        let mut game = Game::start(config(2, None), 17).expect("valid game");
        while let Phase::BotToAct(_) = game.phase() {
            let request = game.request().expect("a bot is to act");
            game.play(decide(request, small_budget()))
                .expect("legal action");
        }
        let Phase::HeroToAct(legal) = game.phase() else {
            panic!("the player should be to act");
        };
        let reading = decide(game.request().expect("the player acts"), small_budget());
        let raise = legal.raise.expect("a raise is open preflop");
        game.act(
            Action::Raise {
                to: raise.max_to,
            },
            Some(reading),
        )
        .expect("legal action");
        let range = game.ranges.get(HERO.index()).expect("the player's range");
        let weights = range.weights();
        let spread = weights.iter().copied().fold(0.0_f64, f64::max)
            - weights.iter().copied().fold(f64::MAX, f64::min);
        assert!(spread > 0.0, "the range was not narrowed");
    }

    // The moves carry their amounts: a raise its total, a call the chips it
    // adds, a check none; the latest one names its seat.
    #[test]
    fn moves_record_their_amounts_and_the_last_actor() {
        let mut game = Game::start(config(2, None), 21).expect("valid game");
        assert_eq!(game.last_action(), None);
        let raiser = game.table().to_act().expect("someone acts");
        let raise_to = Chips::new(30);
        act_as(
            &mut game,
            raiser,
            Action::Raise {
                to: raise_to,
            },
        );
        let raised = LastMove {
            kind: Move::Raise,
            amount: Some(raise_to),
        };
        assert_eq!(game.last_move(raiser), Some(raised));
        assert_eq!(game.last_action(), Some((raiser, raised)));

        let caller = game.table().to_act().expect("someone acts");
        let call_amount = game
            .table()
            .legal_actions()
            .expect("a decision")
            .call_amount;
        act_as(&mut game, caller, Action::Call);
        assert_eq!(
            game.last_action(),
            Some((
                caller,
                LastMove {
                    kind: Move::Call,
                    amount: Some(call_amount),
                }
            ))
        );
    }

    // Calling all-in reports the seat's whole bet of the street, as an all-in
    // raise does, not only the chips the call adds.
    #[test]
    fn an_all_in_call_reports_the_street_total() {
        let mut game = Game::start(config(1, None), 25).expect("valid game");
        let shover = game.table().to_act().expect("someone acts");
        let legal = game.table().legal_actions().expect("a decision");
        let all_in = legal.raise.expect("a raise is possible").max_to;
        act_as(
            &mut game,
            shover,
            Action::Raise {
                to: all_in,
            },
        );
        let caller = game.table().to_act().expect("someone acts");
        act_as(&mut game, caller, Action::Call);
        let all_in_for = |amount| {
            Some(LastMove {
                kind: Move::AllIn,
                amount: Some(amount),
            })
        };
        assert_eq!(game.last_move(shover), all_in_for(all_in));
        assert_eq!(game.last_move(caller), all_in_for(Chips::new(1_000)));
    }

    #[test]
    fn a_new_street_clears_the_last_action() {
        let mut game = Game::start(config(1, None), 23).expect("valid game");
        let board_before = game.table().board().len();
        while game.table().board().len() == board_before {
            let (seat, action) = passive_action(&game);
            act_as(&mut game, seat, action);
        }
        assert_eq!(game.last_action(), None);
        let check = game.table().legal_actions().expect("a decision");
        assert!(check.can_check());
    }

    fn small_budget() -> Budget {
        Budget {
            iteration_max: 200,
            time_limit: None,
        }
    }

    #[test]
    fn a_bot_decides_a_legal_action() {
        let mut game = Game::start(config(2, None), 13).expect("valid game");
        while let Phase::HeroToAct(legal) = game.phase() {
            let action = if legal.can_check() {
                Action::Check
            } else {
                Action::Call
            };
            game.act(action, None).expect("legal");
        }
        let legal = game.table().legal_actions().expect("a bot acts");
        let request = game.request().expect("a bot is to act");
        let thought = decide(
            request,
            Budget {
                iteration_max: 200,
                time_limit: None,
            },
        );
        assert!(legal.allows(thought.action), "{:?}", thought.action);
        game.play(thought).expect("legal action");
    }
}
