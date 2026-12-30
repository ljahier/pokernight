use rand::{
    Rng,
    RngExt,
};

use crate::cards::Card;
use crate::evaluator;
use crate::game::SEAT_COUNT_MAX;
use crate::solver::Error;
use crate::solver::range::{
    self,
    CARD_COUNT,
    COMBO_COUNT,
    Range,
};
use crate::solver::tree::STREET_COUNT;

pub(super) const BUCKET_COUNT: usize = 40;
const BOARD_SIZE: usize = 5;
// The runouts are sampled as a tree, so that a hand's strength on a street is
// an average over the cards that follow: from the flop, twelve turn cards with
// four river cards each; preflop, sixteen flops with two turn cards and two
// river cards each.
const FLOP_FAN_OUT: [usize; 2] = [12, 4];
const PREFLOP_FAN_OUT: [usize; 3] = [16, 2, 2];
// The board's length on each street, from preflop to the river.
const BOARD_LENGTHS: [usize; 4] = [0, 3, 4, 5];
const CARD_DRAW_ATTEMPT_MAX: u32 = 1_000;
const BOARD_ATTEMPT_MAX: u32 = 8;
const DEAL_ATTEMPT_MAX: u32 = 32;

// One sampled deal of a solver iteration, indexed by seat: each hand's
// bucket on every street of the tree, from the current one, and its strength
// on the full board.
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct Deal {
    pub buckets: [[usize; STREET_COUNT]; SEAT_COUNT_MAX],
    pub strengths: [u32; SEAT_COUNT_MAX],
}

// Everything about the cards a solve needs, computed once: a fixed set of
// full boards, every combo's strength on each of them, each contender's
// sampling distributions and their hand buckets.
#[derive(Debug, Clone)]
pub(super) struct Abstraction {
    contenders: Vec<usize>,
    board_count: usize,
    board_masks: Vec<u64>,
    // board * COMBO_COUNT + combo; zero for a combo blocked by the board.
    strengths: Vec<u32>,
    // (contender position * board_count + board) * COMBO_COUNT + combo.
    cumulative_weights: Vec<f64>,
    // seat * COMBO_COUNT + combo.
    buckets: Vec<u8>,
    // The buckets on the streets after the current one, on each board:
    // ((street - 1) * board_count + board) * seat_count + seat) * COMBO_COUNT
    // + combo.
    later_buckets: Vec<u8>,
    seat_count: usize,
}

