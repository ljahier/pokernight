// The motion between two moments of the table. Each change of the game is
// staged from what the screen showed before it: cards dealt one by one, chips
// pushed to the bets and swept into the pot, the board turned street by
// street, hands shown, then the pot pushed to the winners. The screen shows
// the final state of whatever has finished, and the moving parts in between.

use std::time::{
    Duration,
    Instant,
};

use num_traits::ToPrimitive;

use super::scene::{
    Place,
    TableView,
};

const PLACE_COUNT: usize = 6;
const DEAL_STAGGER: Duration = Duration::from_millis(70);
const DEAL: Duration = Duration::from_millis(280);
const BET: Duration = Duration::from_millis(260);
const FOLD: Duration = Duration::from_millis(260);
const SWEEP: Duration = Duration::from_millis(320);
const GAP: Duration = Duration::from_millis(120);
const FLOP_STAGGER: Duration = Duration::from_millis(130);
const FLIP: Duration = Duration::from_millis(340);
// Between the streets of an all-in runout, so each can be read.
const RUNOUT_PAUSE: Duration = Duration::from_millis(850);
const REVEAL: Duration = Duration::from_millis(360);
const REVEAL_PAUSE: Duration = Duration::from_millis(500);
const PAYOUT_PAUSE: Duration = Duration::from_millis(350);
const PAYOUT: Duration = Duration::from_millis(520);
// A target with no length of its own: done as soon as it starts.
const INSTANT: Duration = Duration::from_millis(1);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    // One of the two hole cards of the seat at a place, flying from the
    // dealer to the seat.
    Deal { place: Place, card: usize },
    // Chips pushed from the seat at a place to its bet.
    Bet(Place),
    // The seat's cards slid away and faded out.
    Fold(Place),
    // The bets swept into the pot at the end of a street.
    Sweep,
    // A board card turned over.
    Board(usize),
    // A bot's cards turned over at the showdown.
    Reveal(Place),
    // The pot pushed to the winners.
    Payout,
    // The result is shown: winners, winning five and the dock.
    Settle,
}

#[derive(Debug, Clone, Copy)]
struct Tween {
    target: Target,
    delay: Duration,
    duration: Duration,
}

#[derive(Debug, Clone, Default)]
pub struct Motion {
    started: Option<Instant>,
    tweens: Vec<Tween>,
    pot_from: u32,
    stacks_from: Vec<(Place, u32)>,
    // The bets as they stood when the street closed, until they are swept.
    street_bets: Vec<(Place, u32)>,
    dealing: bool,
}

// Fast at first, gentle at the end.
fn ease_out(share: f32) -> f32 {
    let rest = 1.0 - share.clamp(0.0, 1.0);
    1.0 - rest * rest * rest
}

pub fn lerp(
    from: f32,
    to: f32,
    share: f32,
) -> f32 {
    from + (to - from) * share
}

fn lerp_amount(
    from: u32,
    to: u32,
    share: f32,
) -> u32 {
    if share >= 1.0 {
        return to;
    }
    let from_f = f64::from(from);
    let value = from_f + (f64::from(to) - from_f) * f64::from(share.clamp(0.0, 1.0));
    value.round().to_u32().unwrap_or(to)
}

// When the last of `tweens` ends.
fn end_of(tweens: &[Tween]) -> Duration {
    tweens
        .iter()
        .map(|tween| tween.delay.saturating_add(tween.duration))
        .max()
        .unwrap_or(Duration::ZERO)
}

#[derive(Default)]
struct Timeline {
    tweens: Vec<Tween>,
    cursor: Duration,
}

impl Timeline {
    fn add(
        &mut self,
        target: Target,
        delay: Duration,
        duration: Duration,
    ) {
        self.tweens.push(Tween {
            target,
            delay,
            duration,
        });
    }

    // Moves the cursor past everything added so far, plus `pause`.
    fn settle(
        &mut self,
        pause: Duration,
    ) {
        if !self.tweens.is_empty() {
            self.cursor = end_of(&self.tweens).saturating_add(pause);
        }
    }
}

