// A table between people, without bots: the host keeps it and every player
// sees it through their own snapshot. The table's clock lives here: a player
// out of time, or gone, checks when free to or folds, and the next hand is
// dealt a few seconds after the last one ended.

use std::time::Duration;

use rand::SeedableRng;
use rand::rngs::StdRng;

use crate::cards::Deck;
use crate::chips::Chips;
use crate::game::{
    self,
    Action,
    Blinds,
    SeatId,
    Table,
};
use crate::play::{
    End,
    Ledger,
    Phase,
    Seating,
    Snapshot,
    Standing,
};

// How long a finished hand stays on the table before the next is dealt.
pub const AUTO_DEAL: Duration = Duration::from_secs(6);
// The longest name a player can take, in characters.
pub const NAME_MAX: usize = 16;

// What the host chose for the table; the small blind is half the big one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Rules {
    pub big_blind: u32,
    pub stack_big_blinds: u32,
    pub hand_limit: Option<u32>,
    pub turn_seconds: Option<u32>,
}

impl Rules {
    pub fn blinds(self) -> Result<Blinds, game::Error> {
        Blinds::build(
            Chips::new(u64::from(self.big_blind / 2)),
            Chips::new(u64::from(self.big_blind)),
        )
    }

    pub fn stack(self) -> Chips {
        Chips::new(u64::from(self.big_blind).saturating_mul(u64::from(self.stack_big_blinds)))
    }

    fn turn_limit(self) -> Option<Duration> {
        self.turn_seconds
            .map(|seconds| Duration::from_secs(u64::from(seconds)))
    }
}

// A name as typed, trimmed, if it can be shown at the table.
pub fn player_name(typed: &str) -> Option<String> {
    let name = typed.trim();
    let length = name.chars().count();
    let printable = !name.chars().any(char::is_control);
    ((1..=NAME_MAX).contains(&length) && printable).then(|| name.to_owned())
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum Error {
    #[error(
        "a table seats {} to {} players, got {count}",
        game::SEAT_COUNT_MIN,
        game::SEAT_COUNT_MAX
    )]
    InvalidPlayerCount { count: usize },
    #[error(transparent)]
    Game(#[from] game::Error),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Ending {
    HandLimit,
    // A single seat has chips left.
    OneLeft,
}

#[derive(Debug)]
pub struct Room {
    rules: Rules,
    table: Table,
    ledger: Ledger,
    names: Vec<String>,
    connected: Vec<bool>,
    rebought: Vec<Chips>,
    rng: StdRng,
    hands_dealt: u32,
    end: Option<Ending>,
    // Time spent on the current decision or result.
    elapsed: Duration,
}

impl Room {
    // Seats the players in their order and deals the first hand.
    pub fn start(
        rules: Rules,
        names: Vec<String>,
        seed: u64,
    ) -> Result<Self, Error> {
        let count = names.len();
        if !(game::SEAT_COUNT_MIN..=game::SEAT_COUNT_MAX).contains(&count) {
            return Err(Error::InvalidPlayerCount {
                count,
            });
        }
        let table = Table::build(vec![rules.stack(); count], rules.blinds()?)?;
        let mut room = Self {
            rules,
            table,
            ledger: Ledger::new(count),
            names,
            connected: vec![true; count],
            rebought: vec![Chips::ZERO; count],
            rng: StdRng::seed_from_u64(seed),
            hands_dealt: 0,
            end: None,
            elapsed: Duration::ZERO,
        };
        room.deal()?;
        Ok(room)
    }

    pub fn names(&self) -> &[String] { &self.names }

    pub fn table(&self) -> &Table { &self.table }

    pub fn set_connected(
        &mut self,
        seat: SeatId,
        connected: bool,
    ) {
        if let Some(slot) = self.connected.get_mut(seat.index()) {
            *slot = connected;
        }
    }