impl Abstraction {
    pub(super) fn build<R: Rng + ?Sized>(
        known_board: &[Card],
        ranges: &[Range],
        contenders: &[usize],
        rng: &mut R,
    ) -> Result<Self, Error> {
        let known: Vec<usize> = known_board.iter().copied().map(range::card_index).collect();
        let boards = sample_boards(&known, rng)?;
        let board_count = boards.len();
        let board_masks: Vec<u64> = boards.iter().map(|board| cards_mask(board)).collect();
        let known_mask = cards_mask(&known);

        let mut strengths = vec![0_u32; board_count.saturating_mul(COMBO_COUNT)];
        for ((board, board_mask), board_strengths) in boards
            .iter()
            .zip(&board_masks)
            .zip(strengths.as_chunks_mut::<COMBO_COUNT>().0)
        {
            let board_cards = board.map(range::card_at);
            for (combo, slot) in board_strengths.iter_mut().enumerate() {
                if range::combo_mask(combo) & board_mask != 0 {
                    continue;
                }
                let Some([first, second]) = range::combo(combo) else {
                    continue;
                };
                let mut seven = [first; 7];
                if let Some(rest) = seven.get_mut(2..) {
                    for (slot, card) in rest.iter_mut().zip(board_cards) {
                        *slot = card.unwrap_or(first);
                    }
                }
                if let Some(slot) = seven.get_mut(1) {
                    *slot = second;
                }
                *slot = evaluator::strength(&seven);
            }
        }

        let normalized: Vec<Vec<f64>> = contenders
            .iter()
            .map(|seat| {
                let range = ranges.get(*seat).ok_or(Error::InvalidRanges)?;
                let weights: Vec<f64> = range
                    .weights()
                    .iter()
                    .enumerate()
                    .map(|(combo, weight)| {
                        if range::combo_mask(combo) & known_mask == 0 {
                            *weight
                        } else {
                            0.0
                        }
                    })
                    .collect();
                let total: f64 = weights.iter().sum();
                if !(total.is_finite() && total > 0.0) {
                    return Err(Error::InvalidRanges);
                }
                Ok(weights.into_iter().map(|weight| weight / total).collect())
            })
            .collect::<Result<_, Error>>()?;

        let mut cumulative_weights = Vec::with_capacity(
            contenders
                .len()
                .saturating_mul(board_count)
                .saturating_mul(COMBO_COUNT),
        );
        for weights in &normalized {
            for board_mask in &board_masks {
                let mut total = 0.0;
                cumulative_weights.extend(weights.iter().enumerate().map(|(combo, weight)| {
                    if range::combo_mask(combo) & board_mask == 0 {
                        total += weight;
                    }
                    total
                }));
            }
        }

        let sorted_combos: Vec<Vec<usize>> = board_masks
            .iter()
            .zip(strengths.as_chunks::<COMBO_COUNT>().0)
            .map(|(board_mask, board_strengths)| {
                let mut combos: Vec<usize> = (0..COMBO_COUNT)
                    .filter(|combo| range::combo_mask(*combo) & board_mask == 0)
                    .collect();
                combos
                    .sort_by_key(|combo| board_strengths.get(*combo).copied().unwrap_or_default());
                combos
            })
            .collect();

        let seat_count = ranges.len();
        let mut buckets = vec![0_u8; seat_count.saturating_mul(COMBO_COUNT)];
        for (position, seat) in contenders.iter().enumerate() {
            let opponent_weights = opponents_of(&normalized, position);
            let equities = equities_against(&opponent_weights, &sorted_combos, &strengths);
            let own = normalized.get(position).ok_or(Error::InvalidRanges)?;
            let start = seat.saturating_mul(COMBO_COUNT);
            if let Some(seat_buckets) = buckets.get_mut(start..start.saturating_add(COMBO_COUNT)) {
                assign_buckets(&equities, own, known_mask, seat_buckets);
            }
        }

        // On each later street, a hand is bucketed by its equity on the
        // board known then: the runouts sharing that board are consecutive,
        // and their mean is what the hand can expect from the cards to come.
        let root_street = BOARD_LENGTHS
            .iter()
            .position(|length| *length == known.len())
            .ok_or(Error::InvalidBoard {
                card_count: known.len(),
            })?;
        let later_street_count = BOARD_LENGTHS
            .len()
            .saturating_sub(root_street.saturating_add(1));
        let seat_block = seat_count.saturating_mul(COMBO_COUNT);
        let mut later_buckets = vec![
            0_u8;
            later_street_count
                .saturating_mul(board_count)
                .saturating_mul(seat_block)
        ];
        for later in 1..=later_street_count {
            let visible = BOARD_LENGTHS
                .get(root_street.saturating_add(later))
                .copied()
                .unwrap_or(BOARD_SIZE);
            let mut first = 0_usize;
            for group in boards.chunk_by(|left, right| left.get(..visible) == right.get(..visible))
            {
                let end = first.saturating_add(group.len());
                let group_combos = sorted_combos.get(first..end).unwrap_or_default();
                let group_strengths = strengths
                    .get(first.saturating_mul(COMBO_COUNT)..end.saturating_mul(COMBO_COUNT))
                    .unwrap_or_default();
                let visible_mask = group.first().map_or(known_mask, |board| {
                    cards_mask(board.get(..visible).unwrap_or_default())
                });
                for (position, seat) in contenders.iter().enumerate() {
                    let opponent_weights = opponents_of(&normalized, position);
                    let equities =
                        equities_against(&opponent_weights, group_combos, group_strengths);
                    let own = normalized.get(position).ok_or(Error::InvalidRanges)?;
                    let mut seat_buckets = vec![0_u8; COMBO_COUNT];
                    assign_buckets(&equities, own, visible_mask, &mut seat_buckets);
                    for board in first..end {
                        let start = later
                            .saturating_sub(1)
                            .saturating_mul(board_count)
                            .saturating_add(board)
                            .saturating_mul(seat_block)
                            .saturating_add(seat.saturating_mul(COMBO_COUNT));
                        if let Some(slots) =
                            later_buckets.get_mut(start..start.saturating_add(COMBO_COUNT))
                        {
                            slots.copy_from_slice(&seat_buckets);
                        }
                    }
                }
                first = end;
            }
        }

        Ok(Self {
            contenders: contenders.to_vec(),
            board_count,
            board_masks,
            strengths,
            cumulative_weights,
            buckets,
            later_buckets,
            seat_count,
        })
    }