impl Motion {
    // Stages the change from `from`, what the screen showed, to `to`. Without
    // `from`, the first hand of a game is dealt.
    pub fn between(
        from: Option<&TableView>,
        to: &TableView,
        now: Instant,
    ) -> Self {
        let mut timeline = Timeline::default();
        let mut street_bets = Vec::new();
        let new_hand = from.is_none_or(|from| from.hand != to.hand);
        match from {
            Some(from) if !new_hand => {
                street_bets = changes(&mut timeline, from, to);
            }
            _ => deal(&mut timeline, to),
        }
        Self {
            started: Some(now),
            tweens: timeline.tweens,
            // A new hand's pot starts empty and fills with the blinds.
            pot_from: match from {
                Some(from) if !new_hand => from.pot,
                _ => 0,
            },
            stacks_from: from.map_or_else(Vec::new, |from| {
                from.seats
                    .iter()
                    .map(|seat| (seat.place, seat.stack))
                    .collect()
            }),
            street_bets,
            dealing: new_hand,
        }
    }

    fn elapsed(
        &self,
        now: Instant,
    ) -> Duration {
        self.started.map_or(Duration::MAX, |started| {
            now.saturating_duration_since(started)
        })
    }

    pub fn is_running(
        &self,
        now: Instant,
    ) -> bool {
        self.started.is_some() && self.elapsed(now) < end_of(&self.tweens)
    }

    // How far `target` has gone, eased, from 0 before it starts to 1 once
    // done; None when this motion does not move it.
    pub fn progress(
        &self,
        target: Target,
        now: Instant,
    ) -> Option<f32> {
        let tween = self.tweens.iter().find(|tween| tween.target == target)?;
        let elapsed = self.elapsed(now);
        if elapsed >= tween.delay.saturating_add(tween.duration) {
            return Some(1.0);
        }
        let into = elapsed.saturating_sub(tween.delay);
        Some(ease_out(
            into.as_secs_f32() / tween.duration.as_secs_f32().max(0.001),
        ))
    }

    // Whether `target` is done or not moved at all.
    pub fn done(
        &self,
        target: Target,
        now: Instant,
    ) -> bool {
        self.progress(target, now).is_none_or(|share| share >= 1.0)
    }

    // Whether every board card has turned.
    pub fn board_done(
        &self,
        now: Instant,
    ) -> bool {
        (0..5).all(|index| self.done(Target::Board(index), now))
    }

    pub fn settled(
        &self,
        now: Instant,
    ) -> bool {
        self.done(Target::Settle, now)
    }

    pub fn dealing(&self) -> bool { self.dealing }

    pub fn street_bets(&self) -> &[(Place, u32)] { &self.street_bets }

    // The pot shown: it counts the chips in as they reach the bets.
    pub fn pot(
        &self,
        to: u32,
        now: Instant,
    ) -> u32 {
        let pushed = self
            .tweens
            .iter()
            .filter(|tween| matches!(tween.target, Target::Bet(_)))
            .filter_map(|tween| self.progress(tween.target, now))
            .reduce(f32::min);
        lerp_amount(self.pot_from, to, pushed.unwrap_or(1.0))
    }

    // The stack shown at `place`: it drops as the chips go out, and grows as
    // the pot comes in.
    pub fn stack(
        &self,
        place: Place,
        to: u32,
        now: Instant,
    ) -> u32 {
        let Some(from) = self
            .stacks_from
            .iter()
            .find(|(at, _)| *at == place)
            .map(|(_, stack)| *stack)
        else {
            return to;
        };
        let share = if to < from {
            self.progress(Target::Bet(place), now)
        } else {
            self.progress(Target::Payout, now)
        };
        lerp_amount(from, to, share.unwrap_or(1.0))
    }
}