    // Plays `action` for `seat`, refused unless it is that seat's turn.
    pub fn act(
        &mut self,
        seat: SeatId,
        action: Action,
    ) -> Result<(), Error> {
        let events = self.table.apply(seat, action)?;
        self.ledger.record(&self.table, &events);
        self.elapsed = Duration::ZERO;
        Ok(())
    }

    // Tops `seat` up to the starting stack between hands.
    pub fn rebuy(
        &mut self,
        seat: SeatId,
    ) -> Result<(), Error> {
        let added = self.table.top_up(seat, self.rules.stack())?;
        if let Some(rebought) = self.rebought.get_mut(seat.index()) {
            *rebought = rebought.saturating_add(added);
        }
        if self.end == Some(Ending::OneLeft)
            && self.table.seats_with_chips() >= game::SEAT_COUNT_MIN
        {
            self.end = None;
            self.elapsed = Duration::ZERO;
        }
        Ok(())
    }

    // Moves the clock on by `step`: the seat to act may run out of time, or
    // the next hand comes. Tells whether the table changed.
    pub fn advance(
        &mut self,
        step: Duration,
    ) -> Result<bool, Error> {
        if self.end.is_some() {
            return Ok(false);
        }
        self.elapsed = self.elapsed.saturating_add(step);
        match self.table.legal_actions() {
            Some(legal) => {
                let gone = !self
                    .connected
                    .get(legal.seat.index())
                    .copied()
                    .unwrap_or(false);
                let out_of_time = self
                    .rules
                    .turn_limit()
                    .is_some_and(|limit| self.elapsed >= limit);
                if !(gone || out_of_time) {
                    return Ok(false);
                }
                let action = if legal.can_check() {
                    Action::Check
                } else {
                    Action::Fold
                };
                self.act(legal.seat, action)?;
                Ok(true)
            }
            None if self.elapsed >= AUTO_DEAL => {
                self.next_hand()?;
                Ok(true)
            }
            None => Ok(false),
        }
    }

    // Deals the next hand, or ends the game when it cannot go on.
    fn next_hand(&mut self) -> Result<(), Error> {
        if self.table.is_hand_in_progress() || self.end.is_some() {
            return Ok(());
        }
        self.elapsed = Duration::ZERO;
        let limit_reached = self
            .rules
            .hand_limit
            .is_some_and(|limit| self.hands_dealt >= limit);
        self.end = if limit_reached {
            Some(Ending::HandLimit)
        } else if self.table.seats_with_chips() < game::SEAT_COUNT_MIN {
            Some(Ending::OneLeft)
        } else {
            None
        };
        if self.end.is_some() {
            return Ok(());
        }
        self.deal()
    }