    // The bucket of `combo` for `seat` on board `board`, `street` streets
    // after the current one.
    fn later_bucket(
        &self,
        street: usize,
        board: usize,
        seat: usize,
        combo: usize,
    ) -> usize {
        street
            .checked_sub(1)
            .and_then(|later| later.checked_mul(self.board_count))
            .and_then(|start| start.checked_add(board))
            .and_then(|start| start.checked_mul(self.seat_count))
            .and_then(|start| start.checked_add(seat))
            .and_then(|start| start.checked_mul(COMBO_COUNT))
            .and_then(|start| start.checked_add(combo))
            .and_then(|index| self.later_buckets.get(index))
            .map_or(0, |bucket| usize::from(*bucket))
    }

    pub(super) fn bucket(
        &self,
        seat: usize,
        combo: usize,
    ) -> usize {
        seat.checked_mul(COMBO_COUNT)
            .and_then(|start| start.checked_add(combo))
            .and_then(|index| self.buckets.get(index))
            .map_or(0, |bucket| usize::from(*bucket))
    }

    // Draws a board of the fixed set, then conflict-free hole cards for every
    // contender from their range weights, by rejection.
    pub(super) fn sample_deal<R: Rng + ?Sized>(
        &self,
        rng: &mut R,
    ) -> Option<Deal> {
        for _ in 0..BOARD_ATTEMPT_MAX {
            let board = rng.random_range(0..self.board_count);
            let board_mask = self.board_masks.get(board).copied()?;
            'deal: for _ in 0..DEAL_ATTEMPT_MAX {
                let mut deal = Deal::default();
                let mut dealt_mask = board_mask;
                for (position, seat) in self.contenders.iter().enumerate() {
                    let Some(combo) = self.sample_combo(position, board, rng) else {
                        break 'deal;
                    };
                    let combo_mask = range::combo_mask(combo);
                    if dealt_mask & combo_mask != 0 {
                        continue 'deal;
                    }
                    dealt_mask |= combo_mask;
                    let strength = board
                        .checked_mul(COMBO_COUNT)
                        .and_then(|start| start.checked_add(combo))
                        .and_then(|index| self.strengths.get(index))
                        .copied()?;
                    if let Some(slot) = deal.strengths.get_mut(*seat) {
                        *slot = strength;
                    }
                    if let Some(slot) = deal.buckets.get_mut(*seat) {
                        for (street, bucket) in slot.iter_mut().enumerate() {
                            *bucket = if street == 0 {
                                self.bucket(*seat, combo)
                            } else {
                                self.later_bucket(street, board, *seat, combo)
                            };
                        }
                    }
                }
                return Some(deal);
            }
        }
        None
    }

    fn sample_combo<R: Rng + ?Sized>(
        &self,
        position: usize,
        board: usize,
        rng: &mut R,
    ) -> Option<usize> {
        let start = position
            .checked_mul(self.board_count)?
            .checked_add(board)?
            .checked_mul(COMBO_COUNT)?;
        let cumulative = self
            .cumulative_weights
            .get(start..start.checked_add(COMBO_COUNT)?)?;
        let total = cumulative.last().copied()?;
        if total <= 0.0 {
            return None;
        }
        let target = rng.random::<f64>() * total;
        let combo = cumulative.partition_point(|weight| *weight <= target);
        (combo < COMBO_COUNT).then_some(combo)
    }
}

