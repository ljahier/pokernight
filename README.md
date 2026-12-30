# poker

A local Texas Hold'em No-Limit trainer: play alone against 1 to 5 bots in the
browser, with aids to learn (hand strength, equity, pot odds, the bots' mixed
strategies). The bots play an approximate equilibrium strategy computed in real
time by counterfactual regret minimisation.

## Language

The backend is in English, as everything in this repository. The page is in
French by decision of the project owner: the API carries data and stable codes
only (action kinds, amounts, hand categories, strategies, error codes), and
`static/index.html` turns them into French text. This file is therefore the
only one allowed to contain accented letters.

## Run

```sh
cargo run --release
```

Then open http://127.0.0.1:3000. Set `PORT` to use another port and
`RUST_LOG` to change the log level.

The analysis (equity, pot odds) and the bots' reasoning are hidden by default
so the player estimates first. Keyboard shortcuts: `1` folds, `2` checks or
calls, `3` bets or raises, `a` shows the analysis, `c` asks the coach, `n`
deals the next hand.

## Layout

- `src/cards`: cards, notation such as `As` or `Td`, shuffled and scripted decks.
- `src/chips`: the chip amount type.
- `src/evaluator`: ranks the best five-card hand among five to seven cards.
- `src/game`: the table state machine: blinds and dealer button, betting
  rounds with the no-limit minimum raise rule, all-ins, side pots and showdown.
- `src/solver`: ranges, the betting abstraction and the real-time Monte-Carlo
  CFR solver, plus equity against ranges.
- `src/bot`: draws a bot's action from its mixed strategy, or picks the most
  probable action to advise the human.
- `src/session`: the game task. It owns the table, plays the bots with a short
  delay, and publishes snapshots through a watch channel; requests reach it
  through a bounded channel. Bots' cards stay hidden until they show down.
- `src/http`: the axum routes and their DTOs. The page receives snapshots as
  server-sent events (`GET /api/events`) and acts with `POST /api/action`.
- `static/index.html`: the page, embedded in the binary.

## API

| Method | Path             | Body                                          |
| ------ | ---------------- | --------------------------------------------- |
| GET    | `/api/state`     |                                               |
| GET    | `/api/events`    | server-sent events, one snapshot per change   |
| POST   | `/api/game`      | `{"bot_count": 3, "stack": 1000, "big_blind": 10, "hand_limit": 50, "turn_seconds": 30}`, both optional |
| POST   | `/api/action`    | `{"kind": "fold" \| "check" \| "call"}` or `{"kind": "raise", "amount": 60}` |
| POST   | `/api/next-hand` | deals at once instead of waiting              |
| POST   | `/api/pause`     | `{"paused": true}`                            |
| POST   | `/api/rebuy`     | tops the human up to the starting stack       |
| GET    | `/api/advice`    |                                               |

The next hand is dealt automatically 3.5 s after a hand ends. Pausing stops
the bots and the automatic deal; the human may still act on their turn. A game
ends when the human is out of chips, holds every chip, or has played the
`hand_limit` hands. Between hands, or once busted, the human can rebuy back to
the starting stack as in a cash game; rebought chips are reported in
`rebought` and deducted from the result. With `turn_seconds`, the human has
that long for each decision, from 5 to 300 seconds; the clock stops while
paused, and when it runs out the human checks if they can, or folds.

Errors answer `{"code": "...", "message": "..."}`: the page shows a French
message for each `code`, the `message` is for developers.

## Rules implemented

- Heads-up, the dealer posts the small blind and acts first preflop only.
- A raise must be at least the size of the previous full bet or raise. An
  all-in raise smaller than that does not reopen the betting for players who
  already acted: they can only call or fold.
- The part of a bet that nobody matched is returned before showdown.
- A tied pot is split; odd chips go to the winners closest to the dealer's left.
- No burn cards are dealt: with a uniformly shuffled deck this changes nothing.

## How the bots play

- **Ranges.** Every seat starts a hand with a uniform range over the 1326
  two-card combinations. After each action, the actor's range is updated with
  Bayes' rule: each combination is weighted by the probability that the
  strategy plays that action with it. The human's actions update their range
  the same way, with the strategy computed for their spot.
- **Solving.** At each decision, the spot is solved from public information
  only, never from hidden cards, by external-sampling Monte-Carlo CFR. The
  tree plays the hand out to the river: the betting of the streets to come is
  part of the game being solved, and each iteration deals the contenders hands
  drawn from their ranges and a sampled runout. The tree goes as deep as its
  node limit allows: at a hundred big blinds, to the river heads-up and
  three-handed from preflop, and up to four players from the flop; a street
  or more less in bigger pots. The search stops after 1.2 s or two million
  iterations.
- **Buckets.** On each street, hands are grouped into 40 buckets by equity
  against the other ranges on the board known then. Runouts are sampled as a
  tree: from the flop, twelve turn cards with four river cards each; preflop,
  sixteen flops with two turn cards and two river cards each. A hand's bucket
  on a street is its equity over the runouts that share that street's board;
  on the river, it is exact.
- **Abstraction.** Bets of a third and three quarters of the pot, raises to
  half and one pot, and all-in; multiway pots use three quarters of the pot to
  open and one pot to re-raise. On the streets after the current one, three
  quarters of the pot and all-in, with fewer raises. Amounts are rounded to
  the big blind. When the tree stops before the river, all-in is offered only
  when the effective stack is at most two and a half pots: a tree that ends
  early would see a deep all-in as the only way to win more than one bet.
  Off-tree sizes chosen by the human are mapped with pseudo-harmonic action
  translation.
- **Playing.** The bot draws its action at random with the strategy's
  probabilities for its hand. The coach shows the human the strategy for their
  hand and its most probable action.

### Limits

- In pots of four players or more preflop, and of five or more on the flop,
  the tree stops before the river: its leaves are valued as a showdown on
  random runouts, so the betting that would follow is ignored there.
- CFR only guarantees convergence to an equilibrium in two-player zero-sum
  games. With three players or more, the strategy is a sound heuristic, as in
  Pluribus, but has no guarantee.
- Each spot is re-solved without safe subgame solving, and the time budget
  limits convergence. Strategies are approximate, so a probability under 2% is
  treated as zero. On a heads-up turn, the exploitability of the abstract
  strategy falls from about 18 big blinds a hand after 50 iterations to about
  1 after 200 000, what a bot reaches on a heads-up flop in its time budget.

## Checks

```sh
cargo +nightly fmt --all --check
cargo check --all-targets
cargo clippy --all-targets --all-features -- -D warnings
cargo nextest run --all-targets --all-features --run-ignored all --no-fail-fast
cargo deny check
cargo audit
```

## Benches

Measurements live in `benches/`, not in the tests:

```sh
# Solver speed on a 6-max preflop and a heads-up river (criterion).
cargo bench --bench solver
# How often the bots give up to constant pot-share bets with any two cards.
cargo bench --bench steals
# How the bots fare against a player who always calls, always bets the pot or
# always goes all-in, and how often they go all-in on each street.
cargo bench --bench shoves
```
