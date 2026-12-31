// The table screen: seats around the felt, the board, the pot and the bets,
// and the leather dock at the bottom for the current moment of the hand.

use std::time::{
    Duration,
    Instant,
};

use iced::widget::canvas::{
    self,
    Frame,
    Geometry,
    Path,
    Stroke,
};
use iced::widget::text::Wrapping;
use iced::widget::{
    Space,
    column,
    container,
    row,
    slider,
};
use iced::{
    Alignment,
    Element,
    Length,
    Radians,
    Rectangle,
    Renderer,
    Theme,
    mouse,
};

use super::motion::{
    Motion,
    Target,
    lerp,
};
use super::scene::{
    Badge,
    DockKind,
    MarkerKind,
    Place,
    SeatView,
    Settings,
    TableView,
};
use super::stage::Layers;
use super::style::{
    self,
    Tone,
};
use super::ui::{
    self,
    Size,
};
use super::{
    Message,
    Play,
    wording,
};
use crate::cards::Card;
use crate::paint::{
    Art,
    AvatarArt,
    CardArt,
    CardLook,
    CardSize,
    ChipArt,
    ChipColor,
    Glow,
};

pub struct State {
    pub settings: Settings,
    pub hand_number: u32,
    pub table: TableView,
    pub raise_to: u32,
    pub paused: bool,
    // Share of the player's thinking time left, when it is limited.
    pub turn_share: Option<f32>,
    pub deal_in: Duration,
    // The player's time is nearly out.
    pub turn_low: bool,
    // A free fold was asked once and waits for confirmation.
    pub fold_armed: bool,
    // Time spent on the current decision, for the acting seat's ring.
    pub elapsed: Duration,
    // A table with friends: the host deals, and the game does not pause.
    pub online: bool,
}

// Places around the felt, clockwise from the bottom (the validated design).
const PLACES: [(f32, f32); 6] = [
    (720.0, 640.0),
    (310.0, 500.0),
    (310.0, 180.0),
    (720.0, 76.0),
    (1130.0, 180.0),
    (1130.0, 500.0),
];
const BET_SPOTS: [(f32, f32); 6] = [
    (590.0, 545.0),
    (480.0, 440.0),
    (470.0, 290.0),
    (560.0, 222.0),
    (970.0, 290.0),
    (960.0, 440.0),
];
const MARKER_SPOTS: [(f32, f32); 6] = [
    (615.0, 617.0),
    (453.0, 529.0),
    (515.0, 222.0),
    (880.0, 222.0),
    (925.0, 222.0),
    (1019.0, 489.0),
];
const CENTER: (f32, f32) = (720.0, 368.0);
const POT: (f32, f32) = (720.0, 256.0);
const RING_PERIOD_SECONDS: f32 = 1.2;
// The upright back stretched to a board card, 46 x 64 to 76 x 106.
const BOARD_BACK_SCALE: (f32, f32) = (76.0 / 46.0, 106.0 / 64.0);
// The player's cards, right of their avatar: the centre of each card from the
// seat's centre, and how far above it they sit.
const HERO_CARD_OFFSETS: [f32; 2] = [158.0, 226.0];
const HERO_CARD_RISE: f32 = -40.0;
const DOCK_X: f32 = 190.0;
const DOCK_Y: f32 = 786.0;
const DOCK_WIDTH: f32 = 1060.0;
const DOCK_HEIGHT: f32 = 150.0;
const BET_CHIP: ChipArt = ChipArt {
    color: ChipColor::Red,
    layers: 3,
    small: false,
    value: Some(5),
};
const POT_CHIPS: [ChipColor; 3] = [ChipColor::Black, ChipColor::Red, ChipColor::Green];

fn spot(
    spots: &[(f32, f32); 6],
    place: Place,
) -> (f32, f32) {
    spots.get(place.0).copied().unwrap_or(CENTER)
}

// The chip stacks the table shows, for painting them in advance.
pub fn chip_keys() -> Vec<ChipArt> {
    std::iter::once(BET_CHIP)
        .chain(POT_CHIPS.map(pot_chip))
        .collect()
}

fn pot_chip(color: ChipColor) -> ChipArt {
    ChipArt {
        color,
        layers: 2,
        small: true,
        value: None,
    }
}