// The summed range weights of every contender but the one at `position`.
fn opponents_of(
    normalized: &[Vec<f64>],
    position: usize,
) -> Vec<f64> {
    let mut opponent_weights = vec![0.0; COMBO_COUNT];
    for (_, weights) in normalized
        .iter()
        .enumerate()
        .filter(|(other, _)| *other != position)
    {
        for (sum, weight) in opponent_weights.iter_mut().zip(weights) {
            *sum += weight;
        }
    }
    opponent_weights
}

fn cards_mask(cards: &[usize]) -> u64 {
    cards
        .iter()
        .fold(0, |mask, card| mask | range::card_mask(*card))
}

// The known board completed: itself on the river, every river card on the
// turn, turn cards with a few rivers each on the flop, flops with a few
// turns and rivers each preflop. Runouts sharing a street's board are
// consecutive.
fn sample_boards<R: Rng + ?Sized>(
    known: &[usize],
    rng: &mut R,
) -> Result<Vec<[usize; BOARD_SIZE]>, Error> {
    let known_mask = cards_mask(known);
    if known.len() > BOARD_SIZE
        || known_mask.count_ones() != u32::try_from(known.len()).unwrap_or(0)
    {
        return Err(Error::InvalidBoard {
            card_count: known.len(),
        });
    }
    let mut base = [0_usize; BOARD_SIZE];
    for (slot, card) in base.iter_mut().zip(known) {
        *slot = *card;
    }
    let missing = BOARD_SIZE.saturating_sub(known.len());
    match missing {
        0 => Ok(vec![base]),
        1 => Ok((0..CARD_COUNT)
            .filter(|card| known_mask & range::card_mask(*card) == 0)
            .map(|card| {
                let mut board = base;
                if let Some(last) = board.last_mut() {
                    *last = card;
                }
                board
            })
            .collect()),
        2 => fan_out(base, known.len(), known_mask, &FLOP_FAN_OUT, rng),
        _ => fan_out(base, known.len(), known_mask, &PREFLOP_FAN_OUT, rng),
    }
}

// Completes `base`, whose first `filled` cards are known, street by street:
// each partial board gets `counts[street]` distinct draws of that street's
// cards, so the runouts sharing a street's board are consecutive.
fn fan_out<R: Rng + ?Sized>(
    base: [usize; BOARD_SIZE],
    filled: usize,
    known_mask: u64,
    counts: &[usize],
    rng: &mut R,
) -> Result<Vec<[usize; BOARD_SIZE]>, Error> {
    let invalid = Error::InvalidBoard {
        card_count: filled,
    };
    let mut boards = vec![(base, known_mask)];
    let mut length = filled;
    for count in counts {
        let next_length = BOARD_LENGTHS
            .iter()
            .copied()
            .find(|street| *street > length)
            .ok_or_else(|| invalid.clone())?;
        let mut next = Vec::with_capacity(boards.len().saturating_mul(*count));
        for (board, mask) in &boards {
            // Distinct draws for one partial board: no card of one draw is in
            // another, so each turn or river card appears once.
            let mut drawn_mask = *mask;
            for _ in 0..*count {
                let mut child = *board;
                let mut child_mask = *mask;
                for slot in child.iter_mut().take(next_length).skip(length) {
                    let card = draw_card(drawn_mask, rng).ok_or_else(|| invalid.clone())?;
                    drawn_mask |= range::card_mask(card);
                    child_mask |= range::card_mask(card);
                    *slot = card;
                }
                next.push((child, child_mask));
            }
        }
        boards = next;
        length = next_length;
    }
    Ok(boards.into_iter().map(|(board, _)| board).collect())
}

pub(super) fn draw_card<R: Rng + ?Sized>(
    dead_mask: u64,
    rng: &mut R,
) -> Option<usize> {
    (0..CARD_DRAW_ATTEMPT_MAX)
        .map(|_| rng.random_range(0..CARD_COUNT))
        .find(|card| dead_mask & range::card_mask(*card) == 0)
}

fn value_at(
    values: &[f64],
    index: usize,
) -> f64 {
    values.get(index).copied().unwrap_or_default()
}

fn add_at(
    values: &mut [f64],
    index: usize,
    amount: f64,
) {
    if let Some(value) = values.get_mut(index) {
        *value += amount;
    }
}