    fn deal(&mut self) -> Result<(), Error> {
        let deck = Deck::shuffled(&mut self.rng);
        let events = self.table.start_hand(deck)?;
        self.hands_dealt = self.hands_dealt.saturating_add(1);
        self.ledger.record(&self.table, &events);
        self.elapsed = Duration::ZERO;
        Ok(())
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

    // What `viewer` may see of the table.
    pub fn snapshot(
        &self,
        viewer: SeatId,
    ) -> Snapshot {
        let stack = self.stack(viewer);
        let phase = match self.end {
            Some(Ending::HandLimit) => Phase::Over(End::HandLimit),
            Some(Ending::OneLeft) if stack.is_zero() => Phase::Over(End::Busted),
            Some(Ending::OneLeft) => Phase::Over(End::WonAll),
            None => match self.table.legal_actions() {
                Some(legal) if legal.seat == viewer => Phase::HeroToAct(legal),
                Some(legal) => Phase::OpponentToAct(legal.seat),
                None => Phase::HandOver,
            },
        };
        let rebought = self
            .rebought
            .get(viewer.index())
            .copied()
            .unwrap_or_default();
        let can_rebuy = !self.table.is_hand_in_progress()
            && self.end != Some(Ending::HandLimit)
            && stack < self.rules.stack();
        let net = i128::from(stack.amount())
            .saturating_sub(i128::from(self.rules.stack().amount()))
            .saturating_sub(i128::from(rebought.amount()));
        Snapshot::build(
            &self.table,
            &self.ledger,
            Standing {
                viewer,
                seating: Seating::Players(self.names.clone()),
                hand_number: self.hands_dealt,
                phase,
                can_rebuy,
                net,
                rebought,
                elapsed: self.elapsed,
            },
        )
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::{
        AUTO_DEAL,
        Action,
        Error,
        Room,
        Rules,
        SeatId,
        player_name,
    };
    use crate::chips::Chips;
    use crate::game;
    use crate::play::{
        End,
        Phase,
    };

    fn rules(turn_seconds: Option<u32>) -> Rules {
        Rules {
            big_blind: 10,
            stack_big_blinds: 100,
            hand_limit: None,
            turn_seconds,
        }
    }

    fn names(count: usize) -> Vec<String> { (0..count).map(|index| format!("P{index}")).collect() }

    fn to_act(room: &Room) -> SeatId { room.table().to_act().expect("someone acts") }

    #[test]
    fn seats_two_to_six_players() {
        for count in [2, 6] {
            let room = Room::start(rules(None), names(count), 1).expect("valid room");
            assert_eq!(room.table().seats().len(), count);
            assert!(room.table().is_hand_in_progress());
        }
        for count in [1, 7] {
            assert_eq!(
                Room::start(rules(None), names(count), 1).err(),
                Some(Error::InvalidPlayerCount {
                    count
                })
            );
        }
    }

    #[test]
    fn a_player_cannot_act_out_of_turn() {
        let mut room = Room::start(rules(None), names(3), 2).expect("valid room");
        let acting = to_act(&room);
        let other = SeatId::new((acting.index() + 1) % 3);
        assert!(matches!(
            room.act(other, Action::Fold),
            Err(Error::Game(game::Error::NotYourTurn { .. }))
        ));
        room.act(acting, Action::Fold).expect("their turn");
    }

    #[test]
    fn a_snapshot_shows_only_the_viewers_cards_until_the_showdown() {
        let mut room = Room::start(rules(None), names(3), 3).expect("valid room");
        for viewer in 0..3 {
            let snapshot = room.snapshot(SeatId::new(viewer));
            for (index, seat) in snapshot.seats.iter().enumerate() {
                assert_eq!(seat.hole_cards.is_some(), index == viewer);
            }
        }
        // Everyone checks or calls down to the showdown.
        while let Some(legal) = room.table().legal_actions() {
            let action = if legal.can_check() {
                Action::Check
            } else {
                Action::Call
            };
            room.act(legal.seat, action).expect("legal action");
        }
        let snapshot = room.snapshot(SeatId::new(0));
        assert_eq!(snapshot.phase, Phase::HandOver);
        assert!(snapshot.seats.iter().all(|seat| seat.hole_cards.is_some()));
    }

    #[test]
    fn the_viewer_to_act_gets_their_legal_actions() {
        let room = Room::start(rules(None), names(2), 4).expect("valid room");
        let acting = to_act(&room);
        assert!(matches!(
            room.snapshot(acting).phase,
            Phase::HeroToAct(legal) if legal.seat == acting
        ));
        let other = SeatId::new((acting.index() + 1) % 2);
        assert_eq!(room.snapshot(other).phase, Phase::OpponentToAct(acting));
    }

    #[test]
    fn out_of_time_a_player_checks_or_folds() {
        let mut room = Room::start(rules(Some(10)), names(2), 5).expect("valid room");
        let acting = to_act(&room);
        assert!(!room.advance(Duration::from_secs(9)).expect("ticks"));
        assert_eq!(to_act(&room), acting);
        assert!(room.advance(Duration::from_secs(1)).expect("ticks"));
        // Facing the big blind preflop, the small blind folds.
        let folded = room.snapshot(acting).seats.get(acting.index()).cloned();
        assert_eq!(
            folded.map(|seat| seat.status),
            Some(game::SeatStatus::Folded)
        );
    }

    #[test]
    fn without_a_timer_a_player_may_think_forever() {
        let mut room = Room::start(rules(None), names(2), 6).expect("valid room");
        let acting = to_act(&room);
        assert!(!room.advance(Duration::from_secs(3_600)).expect("ticks"));
        assert_eq!(to_act(&room), acting);
    }

    #[test]
    fn a_player_who_left_plays_at_once() {
        let mut room = Room::start(rules(None), names(3), 7).expect("valid room");
        let acting = to_act(&room);
        room.set_connected(acting, false);
        assert!(room.advance(Duration::ZERO).expect("ticks"));
        assert_ne!(room.table().to_act(), Some(acting));
    }

    #[test]
    fn the_next_hand_is_dealt_after_a_pause() {
        let mut room = Room::start(rules(None), names(2), 8).expect("valid room");
        room.act(to_act(&room), Action::Fold).expect("legal action");
        assert_eq!(room.snapshot(SeatId::new(0)).phase, Phase::HandOver);
        assert!(
            !room
                .advance(AUTO_DEAL.saturating_sub(Duration::from_millis(1)))
                .expect("ticks")
        );
        assert!(room.advance(Duration::from_millis(1)).expect("ticks"));
        assert_eq!(room.snapshot(SeatId::new(0)).hand_number, 2);
        assert!(room.table().is_hand_in_progress());
    }

    #[test]
    fn the_game_stops_at_the_hand_limit() {
        let mut room = Room::start(
            Rules {
                hand_limit: Some(1),
                ..rules(None)
            },
            names(2),
            9,
        )
        .expect("valid room");
        room.act(to_act(&room), Action::Fold).expect("legal action");
        room.advance(AUTO_DEAL).expect("ticks");
        assert_eq!(
            room.snapshot(SeatId::new(1)).phase,
            Phase::Over(End::HandLimit)
        );
        assert!(!room.snapshot(SeatId::new(1)).can_rebuy);
    }

    // Heads-up all-in: one player takes every chip, the game stops, and a
    // rebuy by the loser starts it again.
    #[test]
    fn a_busted_player_can_rebuy_to_go_on() {
        let mut room = Room::start(rules(None), names(2), 10).expect("valid room");
        let shover = to_act(&room);
        let all_in = room
            .table()
            .legal_actions()
            .and_then(|legal| legal.raise)
            .expect("a raise is open")
            .max_to;
        room.act(
            shover,
            Action::Raise {
                to: all_in,
            },
        )
        .expect("legal action");
        room.act(to_act(&room), Action::Call).expect("legal action");
        room.advance(AUTO_DEAL).expect("ticks");
        let busted = (0..2)
            .map(SeatId::new)
            .find(|seat| {
                room.snapshot(*seat)
                    .seats
                    .get(seat.index())
                    .is_some_and(|s| s.stack.is_zero())
            })
            .expect("this seed does not split the pot");
        let winner = SeatId::new(1 - busted.index());
        assert_eq!(room.snapshot(busted).phase, Phase::Over(End::Busted));
        assert_eq!(room.snapshot(winner).phase, Phase::Over(End::WonAll));
        assert!(room.snapshot(busted).can_rebuy);

        room.rebuy(busted).expect("between hands");
        let snapshot = room.snapshot(busted);
        assert_eq!(snapshot.rebought, Chips::new(1_000));
        assert_eq!(snapshot.net, -1_000);
        room.advance(AUTO_DEAL).expect("ticks");
        assert!(room.table().is_hand_in_progress());
    }

    #[test]
    fn names_are_trimmed_and_bounded() {
        assert_eq!(player_name("  Lucie "), Some("Lucie".to_owned()));
        assert_eq!(player_name("   "), None);
        assert_eq!(player_name(&"a".repeat(17)), None);
        assert_eq!(player_name("a\nb"), None);
    }
}