pub fn view(
    art: &Art,
    state: &State,
    motion: &Motion,
    now: Instant,
) -> Element<'static, Message> {
    let table = &presented(&state.table, motion, now);
    let running = motion.is_running(now);
    let mut layers = Layers::new()
        .sprite_corner(&art.table, (0.0, 0.0))
        .at(32.0, 26.0, top_bar(state))
        .at(1440.0 - 32.0 - 114.0, 26.0, menu_button());

    // Known from the result before it is shown, for the chips to travel to.
    let winners: Vec<Place> = state
        .table
        .seats
        .iter()
        .filter(|seat| seat.winner)
        .map(|seat| seat.place)
        .collect();
    layers = pot(layers, art, table, &winners, motion, now);
    layers = board(layers, art, table, motion, now);
    layers = bets(layers, art, table, motion, now);
    layers = markers(layers, art, table);
    let context = SeatContext {
        dealer: dealer_spot(table),
        ring: RingLook {
            share: state.turn_share,
            low: state.turn_low,
            elapsed: state.elapsed,
        },
    };
    for seat in &table.seats {
        layers = seat_view(
            layers,
            art,
            seat,
            table.best.as_deref(),
            context,
            motion,
            now,
        );
    }
    let dock = if running {
        moving_dock(table, motion)
    } else {
        dock(state)
    };
    layers = layers
        .sprite_corner(&art.dock, (DOCK_X, DOCK_Y))
        .at(DOCK_X, DOCK_Y, dock);
    if state.paused {
        layers = pause(layers, state.online);
    }
    layers.into_element()
}

// What the table shows at `now`: the stacks and the pot count up or down as
// the chips travel, and the result, the winning five and the hand names wait
// until the cards they depend on are turned.
fn presented(
    table: &TableView,
    motion: &Motion,
    now: Instant,
) -> TableView {
    let settled = motion.settled(now);
    let board_done = motion.board_done(now);
    let running = motion.is_running(now);
    let mut shown = table.clone();
    if !settled {
        shown.best = None;
    }
    shown.pot = motion.pot(table.pot, now);
    for seat in &mut shown.seats {
        let place = seat.place;
        seat.stack = motion.stack(place, seat.stack, now);
        let revealed = motion.done(Target::Reveal(place), now);
        let dealt = motion.done(
            Target::Deal {
                place,
                card: 1,
            },
            now,
        );
        if !settled {
            seat.winner = false;
            if seat.badge == Some(Badge::Wins) {
                seat.badge = (!place.is_hero() && seat.cards.is_some()).then_some(Badge::Shows);
            }
        }
        if !revealed && seat.badge == Some(Badge::Shows) {
            seat.badge = None;
        }
        if !(board_done && revealed && dealt) {
            seat.hand_name = None;
        }
        if running {
            seat.acting = false;
        }
    }
    shown
}

fn dealer_spot(table: &TableView) -> (f32, f32) {
    table
        .dealer()
        .map_or(CENTER, |place| spot(&MARKER_SPOTS, place))
}

// While the table moves the player cannot act yet: the dock says what is
// happening.
fn moving_dock(
    table: &TableView,
    motion: &Motion,
) -> Element<'static, Message> {
    let (headline, summary) = if motion.dealing() {
        (wording::DEALING.to_owned(), String::new())
    } else {
        match table.dock.kind {
            DockKind::Waiting => (table.dock.headline.clone(), table.dock.summary.clone()),
            DockKind::Turn {
                ..
            } => (wording::YOUR_TURN.to_owned(), String::new()),
            DockKind::Showdown {
                ..
            }
            | DockKind::Over {
                ..
            } => (wording::SHOWDOWN.to_owned(), String::new()),
        }
    };
    container(headline_view(&headline, &summary))
        .width(DOCK_WIDTH)
        .height(DOCK_HEIGHT)
        .padding([0.0, 28.0])
        .align_y(Alignment::Center)
        .into()
}

fn top_bar(state: &State) -> Element<'static, Message> {
    let settings = state.settings;
    column![
        ui::title(wording::TITLE, 30.0),
        ui::styled(
            wording::table_subtitle(
                settings.small_blind(),
                settings.big_blind,
                state.hand_number,
                settings.hand_limit
            ),
            15.0,
            style::MEDIUM,
            style::IVORY,
        ),
    ]
    .spacing(2)
    .into()
}

// Opens the menu, as Escape does; leaving the game is in the menu.
fn menu_button() -> Element<'static, Message> {
    ui::action(Tone::Dark, Size::Small, wording::MENU, None, Message::Pause)
        .width(114)
        .into()
}

