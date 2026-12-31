# poker

A Texas Hold'em No-Limit desktop game for macOS and Linux: play against 1 to
5 bots, or with 1 to 5 friends over the internet. The bots play an
approximate equilibrium strategy computed in real time by counterfactual
regret minimisation.

## Install

```sh
curl -fsSL https://github.com/ljahier/pokernight/releases/latest/download/install.sh | sh
```

- macOS: installs `Poker.app` in `~/Applications`, for Apple Silicon and
  Intel.
- Linux: installs the AppImage as `~/.local/bin/poker`, with a menu entry.

The app is not notarised by Apple, which takes a paid developer account.
Gatekeeper only checks the files a browser, Messages or AirDrop downloaded:
those carry the `com.apple.quarantine` attribute, which `curl` does not set,
so the app installed by the script opens with a double click. The app is
signed ad hoc, which Apple Silicon requires and which costs nothing.

When the app comes from the disk image (`Poker-macos.dmg`) downloaded in a
browser instead, macOS refuses to open it the first time: open System
Settings, Privacy & Security, and choose Open Anyway beside the message about
Poker. Or remove the attribute: `xattr -dr com.apple.quarantine
/Applications/Poker.app`.

## Play with friends

One player hosts: in the app, choose Héberger une table, set the table and
open it. The lobby shows the table's code: send it to the others, who choose
Rejoindre une table and paste it. The host deals once everyone is seated,
from 2 to 6 players. There are no bots at such a table.

- The host's app keeps the table: it alone holds the deck and the hidden
  cards, and sends each player what their seat may see. A player cannot read
  another's cards from the traffic.
- The connections go through [iroh](https://www.iroh.computer): QUIC between
  the machines, through NATs, or through one of n0's free public relays when
  no direct path is found. No server is needed and no port has to be opened.
  The code names the host's key and relay, not its IP address.
- A player who leaves keeps their seat: they check or fold at once on each
  of their turns, and join again with the same code and name. A player out of
  time checks if they can, or folds. When the host leaves, the table closes.

## Build and run

```sh
cargo run --release
```

`RUST_LOG` changes the log level. The table's keys: `1` folds, `2` checks or
calls, `3` bets or raises, `N` or Enter deals the next hand, Escape opens the
menu.

## Language

The code is in English, as everything in this repository. The interface is
in French by decision of the project owner: `src/app/wording.rs` holds every
French text and is the only source file allowed accented letters.

## Release

```sh
cargo install cargo-packager --locked
./scripts/release.sh
```

`scripts/release.sh` builds the files of the current platform into
`target/dist`: on macOS, a universal `Poker.app` signed ad hoc, as
`Poker-macos.tar.gz` and `Poker-macos.dmg`; on Linux, `Poker-linux-<arch>.AppImage`
and the menu icon. It adds `install.sh` and the files' `SHA256SUMS`, which
`install.sh` checks. The icon is painted by the code, as the rest of the art:
`cargo run --release --example icon` writes it in the bundle sizes into
`target/icon`.

Pushing a `v*` tag to GitHub runs `.github/workflows/release.yml`, which
builds on macOS and Linux (x86_64 and aarch64) and publishes the files on the
tag's release. To try `install.sh` on a local build, point it at the files:

```sh
POKER_RELEASE_URL="file://$PWD/target/dist" sh scripts/install.sh
```

## Layout

- `src/cards`: cards, notation such as `As` or `Td`, shuffled and scripted decks.
- `src/chips`: the chip amount type.
- `src/evaluator`: ranks the best five-card hand among five to seven cards.
- `src/game`: the table state machine: blinds and dealer button, betting
  rounds with the no-limit minimum raise rule, all-ins, side pots and showdown.
- `src/solver`: ranges, the betting abstraction and the real-time Monte-Carlo
  CFR solver, plus equity against ranges.
- `src/bot`: draws a bot's action from its mixed strategy.
- `src/play`: a game against the bots, the ledger of the hand both kinds of
  games share, and the snapshot: what one seat may see of a table.
- `src/room`: a table between people: seating, rebuys, and its clock for
  decisions and the next deal.
- `src/net`: hosting and joining a table over iroh, and the messages between
  host and players.
- `src/paint`: the materials, cards, chips, avatars and icon, painted with
  tiny-skia.
- `src/app`: the iced interface: setup screen, lobby and table.
- `scripts`: the release build and the installer.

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
  probabilities for its hand.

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