// Each combo's equity against `opponent_weights` over the fixed boards. On
// each board the combos are swept by increasing strength; card removal is
// handled by inclusion-exclusion on per-card weight totals, and ties count
// half.
fn equities_against(
    opponent_weights: &[f64],
    sorted_combos: &[Vec<usize>],
    strengths: &[u32],
) -> Vec<f64> {
    let mut scores = vec![0.0; COMBO_COUNT];
    let mut totals = vec![0.0; COMBO_COUNT];
    for (combos, board_strengths) in sorted_combos
        .iter()
        .zip(strengths.as_chunks::<COMBO_COUNT>().0)
    {
        let mut all_card = [0.0; CARD_COUNT];
        let mut all_total = 0.0;
        for combo in combos {
            let weight = value_at(opponent_weights, *combo);
            all_total += weight;
            for card in range::combo_cards(*combo).unwrap_or_default() {
                add_at(&mut all_card, card, weight);
            }
        }
        let mut below_card = [0.0; CARD_COUNT];
        let mut below_total = 0.0;
        let mut group_card = [0.0; CARD_COUNT];
        let strength_of = |combo: usize| board_strengths.get(combo).copied().unwrap_or_default();
        for group in combos.chunk_by(|left, right| strength_of(*left) == strength_of(*right)) {
            let mut group_total = 0.0;
            for combo in group {
                let weight = value_at(opponent_weights, *combo);
                group_total += weight;
                for card in range::combo_cards(*combo).unwrap_or_default() {
                    add_at(&mut group_card, card, weight);
                }
            }
            for combo in group {
                let weight = value_at(opponent_weights, *combo);
                let [first, second] = range::combo_cards(*combo).unwrap_or_default();
                let win =
                    below_total - value_at(&below_card, first) - value_at(&below_card, second);
                let tie =
                    group_total - value_at(&group_card, first) - value_at(&group_card, second)
                        + weight;
                let total =
                    all_total - value_at(&all_card, first) - value_at(&all_card, second) + weight;
                add_at(&mut scores, *combo, win + 0.5 * tie);
                add_at(&mut totals, *combo, total);
            }
            below_total += group_total;
            for combo in group {
                for card in range::combo_cards(*combo).unwrap_or_default() {
                    let weight = value_at(&group_card, card);
                    add_at(&mut below_card, card, weight);
                    if let Some(value) = group_card.get_mut(card) {
                        *value = 0.0;
                    }
                }
            }
        }
    }
    scores
        .iter()
        .zip(&totals)
        .map(|(score, total)| if *total > 0.0 { score / total } else { 0.0 })
        .collect()
}

// Equal-mass quantiles of the seat's own range by equity; hands of equal
// equity share a bucket, and hands outside the range get the bucket of their
// equity. Combos blocked by the board stay in bucket 0.
fn assign_buckets(
    equities: &[f64],
    own_weights: &[f64],
    known_mask: u64,
    buckets: &mut [u8],
) {
    let mut combos: Vec<usize> = (0..COMBO_COUNT)
        .filter(|combo| range::combo_mask(*combo) & known_mask == 0)
        .collect();
    combos.sort_by(|left, right| value_at(equities, *left).total_cmp(&value_at(equities, *right)));
    let total: f64 = combos
        .iter()
        .map(|combo| value_at(own_weights, *combo))
        .sum();
    if total <= 0.0 {
        return;
    }
    let bucket_count = u8::try_from(BUCKET_COUNT).unwrap_or(u8::MAX);
    let mut cumulative = 0.0;
    let mut bucket = 0_u8;
    for group in
        combos.chunk_by(|left, right| value_at(equities, *left) == value_at(equities, *right))
    {
        let mass: f64 = group
            .iter()
            .map(|combo| value_at(own_weights, *combo))
            .sum();
        let middle = (cumulative + mass / 2.0) / total;
        while bucket.saturating_add(1) < bucket_count
            && f64::from(bucket.saturating_add(1)) / f64::from(bucket_count) <= middle
        {
            bucket = bucket.saturating_add(1);
        }
        for combo in group {
            if let Some(slot) = buckets.get_mut(*combo) {
                *slot = bucket;
            }
        }
        cumulative += mass;
    }
}