fn pot(
    layers: Layers,
    art: &Art,
    table: &TableView,
    winners: &[Place],
    motion: &Motion,
    now: Instant,
) -> Layers {
    let width = 300.0;
    let left = POT.0 - width / 2.0;
    let content = row![
        Space::new().width(118),
        ui::label(&table.pot_label),
        ui::styled(
            wording::chips(table.pot),
            28.0,
            style::SEMIBOLD,
            style::WHITE
        ),
    ]
    .spacing(14)
    .align_y(Alignment::Center);
    let mut layers = layers.at(
        left,
        POT.1 - 27.0,
        container(content)
            .width(width)
            .height(54)
            .align_y(Alignment::Center)
            .style(style::pill(27.0)),
    );
    // Once won, the chips travel to the winners and are gone.
    let payout = motion.progress(Target::Payout, now);
    if payout.is_some_and(|share| share >= 1.0) {
        return layers;
    }
    let winners: Vec<(f32, f32)> = winners.iter().map(|place| spot(&PLACES, *place)).collect();
    for (index, color) in (0_u8..).zip(POT_CHIPS) {
        if let Some(chip) = art.chip(pot_chip(color)) {
            let x = left + 14.0 + f32::from(index) * 34.0;
            let corner = (x, POT.1 + 12.0 - (chip.height - 2.0 * chip.margin));
            let (corner, opacity) = match (
                payout,
                winners.get(usize::from(index).checked_rem(winners.len()).unwrap_or(0)),
            ) {
                (Some(share), Some(winner)) => (
                    (
                        lerp(corner.0, corner.0 + winner.0 - POT.0, share),
                        lerp(corner.1, corner.1 + winner.1 - POT.1, share),
                    ),
                    1.0 - share * share * share,
                ),
                _ => (corner, 1.0),
            };
            layers = layers.sprite_corner_faded(chip, corner, opacity);
        }
    }
    layers
}

fn board(
    mut layers: Layers,
    art: &Art,
    table: &TableView,
    motion: &Motion,
    now: Instant,
) -> Layers {
    let x_at = |index: u8| 510.0 + 38.0 + f32::from(index) * 86.0;
    for index in 0..5_u8 {
        layers = layers.sprite(&art.slot, (x_at(index), CENTER.1), 1.0);
    }
    for (index, card) in (0_u8..).zip(&table.board) {
        let look = look(table.best.as_deref(), *card);
        let lift = if look == CardLook::Best { 8.0 } else { 0.0 };
        let key = CardArt {
            card: *card,
            size: CardSize::Board,
            tilt: 0,
            look,
        };
        let center = (x_at(index), CENTER.1 - lift);
        let turn = motion.progress(Target::Board(usize::from(index)), now);
        let Some(sprite) = art.card(key) else {
            continue;
        };
        layers = match turn {
            Some(share) if share <= 0.0 => layers,
            Some(share) if share < 0.5 => layers.sprite_scaled(
                &art.back,
                center,
                (BOARD_BACK_SCALE.0 * (1.0 - 2.0 * share), BOARD_BACK_SCALE.1),
                1.0,
            ),
            Some(share) if share < 1.0 => {
                layers.sprite_scaled(sprite, center, (2.0 * share - 1.0, 1.0), 1.0)
            }
            _ => layers.sprite(sprite, center, 1.0),
        };
    }
    layers
}

fn look(
    best: Option<&[Card]>,
    card: Card,
) -> CardLook {
    match best {
        None => CardLook::Plain,
        Some(best) if best.contains(&card) => CardLook::Best,
        Some(_) => CardLook::Dimmed,
    }
}

// The bets in front of the seats. Chips just put in slide from the seat;
// when the street closes, the bets are swept into the pot.
fn bets(
    mut layers: Layers,
    art: &Art,
    table: &TableView,
    motion: &Motion,
    now: Instant,
) -> Layers {
    let sweep = motion.progress(Target::Sweep, now);
    if let Some(share) = sweep
        && share < 1.0
    {
        for (place, amount) in motion.street_bets() {
            let pushed = motion.progress(Target::Bet(*place), now).unwrap_or(1.0);
            let offset = if pushed < 1.0 {
                from_seat(*place, pushed)
            } else {
                let (x, y) = spot(&BET_SPOTS, *place);
                ((POT.0 - x) * share, (POT.1 - y) * share)
            };
            layers = bet(
                layers,
                art,
                *place,
                *amount,
                offset,
                pushed >= 1.0 && share <= 0.0,
            );
        }
        return layers;
    }
    for (place, amount) in &table.bets {
        let pushed = motion.progress(Target::Bet(*place), now).unwrap_or(1.0);
        layers = bet(
            layers,
            art,
            *place,
            *amount,
            from_seat(*place, pushed),
            pushed >= 1.0,
        );
    }
    layers
}