// Two rounds of cards, one at a time, clockwise from the left of the dealer,
// to every seat in the hand; the blinds go in at the same time.
fn deal(
    timeline: &mut Timeline,
    to: &TableView,
) {
    let dealer = to.dealer().map_or(0, |place| place.0);
    let mut places: Vec<Place> = to
        .seats
        .iter()
        .filter(|seat| seat.cards.is_some() || !seat.folded)
        .map(|seat| seat.place)
        .collect();
    places.sort_by_key(|place| {
        place
            .0
            .saturating_add(PLACE_COUNT)
            .saturating_sub(dealer.saturating_add(1))
            % PLACE_COUNT
    });
    let mut delay = Duration::ZERO;
    for card in 0..2 {
        for place in &places {
            timeline.add(
                Target::Deal {
                    place: *place,
                    card,
                },
                delay,
                DEAL,
            );
            delay = delay.saturating_add(DEAL_STAGGER);
        }
    }
    for (place, _) in &to.bets {
        timeline.add(Target::Bet(*place), Duration::ZERO, BET);
    }
}

// Stages a change within a hand, and returns the bets as they stood when
// the street closed, if it did.
fn changes(
    timeline: &mut Timeline,
    from: &TableView,
    to: &TableView,
) -> Vec<(Place, u32)> {
    let hand_ends = to.hand_over() && !from.hand_over();
    let street_ends = to.board.len() > from.board.len() || hand_ends;

    for seat in &to.seats {
        let was_in = from.seat(seat.place).is_some_and(|before| !before.folded);
        if seat.folded && was_in && !seat.place.is_hero() {
            timeline.add(Target::Fold(seat.place), Duration::ZERO, FOLD);
        }
    }

    let mut street_bets = Vec::new();
    if street_ends {
        // The chips that went in with the closing action are no longer among
        // the bets: they show as what the stack lost.
        for seat in &to.seats {
            let before = from.seat(seat.place);
            let lost = before.map_or(0, |before| before.stack.saturating_sub(seat.stack));
            let amount = from.bet(seat.place).saturating_add(lost);
            if lost > 0 {
                timeline.add(Target::Bet(seat.place), Duration::ZERO, BET);
            }
            if amount > 0 {
                street_bets.push((seat.place, amount));
            }
        }
    } else {
        for (place, amount) in &to.bets {
            if *amount > from.bet(*place) {
                timeline.add(Target::Bet(*place), Duration::ZERO, BET);
            }
        }
    }
    timeline.settle(Duration::ZERO);

    if !street_bets.is_empty() {
        timeline.add(Target::Sweep, timeline.cursor, SWEEP);
        timeline.settle(GAP);
    }

    if hand_ends {
        let mut revealed = false;
        for seat in &to.seats {
            let hidden_before = from
                .seat(seat.place)
                .is_some_and(|before| before.cards.is_none());
            if !seat.place.is_hero() && seat.cards.is_some() && hidden_before {
                timeline.add(Target::Reveal(seat.place), timeline.cursor, REVEAL);
                revealed = true;
            }
        }
        if revealed {
            timeline.settle(REVEAL_PAUSE);
        }
    }

    let first_new = from.board.len();
    let streets: Vec<Vec<usize>> = [0..3, 3..4, 4..5]
        .into_iter()
        .map(|street| {
            street
                .filter(|index| *index >= first_new && *index < to.board.len())
                .collect::<Vec<usize>>()
        })
        .filter(|cards| !cards.is_empty())
        .collect();
    for (number, cards) in streets.iter().enumerate() {
        if number > 0 {
            timeline.settle(RUNOUT_PAUSE);
        }
        let mut delay = timeline.cursor;
        for index in cards {
            timeline.add(Target::Board(*index), delay, FLIP);
            delay = delay.saturating_add(FLOP_STAGGER);
        }
    }

    if hand_ends {
        timeline.settle(PAYOUT_PAUSE);
        timeline.add(Target::Payout, timeline.cursor, PAYOUT);
        timeline.settle(Duration::ZERO);
        timeline.add(Target::Settle, timeline.cursor, INSTANT);
    }
    street_bets
}