// How far chips pushed from the seat at `place` still are from its bet.
fn from_seat(
    place: Place,
    share: f32,
) -> (f32, f32) {
    let (seat_x, seat_y) = spot(&PLACES, place);
    let (x, y) = spot(&BET_SPOTS, place);
    ((seat_x - x) * (1.0 - share), (seat_y - y) * (1.0 - share))
}

fn bet(
    layers: Layers,
    art: &Art,
    place: Place,
    amount: u32,
    chip_offset: (f32, f32),
    labelled: bool,
) -> Layers {
    let (x, y) = spot(&BET_SPOTS, place);
    let label = wording::chips(amount);
    let pill_width = 26.0 + 9.5 * f32::from(u8::try_from(label.len()).unwrap_or(u8::MAX));
    let left = x - (42.0 + 10.0 + pill_width) / 2.0;
    let mut layers = layers;
    if labelled {
        layers = layers.at(
            left + 52.0,
            y - 14.0,
            container(ui::styled(label, 16.0, style::SEMIBOLD, style::WHITE))
                .width(pill_width)
                .height(28)
                .center_x(Length::Fixed(pill_width))
                .center_y(Length::Fixed(28.0))
                .style(style::pill(14.0)),
        );
    }
    if let Some(chip) = art.chip(BET_CHIP) {
        let height = chip.height - 2.0 * chip.margin;
        layers = layers.sprite_corner(
            chip,
            (left + chip_offset.0, y + 17.0 - height + chip_offset.1),
        );
    }
    layers
}

fn markers(
    mut layers: Layers,
    art: &Art,
    table: &TableView,
) -> Layers {
    let mut placed: Vec<Place> = Vec::new();
    for (kind, place, amount) in &table.markers {
        let (x, y) = spot(&MARKER_SPOTS, *place);
        // A second button on the same seat moves towards the middle.
        let already = placed.iter().filter(|other| *other == place).count();
        let step = if x < CENTER.0 { 50.0 } else { -50.0 };
        let x = x + step * f32::from(u8::try_from(already).unwrap_or(0));
        placed.push(*place);
        layers = match kind {
            MarkerKind::Dealer => layers.sprite(&art.dealer, (x, y), 1.0).centered(
                (x, y),
                40.0,
                40.0,
                ui::styled("D", 20.0, style::DISPLAY, style::rgb(0x3a2a16)),
            ),
            MarkerKind::SmallBlind | MarkerKind::BigBlind => {
                let name = if *kind == MarkerKind::SmallBlind {
                    "SB"
                } else {
                    "BB"
                };
                let amount = amount.map(wording::chips).unwrap_or_default();
                layers.sprite(&art.blind, (x, y), 1.0).centered(
                    (x, y),
                    44.0,
                    44.0,
                    column![
                        ui::styled(name, 12.0, style::BOLD, style::BRASS_LIGHT),
                        ui::styled(amount, 12.0, style::SEMIBOLD, style::IVORY),
                    ]
                    .align_x(Alignment::Center),
                )
            }
        };
    }
    layers
}

// What a seat's plate shows: the avatar, the name and the stack, the plate
// lit for the player and the winners.
pub struct Plate {
    pub avatar: AvatarArt,
    pub name: String,
    pub stack: u32,
    pub lit: bool,
}

// The avatar in its ring and the name plate under it, as on the setup
// screen, in the lobby and at the table.
pub fn seat_plate(
    layers: Layers,
    art: &Art,
    plate: Plate,
    place: Place,
    opacity: f32,
) -> Layers {
    let Plate {
        avatar,
        name,
        stack,
        lit,
    } = plate;
    let (x, y) = spot(&PLACES, place);
    let mut layers = layers;
    if let Some(sprite) = art.avatar(avatar) {
        layers = layers.sprite(sprite, (x, y + 1.0), opacity);
    }
    let plate = if lit { &art.plate_lit } else { &art.plate };
    let text_alpha = opacity;
    layers.sprite(plate, (x, y + 82.0), opacity).centered(
        (x, y + 82.0),
        200.0,
        68.0,
        column![
            ui::styled(
                name,
                14.0,
                style::MEDIUM,
                style::alpha(style::IVORY_SOFT, 0.82 * text_alpha)
            ),
            ui::styled(
                wording::chips(stack),
                22.0,
                style::SEMIBOLD,
                style::alpha(style::STACK, text_alpha)
            ),
        ]
        .spacing(2)
        .align_x(Alignment::Center),
    )
}

#[derive(Debug, Clone, Copy)]
struct SeatContext {
    // Where the cards are dealt from.
    dealer: (f32, f32),
    ring: RingLook,
}

// Where a hole card is drawn: on its way from the dealer to `rest` while it
// is dealt, at `rest` once there. None while it is not dealt yet.
fn card_pose(
    rest: (f32, f32),
    place: Place,
    card: usize,
    dealer: (f32, f32),
    motion: &Motion,
    now: Instant,
) -> Option<(f32, f32)> {
    let dealt = motion.progress(
        Target::Deal {
            place,
            card,
        },
        now,
    );
    match dealt {
        Some(share) if share <= 0.0 => None,
        Some(share) => Some((lerp(dealer.0, rest.0, share), lerp(dealer.1, rest.1, share))),
        None => Some(rest),
    }
}

fn seat_view(
    mut layers: Layers,
    art: &Art,
    seat: &SeatView,
    best: Option<&[Card]>,
    context: SeatContext,
    motion: &Motion,
    now: Instant,
) -> Layers {
    let (x, y) = spot(&PLACES, seat.place);
    let (left, top) = (x - 120.0, y - 48.0);
    let hero = seat.place.is_hero();
    let opacity = if seat.folded { 0.6 } else { 1.0 };
    let back_rests = [(136.0, 4.0), (156.0, 10.0)]
        .map(|(offset_x, offset_y)| (left + offset_x + 23.0, top + offset_y + 32.0));
    let upper = y < 300.0;
    let card_top = if upper { -6.0 } else { -36.0 };
    let face_rests = [140.0, 176.0].map(|offset| (left + offset + 36.0, top + card_top + 50.0));
    let reveal = motion.progress(Target::Reveal(seat.place), now);

    match seat.cards {
        Some(cards) if hero => {
            layers = hero_cards(
                layers,
                art,
                (cards, seat.hand_name.clone()),
                best,
                ((x, y), opacity),
                |rest, card| card_pose(rest, seat.place, card, context.dealer, motion, now),
            );
        }
        // A bot's cards turn over: the backs narrow, then the faces widen.
        Some(_) if reveal.is_some_and(|share| share < 0.5) => {
            let share = reveal.unwrap_or(0.0);
            for (back, rest) in art.backs.iter().zip(back_rests) {
                layers = layers.sprite_scaled(back, rest, (1.0 - 2.0 * share, 1.0), 1.0);
            }
        }
        Some(cards) => {
            let width = reveal.map_or(1.0, |share| (2.0 * share - 1.0).clamp(0.0, 1.0));
            for (index, (card, rest)) in cards.iter().zip(face_rests).enumerate() {
                let key = CardArt {
                    card: *card,
                    size: CardSize::Hand,
                    tilt: crate::paint::tilt_of(CardSize::Hand, index),
                    look: look(best, *card),
                };
                if let Some(sprite) = art.card(key) {
                    layers = layers.sprite_scaled(sprite, rest, (width, 1.0), opacity);
                }
            }
            if let Some(name) = seat.hand_name.clone() {
                let (label_x, label_y) = if upper {
                    (120.0, 172.0)
                } else {
                    (194.0, -62.0)
                };
                layers = layers.centered(
                    (left + label_x, top + label_y + 13.0),
                    280.0,
                    28.0,
                    hand_pill(name),
                );
            }
        }
        None if !seat.folded => {
            for (card, (back, rest)) in art.backs.iter().zip(back_rests).enumerate() {
                if let Some(center) = card_pose(rest, seat.place, card, context.dealer, motion, now)
                {
                    layers = layers.sprite(back, center, 1.0);
                }
            }
        }
        // Folding, the cards slide towards the middle and fade out.
        None => {
            if let Some(share) = motion.progress(Target::Fold(seat.place), now)
                && share < 1.0
            {
                for (back, rest) in art.backs.iter().zip(back_rests) {
                    let center = (
                        lerp(rest.0, CENTER.0, share * 0.5),
                        lerp(rest.1, CENTER.1, share * 0.5),
                    );
                    layers = layers.sprite(back, center, 1.0 - share);
                }
            }
        }
    }

    let glow = if seat.winner {
        Glow::Winner
    } else if hero {
        Glow::Hero
    } else {
        Glow::None
    };
    let avatar = AvatarArt {
        persona: seat.persona,
        initial: seat.initial,
        glow,
    };
    layers = seat_plate(
        layers,
        art,
        Plate {
            avatar,
            name: seat.name.clone(),
            stack: seat.stack,
            lit: hero || seat.winner,
        },
        seat.place,
        opacity,
    );
    if seat.acting {
        let look = if hero {
            context.ring
        } else {
            RingLook {
                share: None,
                low: false,
                ..context.ring
            }
        };
        layers = layers.centered((x, y + 1.0), 108.0, 108.0, ring(look));
    }
    if let Some(badge) = seat.badge {
        layers = layers.centered(
            (x, top + 76.0 + 12.0),
            160.0,
            26.0,
            container(ui::styled(
                wording::badge_with(badge, seat.badge_amount).to_uppercase(),
                12.0,
                style::BOLD,
                badge_color(badge),
            ))
            .padding([4.0, 12.0])
            .style(style::badge),
        );
    }
    layers
}

// The player's two cards, large and clear of the avatar, with the name of
// their hand centred under them. `pose` places a card dealt to `rest`.
fn hero_cards(
    mut layers: Layers,
    art: &Art,
    (cards, hand_name): ([Card; 2], Option<String>),
    best: Option<&[Card]>,
    ((x, y), opacity): ((f32, f32), f32),
    pose: impl Fn((f32, f32), usize) -> Option<(f32, f32)>,
) -> Layers {
    for (index, (card, offset)) in cards.iter().zip(HERO_CARD_OFFSETS).enumerate() {
        let key = CardArt {
            card: *card,
            size: CardSize::Hero,
            tilt: crate::paint::tilt_of(CardSize::Hero, index),
            look: look(best, *card),
        };
        if let Some(sprite) = art.card(key)
            && let Some(center) = pose((x + offset, y + HERO_CARD_RISE), index)
        {
            layers = layers.sprite(sprite, center, opacity);
        }
    }
    let Some(name) = hand_name else {
        return layers;
    };
    let middle = (HERO_CARD_OFFSETS[0] + HERO_CARD_OFFSETS[1]) / 2.0;
    layers.centered((x + middle, y + 54.0), 240.0, 28.0, hand_pill(name))
}

fn hand_pill(name: String) -> Element<'static, Message> {
    container(ui::styled(name, 14.0, style::SEMIBOLD, style::BRASS_LIGHT).wrapping(Wrapping::None))
        .padding([4.0, 12.0])
        .style(style::pill(6.0))
        .into()
}

fn badge_color(badge: Badge) -> iced::Color {
    match badge {
        Badge::Bet | Badge::Raise | Badge::Wins => style::BRASS_LIGHT,
        Badge::AllIn => style::ALERT,
        Badge::Call | Badge::Check => style::MINT,
        Badge::Fold => style::alpha(style::IVORY, 0.8),
        Badge::Shows => style::IVORY,
        Badge::Out => style::alpha(style::IVORY, 0.6),
    }
}

// The acting seat's ring: the time left in gold when the turn is timed, red
// and pulsing in its last seconds; a full ring that breathes otherwise, while
// the seat thinks.
#[derive(Debug, Clone, Copy)]
struct RingLook {
    share: Option<f32>,
    low: bool,
    elapsed: Duration,
}

fn ring(look: RingLook) -> Element<'static, Message> {
    let wave = (look.elapsed.as_secs_f32() * std::f32::consts::TAU / RING_PERIOD_SECONDS).cos();
    let color = match (look.share, look.low) {
        (Some(_), true) => style::alpha(style::TIMER_LOW, 0.75 + 0.25 * wave),
        (Some(_), false) => style::GOLD_TIMER,
        (None, _) => style::alpha(style::GOLD_TIMER, 0.7 + 0.3 * wave),
    };
    canvas::Canvas::new(Ring {
        share: look.share.unwrap_or(1.0),
        color,
    })
    .width(108)
    .height(108)
    .into()
}

struct Ring {
    share: f32,
    color: iced::Color,
}

impl canvas::Program<Message> for Ring {
    type State = ();

    fn draw(
        &self,
        _state: &(),
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let center = frame.center();
        let radius = 52.5;
        let track = Path::circle(center, radius);
        frame.stroke(
            &track,
            Stroke::default()
                .with_width(3.5)
                .with_color(style::alpha(iced::Color::WHITE, 0.14)),
        );
        let start = -std::f32::consts::FRAC_PI_2;
        let arc = Path::new(|path| {
            path.arc(canvas::path::Arc {
                center,
                radius,
                start_angle: Radians(start),
                end_angle: Radians(start + std::f32::consts::TAU * self.share.clamp(0.0, 1.0)),
            });
        });
        frame.stroke(
            &arc,
            Stroke::default().with_width(3.5).with_color(self.color),
        );
        vec![frame.into_geometry()]
    }
}

fn dock(state: &State) -> Element<'static, Message> {
    let table = &state.table;
    let content: Element<'static, Message> = match table.dock.kind {
        DockKind::Turn {
            to_call,
            current_bet,
            raise,
        } => turn_dock(state, to_call, current_bet, raise),
        DockKind::Waiting => headline_view(&table.dock.headline, &table.dock.summary),
        DockKind::Showdown {
            can_rebuy,
        } => {
            let seconds = state
                .deal_in
                .as_secs()
                .saturating_add(u64::from(state.deal_in.subsec_millis() > 0));
            let countdown = container(
                column![
                    ui::label(wording::NEXT_HAND),
                    ui::styled(
                        wording::next_hand_in(seconds),
                        20.0,
                        style::BOLD,
                        style::BRASS_LIGHT
                    ),
                ]
                .spacing(2),
            )
            .padding([10.0, 18.0])
            .style(style::well);
            let mut actions = row![
                headline_view(&table.dock.headline, &table.dock.summary),
                countdown
            ]
            .spacing(24)
            .align_y(Alignment::Center);
            if can_rebuy {
                actions = actions.push(ui::action(
                    Tone::Dark,
                    Size::Large,
                    wording::REBUY,
                    None,
                    Message::Rebuy,
                ));
            }
            if !state.online {
                actions = actions.push(
                    ui::action(
                        Tone::Gold,
                        Size::Large,
                        wording::DEAL_NOW,
                        None,
                        Message::DealNow,
                    )
                    .width(170),
                );
            }
            actions.into()
        }
        DockKind::Over {
            can_rebuy,
        } => {
            let mut actions = row![headline_view(&table.dock.headline, &table.dock.summary)]
                .spacing(24)
                .align_y(Alignment::Center);
            if can_rebuy {
                actions = actions.push(
                    ui::action(
                        Tone::Dark,
                        Size::Large,
                        wording::REBUY,
                        None,
                        Message::Rebuy,
                    )
                    .width(170),
                );
            }
            let (caption, message) = if state.online {
                (wording::LEAVE, Message::Leave)
            } else {
                (wording::REPLAY, Message::Replay)
            };
            actions
                .push(ui::action(Tone::Gold, Size::Large, caption, None, message).width(200))
                .into()
        }
    };
    container(content)
        .width(DOCK_WIDTH)
        .height(DOCK_HEIGHT)
        .padding([0.0, 28.0])
        .align_y(Alignment::Center)
        .into()
}

fn headline_view(
    headline: &str,
    summary: &str,
) -> Element<'static, Message> {
    column![
        ui::title(headline.to_owned(), 26.0),
        ui::muted(summary.to_owned())
    ]
    .spacing(8)
    .width(Length::Fill)
    .into()
}

fn turn_dock(
    state: &State,
    to_call: u32,
    current_bet: u32,
    raise: Option<(u32, u32)>,
) -> Element<'static, Message> {
    let can_raise = raise.is_some();
    let (min_raise_to, max_raise_to) = raise.unwrap_or_default();
    let pot = state.table.pot;
    let raise_to = state.raise_to;
    // "Raise to" amount for a share of the pot once the call is in.
    let pot_raise = |share_tenths: u32| {
        let pot_after_call = pot.saturating_add(to_call);
        current_bet
            .saturating_add(pot_after_call.saturating_mul(share_tenths) / 10)
            .clamp(min_raise_to, max_raise_to)
    };
    let presets = [
        (min_raise_to, wording::PRESET_MIN.to_owned()),
        (pot_raise(5), wording::PRESET_HALF_POT.to_owned()),
        (pot_raise(10), wording::PRESET_POT.to_owned()),
        (max_raise_to, wording::ALL_IN.to_owned()),
    ];
    let mut info = column![
        ui::styled(wording::YOUR_TURN, 24.0, style::DISPLAY, style::BRASS_LIGHT),
        ui::styled(
            wording::to_call(to_call, pot),
            15.0,
            style::INTER,
            style::IVORY_SOFT
        ),
    ]
    .spacing(6)
    .width(170);
    if let Some(share) = state.turn_share {
        let bar = container(Space::new().width(Length::FillPortion(1)))
            .width(Length::Fixed(166.0 * share.clamp(0.0, 1.0)))
            .height(6)
            .style(if state.turn_low {
                style::timer_bar_low
            } else {
                style::timer_bar
            });
        info = info.push(container(bar).width(166).height(6).style(style::well));
    }
    let raise: Element<'static, Message> = if can_raise {
        column![
            row![
                ui::choices(&presets, raise_to, Message::RaiseTo),
                container(ui::styled(
                    wording::chips(raise_to),
                    18.0,
                    style::BOLD,
                    style::STACK
                ))
                .width(80)
                .height(42)
                .padding([0.0, 12.0])
                .align_x(Alignment::End)
                .align_y(Alignment::Center)
                .style(style::well),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
            slider(
                min_raise_to..=max_raise_to.max(min_raise_to),
                raise_to,
                Message::RaiseTo
            )
            .step(state.settings.big_blind.max(1))
            .style(style::raise_slider),
        ]
        .spacing(14)
        .width(Length::Fill)
        .into()
    } else {
        Space::new().width(Length::Fill).into()
    };
    let (call_caption, call_detail) = if to_call == 0 {
        (wording::CHECK, None)
    } else {
        (wording::CALL, Some(wording::chips(to_call)))
    };
    let raise_caption = if raise_to >= max_raise_to {
        wording::ALL_IN
    } else if current_bet == 0 {
        wording::BET
    } else {
        wording::RAISE_TO
    };
    row![
        info,
        raise,
        row![
            fold_button(state, to_call),
            ui::action(
                Tone::Felt,
                Size::Large,
                call_caption,
                call_detail,
                Message::Act(Play::CheckOrCall)
            )
            .width(120),
        ]
        .push(can_raise.then(|| {
            ui::action(
                Tone::Gold,
                Size::Large,
                raise_caption,
                Some(wording::chips(raise_to)),
                Message::Act(Play::Raise),
            )
            .width(140)
        }))
        .spacing(10),
    ]
    .spacing(24)
    .align_y(Alignment::Center)
    .into()
}

// Folding is red; when checking is free it is dimmed and asks for a second
// press.
fn fold_button(
    state: &State,
    to_call: u32,
) -> Element<'static, Message> {
    let (tone, caption) = match (to_call, state.fold_armed) {
        (0, false) => (Tone::Dark, wording::FOLD),
        (0, true) => (Tone::Red, wording::FOLD_CONFIRM),
        _ => (Tone::Red, wording::FOLD),
    };
    ui::action(tone, Size::Large, caption, None, Message::Act(Play::Fold))
        .width(132)
        .into()
}

// The pause menu; at a table with friends, only a menu, as the game goes on.
fn pause(
    layers: Layers,
    online: bool,
) -> Layers {
    let (title, detail) = if online {
        (wording::MENU, wording::ONLINE_DETAIL)
    } else {
        (wording::PAUSED, wording::PAUSED_DETAIL)
    };
    layers
        .at(
            0.0,
            0.0,
            container(Space::new())
                .width(1440)
                .height(960)
                .style(style::dim),
        )
        .centered(
            (720.0, 430.0),
            700.0,
            260.0,
            column![
                ui::title(title, 64.0),
                ui::muted(detail),
                Space::new().height(12),
                row![
                    ui::action(
                        Tone::Gold,
                        Size::Medium,
                        wording::RESUME,
                        None,
                        Message::Resume
                    )
                    .width(220),
                    ui::action(
                        Tone::Dark,
                        Size::Medium,
                        wording::LEAVE,
                        None,
                        Message::Leave
                    )
                    .width(220),
                ]
                .spacing(16),
            ]
            .spacing(12)
            .align_x(Alignment::Center),
        )
}
