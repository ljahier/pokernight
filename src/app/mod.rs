// The desktop app: a setup screen, a lobby and the table, drawn on a
// 1440 x 960 stage scaled to the window. The table plays a real game against
// the bots, each deciding away from the interface so the window never
// freezes, or a game with friends, hosted here or joined with a code.

mod lobby;
mod motion;
mod scene;
mod setup;
mod stage;
mod style;
mod table;
mod ui;
mod wording;

use std::cell::Cell;
use std::time::{
    Duration,
    Instant,
};

use iced::{
    Element,
    Size,
    Subscription,
    Task,
    clipboard,
    keyboard,
    task,
    time,
    window,
};
use rand::RngExt;

use self::motion::Motion;
use self::scene::{
    DockKind,
    Settings,
    TableView,
};
use crate::chips::Chips;
use crate::game::{
    Action,
    Blinds,
};
use crate::net::{
    self,
    Link,
    Lobby,
    ToHost,
    ToPlayer,
};
use crate::paint::{
    self,
    Art,
    AvatarArt,
    CardLook,
    CardSize,
    Glow,
    Persona,
};
use crate::play::{
    self,
    Game,
    Phase,
    Snapshot,
    Thought,
};
use crate::room;

pub const STAGE_WIDTH: f32 = 1440.0;
pub const STAGE_HEIGHT: f32 = 960.0;
// The window opens on the whole stage at four fifths of its size, 1152 x 768
// points, and the stage follows the window when it is resized.
const WINDOW: Size = Size::new(STAGE_WIDTH, STAGE_HEIGHT);
const SCALE: f32 = 0.8;
const MIN_SCALE: f32 = 0.4;
// The player's timer turns red for its last seconds.
const TURN_LOW: Duration = Duration::from_secs(5);
// A bot shows it is thinking for at least this long, so its moves can be
// followed.
const THINKING_MIN: Duration = Duration::from_millis(700);
const AUTO_DEAL: Duration = Duration::from_secs(6);

pub fn run() -> iced::Result {
    style::FONTS
        .into_iter()
        .fold(
            iced::application(App::boot, App::update, App::view),
            iced::Application::font,
        )
        .title(wording::TITLE)
        .window(window::Settings {
            size: WINDOW,
            resizable: true,
            icon: icon(),
            ..window::Settings::default()
        })
        .default_font(style::INTER)
        .subscription(App::subscription)
        .scale_factor(App::scale_factor)
        .run()
}

// The window's icon. macOS shows no window icons, so there it has no effect.
fn icon() -> Option<window::Icon> {
    let icon =
        paint::icon()
            .map_err(|error| error.to_string())
            .and_then(|(rgba, width, height)| {
                window::icon::from_rgba(rgba, width, height).map_err(|error| error.to_string())
            });
    match icon {
        Ok(icon) => Some(icon),
        Err(error) => {
            tracing::warn!(message = "The window icon could not be painted.", %error);
            None
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Screen {
    Setup,
    // Waiting with friends for the host to deal.
    Lobby,
    Table,
}

// Who the game is played with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Solo,
    Host,
    Join,
}

// What the setup screen holds besides the settings.
#[derive(Debug, Clone)]
pub struct Form {
    pub mode: Mode,
    pub name: String,
    // The code of the table to join, as pasted.
    pub code: String,
    // What happened to the last attempt to open or join a table.
    pub notice: Option<String>,
}

// A table with friends, hosted here or joined.
struct Online {
    link: Option<Link>,
    // The code to share, when hosting.
    code: Option<String>,
    lobby: Option<Lobby>,
    snapshot: Option<Snapshot>,
    // Numbers the connections, so a late event of one already left is
    // ignored.
    generation: u64,
    // Dropping it closes the connection, and the table when hosting.
    _connection: task::Handle,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Choice {
    Bots(usize),
    BigBlind(u32),
    Stack(u32),
    Hands(Option<u32>),
    Timer(Option<u32>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Play {
    Fold,
    CheckOrCall,
    Raise,
}

// The keys of the table: 1, 2 and 3 for the player's actions, N or Enter to
// deal the next hand.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shortcut {
    Play(Play),
    Deal,
}

#[derive(Debug, Clone)]
pub enum Message {
    // The window's size, from a resize or a check of it.
    Resized(Size),
    Escape,
    Key(Shortcut),
    Tick(Instant),
    // A frame while the table moves.
    Frame(Instant),
    Choose(Choice),
    Start,
    Leave,
    Pause,
    Resume,
    Act(Play),
    RaiseTo(u32),
    // A solved spot, with the number of the request it answers.
    Thought(u64, Thought),
    DealNow,
    Rebuy,
    Replay,
    Mode(Mode),
    Name(String),
    Code(String),
    // Opens or joins a table, as the mode says.
    Open,
    // An event of the connection with that generation.
    Net(u64, net::Event),
    // The host deals the first hand.
    Launch,
    CopyCode,
}

pub struct App {
    art: Option<Art>,
    // How many screen points one stage unit takes.
    scale: f32,
    // The scale iced last read from `scale_factor` and converts window sizes
    // with; it lags behind `scale` while resize events queue up.
    applied_scale: Cell<f32>,
    screen: Screen,
    settings: Settings,
    form: Form,
    game: Option<Game>,
    online: Option<Online>,
    // The generation of the last connection opened.
    connections: u64,
    // The number of the last bot request; answers to older ones are dropped.
    request: u64,
    thinking: bool,
    thought: Option<Thought>,
    raise_to: u32,
    // Folding while checking is free was asked once and waits for a second
    // press.
    fold_armed: bool,
    paused: bool,
    // Time spent on the current decision or result, paused time excluded.
    elapsed: Duration,
    last_tick: Option<Instant>,
    // The table's motion from the last change, and the time it is drawn at.
    motion: Motion,
    now: Instant,
}

impl App {
    fn boot() -> Self {
        let art = Art::build()
            .inspect_err(
                |error| tracing::error!(message = "Painting the materials failed.", %error),
            )
            .ok();
        let mut app = Self {
            art,
            scale: SCALE,
            applied_scale: Cell::new(SCALE),
            screen: Screen::Setup,
            settings: Settings::default(),
            form: Form {
                mode: Mode::Solo,
                name: String::new(),
                code: String::new(),
                notice: None,
            },
            game: None,
            online: None,
            connections: 0,
            request: 0,
            thinking: false,
            thought: None,
            raise_to: 0,
            fold_armed: false,
            paused: false,
            elapsed: Duration::ZERO,
            last_tick: None,
            motion: Motion::default(),
            now: Instant::now(),
        };
        app.prepare_art();
        app
    }

    fn scale_factor(&self) -> f32 {
        self.applied_scale.set(self.scale);
        self.scale
    }

    // iced reports the size in stage units at the scale it applies; back in
    // screen points it gives the scale that fits the stage into the window.
    // While the window is dragged, iced can apply a new scale between
    // measuring a size and handing it over, so after every change the size is
    // checked again until the scale holds.
    fn resize(
        &mut self,
        size: Size,
    ) -> Task<Message> {
        let applied = self.applied_scale.get();
        let width = size.width * applied;
        let height = size.height * applied;
        let scale = (width / STAGE_WIDTH)
            .min(height / STAGE_HEIGHT)
            .max(MIN_SCALE);
        if (scale - self.scale).abs() < 0.001 {
            return Task::none();
        }
        self.scale = scale;
        window::latest()
            .and_then(window::size)
            .map(Message::Resized)
    }

    // What the player sees of the table: the game against the bots, or the
    // host's last snapshot.
    fn snapshot(&self) -> Option<Snapshot> {
        match &self.online {
            Some(online) => online.snapshot.clone(),
            None => self.game.as_ref().map(Game::snapshot),
        }
    }

    fn phase(&self) -> Option<Phase> {
        match &self.online {
            Some(online) => online
                .snapshot
                .as_ref()
                .map(|snapshot| snapshot.phase.clone()),
            None => self.game.as_ref().map(Game::phase),
        }
    }

    // The settings of the table being played: the host's with friends.
    fn table_settings(&self) -> Settings {
        self.online
            .as_ref()
            .and_then(|online| {
                let lobby = online.lobby.as_ref()?;
                Some(Settings::of_rules(lobby.rules, lobby.players.len()))
            })
            .unwrap_or(self.settings)
    }

    fn subscription(&self) -> Subscription<Message> {
        // With friends, the menu does not stop the game.
        let clock_runs = self.screen == Screen::Table
            && (!self.paused || self.online.is_some())
            && match self.phase() {
                Some(Phase::HeroToAct(_)) => self.table_settings().turn_seconds.is_some(),
                Some(Phase::OpponentToAct(_) | Phase::HandOver) => true,
                Some(Phase::Over(_)) | None => false,
            };
        let always = Subscription::batch([
            window::resize_events().map(|(_, size)| Message::Resized(size)),
            keyboard::listen().filter_map(|event| {
                let keyboard::Event::KeyPressed {
                    key,
                    modifiers,
                    ..
                } = event
                else {
                    return None;
                };
                if modifiers.command() || modifiers.control() || modifiers.alt() {
                    return None;
                }
                match key.as_ref() {
                    keyboard::Key::Named(keyboard::key::Named::Escape) => Some(Message::Escape),
                    keyboard::Key::Named(keyboard::key::Named::Enter) => {
                        Some(Message::Key(Shortcut::Deal))
                    }
                    keyboard::Key::Character("1") => Some(Message::Key(Shortcut::Play(Play::Fold))),
                    keyboard::Key::Character("2") => {
                        Some(Message::Key(Shortcut::Play(Play::CheckOrCall)))
                    }
                    keyboard::Key::Character("3") => {
                        Some(Message::Key(Shortcut::Play(Play::Raise)))
                    }
                    keyboard::Key::Character("n" | "N") => Some(Message::Key(Shortcut::Deal)),
                    _ => None,
                }
            }),
        ]);
        let clock = clock_runs.then(|| time::every(Duration::from_millis(100)).map(Message::Tick));
        let frames = (self.screen == Screen::Table && self.motion.is_running(self.now))
            .then(|| window::frames().map(Message::Frame));
        Subscription::batch(std::iter::once(always).chain(clock).chain(frames))
    }

    fn update(
        &mut self,
        message: Message,
    ) -> Task<Message> {
        let mut tasks = Vec::new();
        // Shortcuts work at the table only, and not while it is paused.
        let message = match message {
            Message::Key(_) if self.screen != Screen::Table || self.paused => return Task::none(),
            Message::Key(Shortcut::Play(play)) => Message::Act(play),
            Message::Key(Shortcut::Deal) => Message::DealNow,
            other => other,
        };
        let changes_table = matches!(
            message,
            Message::Tick(_)
                | Message::Act(_)
                | Message::DealNow
                | Message::Rebuy
                | Message::Start
                | Message::Replay
                | Message::Net(..)
        );
        let before = changes_table.then(|| self.table_view()).flatten();
        match message {
            Message::Resized(size) => tasks.push(self.resize(size)),
            Message::Tick(now) => self.tick(now),
            Message::Frame(now) => self.now = now,
            Message::Choose(choice) => self.choose(choice),
            Message::Start | Message::Replay if self.online.is_none() => self.start(),
            Message::Start | Message::Replay => {}
            Message::Leave => self.leave(),
            Message::Escape if self.screen == Screen::Table => {
                self.paused = !self.paused;
                self.last_tick = None;
            }
            Message::Escape | Message::Key(_) => {}
            Message::Pause => self.paused = true,
            Message::Resume => {
                self.paused = false;
                self.last_tick = None;
            }
            Message::Act(play) => self.hero_plays(play),
            Message::RaiseTo(amount) => self.raise_to = amount,
            Message::Thought(request, thought) => {
                if request == self.request && self.thinking {
                    self.thinking = false;
                    self.thought = Some(thought);
                }
            }
            Message::DealNow
                if self.online.is_none() && !self.motion.is_running(Instant::now()) =>
            {
                self.next_hand();
            }
            Message::DealNow => {}
            Message::Rebuy if self.online.is_some() => self.send(ToHost::Rebuy),
            Message::Rebuy => {
                if let Some(game) = self.game.as_mut()
                    && let Err(error) = game.rebuy()
                {
                    tracing::warn!(message = "The rebuy was refused.", %error);
                }
                if matches!(self.phase(), Some(Phase::Over(_))) {
                    self.next_hand();
                }
            }
            Message::Mode(mode) => {
                self.form.mode = mode;
                self.form.notice = None;
            }
            Message::Name(name) => self.form.name = name,
            Message::Code(code) => self.form.code = code,
            Message::Open => tasks.push(self.open()),
            Message::Net(generation, event) => self.hear(generation, event),
            Message::Launch => self.send(ToHost::Start),
            Message::CopyCode => {
                if let Some(code) = self.online.as_ref().and_then(|online| online.code.clone()) {
                    tasks.push(clipboard::write(code));
                }
            }
        }
        if changes_table {
            self.stage(before);
        }
        self.prepare_art();
        tasks.push(self.ask_bot());
        Task::batch(tasks)
    }

    fn table_view(&self) -> Option<TableView> { self.snapshot().as_ref().map(scene::table_view) }

    // Back to the setup screen; at a table with friends, the connection
    // closes, and with it the table when hosting.
    fn leave(&mut self) {
        self.motion = Motion::default();
        self.screen = Screen::Setup;
        self.game = None;
        self.online = None;
        self.paused = false;
        self.forget_request();
    }

    fn send(
        &self,
        message: ToHost,
    ) {
        if let Some(link) = self.online.as_ref().and_then(|online| online.link.as_ref()) {
            link.send(message);
        }
    }

    // Opens a table, or joins the one whose code was pasted.
    fn open(&mut self) -> Task<Message> {
        if self.online.is_some() {
            return Task::none();
        }
        let Some(name) = room::player_name(&self.form.name) else {
            self.form.notice = Some(wording::INVALID_NAME.to_owned());
            return Task::none();
        };
        let code = self.form.code.trim().to_owned();
        let generation = self.connections.wrapping_add(1);
        let message = move |event| Message::Net(generation, event);
        let (connection, notice) = match self.form.mode {
            Mode::Solo => return Task::none(),
            Mode::Host => (
                Task::run(net::host(self.settings.rules(), name), message),
                wording::OPENING,
            ),
            Mode::Join if code.is_empty() => {
                self.form.notice = Some(wording::MISSING_CODE.to_owned());
                return Task::none();
            }
            Mode::Join => (
                Task::run(net::join(code, name), message),
                wording::CONNECTING,
            ),
        };
        let (connection, handle) = connection.abortable();
        self.connections = generation;
        self.game = None;
        self.online = Some(Online {
            link: None,
            code: None,
            lobby: None,
            snapshot: None,
            generation,
            _connection: handle.abort_on_drop(),
        });
        self.form.notice = Some(notice.to_owned());
        connection
    }

    // What the table with friends says.
    fn hear(
        &mut self,
        generation: u64,
        event: net::Event,
    ) {
        let Some(online) = self
            .online
            .as_mut()
            .filter(|online| online.generation == generation)
        else {
            return;
        };
        match event {
            net::Event::Ready {
                code,
                link,
            } => {
                online.link = Some(link);
                online.code = code;
            }
            net::Event::Message(ToPlayer::Lobby(lobby)) => {
                online.lobby = Some(lobby);
                self.form.notice = None;
                self.screen = Screen::Lobby;
            }
            net::Event::Message(ToPlayer::Table(snapshot)) => {
                let decision = |snapshot: &Snapshot| {
                    (
                        snapshot.hand_number,
                        snapshot.to_act,
                        snapshot.board.len(),
                        snapshot.last_action,
                        snapshot.hand_over(),
                    )
                };
                let new_decision = online
                    .snapshot
                    .as_ref()
                    .is_none_or(|last| decision(last) != decision(&snapshot));
                let elapsed = snapshot.elapsed;
                online.snapshot = Some(*snapshot);
                if self.screen != Screen::Table {
                    self.screen = Screen::Table;
                    self.paused = false;
                }
                if new_decision {
                    self.decision_starts();
                }
                self.elapsed = elapsed;
            }
            net::Event::Message(ToPlayer::Refused(refusal)) => {
                self.leave();
                self.form.notice = Some(wording::refusal(refusal).to_owned());
            }
            net::Event::Closed(closing) => {
                self.leave();
                self.form.notice = Some(wording::closing(closing).to_owned());
            }
        }
    }

    // Starts the motion from what the table showed `before` to what it shows
    // now, if anything changed.
    fn stage(
        &mut self,
        before: Option<TableView>,
    ) {
        let Some(after) = self.table_view() else {
            return;
        };
        if before.as_ref() == Some(&after) {
            return;
        }
        let now = Instant::now();
        self.now = now;
        self.motion = Motion::between(before.as_ref(), &after, now);
    }

    fn choose(
        &mut self,
        choice: Choice,
    ) {
        let settings = &mut self.settings;
        match choice {
            Choice::Bots(count) => settings.bot_count = count,
            Choice::BigBlind(big_blind) => settings.big_blind = big_blind,
            Choice::Stack(big_blinds) => settings.stack_big_blinds = big_blinds,
            Choice::Hands(limit) => settings.hand_limit = limit,
            Choice::Timer(seconds) => settings.turn_seconds = seconds,
        }
    }

    fn start(&mut self) {
        let settings = self.settings;
        let config = Blinds::build(
            Chips::new(u64::from(settings.small_blind())),
            Chips::new(u64::from(settings.big_blind)),
        )
        .map(|blinds| play::Config {
            bot_count: settings.bot_count,
            blinds,
            stack: Chips::new(u64::from(settings.stack())),
            hand_limit: settings.hand_limit,
        });
        let game = config
            .map_err(play::Error::from)
            .and_then(|config| Game::start(config, rand::rng().random()));
        match game {
            Ok(game) => {
                self.online = None;
                self.game = Some(game);
                self.screen = Screen::Table;
                self.paused = false;
                self.forget_request();
                self.decision_starts();
            }
            Err(error) => tracing::error!(message = "The game could not start.", %error),
        }
    }

    // Drops any bot decision in flight, so a late answer is ignored.
    fn forget_request(&mut self) {
        self.request = self.request.wrapping_add(1);
        self.thinking = false;
        self.thought = None;
    }

    // A new decision or result is on the table: its clock starts over.
    fn decision_starts(&mut self) {
        self.elapsed = Duration::ZERO;
        self.fold_armed = false;
        self.last_tick = None;
        if let Some(snapshot) = self.snapshot()
            && let Phase::HeroToAct(legal) = snapshot.phase
            && let Some(range) = legal.raise
        {
            let pot = snapshot.pot;
            let current_bet = snapshot.current_bet;
            // Start from a raise to three times the bet, or half the pot.
            let start = if current_bet.is_zero() {
                Chips::new(pot.amount() / 2)
            } else {
                Chips::new(current_bet.amount().saturating_mul(3))
            };
            let raise_to = start.clamp(range.min_to, range.max_to.max(range.min_to));
            self.raise_to = u32::try_from(raise_to.amount()).unwrap_or(u32::MAX);
        }
    }

    fn hero_plays(
        &mut self,
        play: Play,
    ) {
        let Some(Phase::HeroToAct(legal)) = self.phase() else {
            return;
        };
        if self.motion.is_running(Instant::now()) {
            return;
        }
        if play == Play::Fold && legal.can_check() && !self.fold_armed {
            self.fold_armed = true;
            return;
        }
        let action = match play {
            Play::Fold => Action::Fold,
            Play::CheckOrCall if legal.can_check() => Action::Check,
            Play::CheckOrCall => Action::Call,
            Play::Raise => match legal.raise {
                Some(range) => Action::Raise {
                    to: Chips::new(u64::from(self.raise_to)).clamp(range.min_to, range.max_to),
                },
                None => return,
            },
        };
        self.hero_acts(action);
    }

    fn hero_acts(
        &mut self,
        action: Action,
    ) {
        // With friends, the host plays the action and sends the table back.
        if self.online.is_some() {
            self.fold_armed = false;
            self.send(ToHost::Act(action));
            return;
        }
        // The reading of the player's spot, if it is ready in time.
        let reading = self.thought.take();
        self.forget_request();
        if let Some(game) = self.game.as_mut()
            && let Err(error) = game.act(action, reading)
        {
            tracing::warn!(message = "The action was refused.", %error);
        }
        self.decision_starts();
    }

    // Has the spot of the seat to act solved, once: the bot's move, or the
    // reading of the player's.
    fn ask_bot(&mut self) -> Task<Message> {
        if self.thinking || self.thought.is_some() {
            return Task::none();
        }
        let Some(request) = self.game.as_mut().and_then(Game::request) else {
            return Task::none();
        };
        self.request = self.request.wrapping_add(1);
        self.thinking = true;
        let number = self.request;
        Task::perform(async move { play::think(request) }, move |thought| {
            Message::Thought(number, thought)
        })
    }

    fn tick(
        &mut self,
        now: Instant,
    ) {
        let step = self
            .last_tick
            .map_or(Duration::ZERO, |last| now.saturating_duration_since(last));
        self.last_tick = Some(now);
        self.now = now;
        // With friends, the host keeps the time; it runs here for the display.
        if self.online.is_some() {
            self.elapsed = self.elapsed.saturating_add(step);
            return;
        }
        // The clock of a decision or result starts once the table is still.
        if self.motion.is_running(now) {
            return;
        }
        self.elapsed = self.elapsed.saturating_add(step);
        match self.phase() {
            // Out of time, the player checks when free to, or folds.
            Some(Phase::HeroToAct(legal))
                if self.turn_left().is_some_and(|left| left.is_zero()) =>
            {
                self.hero_acts(if legal.can_check() {
                    Action::Check
                } else {
                    Action::Fold
                });
            }
            Some(Phase::OpponentToAct(_)) if self.elapsed >= THINKING_MIN => {
                if let Some(thought) = self.thought.take() {
                    if let Some(game) = self.game.as_mut()
                        && let Err(error) = game.play(thought)
                    {
                        tracing::warn!(message = "The bot's move was refused.", %error);
                    }
                    self.decision_starts();
                }
            }
            Some(Phase::HandOver) if self.elapsed >= AUTO_DEAL => self.next_hand(),
            _ => {}
        }
    }

    fn turn_left(&self) -> Option<Duration> {
        let limit = Duration::from_secs(u64::from(self.table_settings().turn_seconds?));
        Some(limit.saturating_sub(self.elapsed))
    }

    fn next_hand(&mut self) {
        if let Some(game) = self.game.as_mut()
            && let Err(error) = game.next_hand()
        {
            tracing::error!(message = "The next hand could not be dealt.", %error);
        }
        self.forget_request();
        self.decision_starts();
    }

    // Paints the cards on the table, the chips and the avatars before they
    // are shown.
    fn prepare_art(&mut self) {
        let Some(art) = self.art.as_mut() else {
            return;
        };
        let looks = [CardLook::Plain, CardLook::Best, CardLook::Dimmed];
        let snapshot = match &self.online {
            Some(online) => online.snapshot.clone(),
            None => self.game.as_ref().map(Game::snapshot),
        };
        // Each hand is keyed on its own, as a card's tilt depends on its
        // place in the hand.
        let cards: Vec<_> = snapshot
            .as_ref()
            .map(|snapshot| {
                let hands = snapshot
                    .seats
                    .iter()
                    .enumerate()
                    .filter_map(|(index, seat)| {
                        let size = if index == snapshot.viewer.index() {
                            CardSize::Hero
                        } else {
                            CardSize::Hand
                        };
                        seat.hole_cards
                            .map(|cards| paint::card_keys(&cards, size, &looks))
                    });
                hands
                    .flatten()
                    .chain(paint::card_keys(&snapshot.board, CardSize::Board, &looks))
                    .collect()
            })
            .unwrap_or_default();
        let chips = table::chip_keys();
        // The bots, and the players of a table with friends.
        let bots = std::iter::once(Persona::Hero)
            .chain(Persona::BOTS)
            .map(|persona| (persona, persona.initial()));
        let friends: Vec<(Persona, char)> = match &self.online {
            Some(online) => {
                let lobby = online
                    .lobby
                    .as_ref()
                    .map(scene::lobby_looks)
                    .unwrap_or_default();
                let seated = online
                    .snapshot
                    .as_ref()
                    .map(|snapshot| {
                        (0..snapshot.seats.len())
                            .map(|seat| scene::seat_look(snapshot, crate::game::SeatId::new(seat)))
                            .collect::<Vec<_>>()
                    })
                    .unwrap_or_default();
                lobby
                    .into_iter()
                    .chain(seated)
                    .map(|look| (look.persona, look.initial))
                    .collect()
            }
            None => Vec::new(),
        };
        let avatars = bots.chain(friends).flat_map(|(persona, initial)| {
            [Glow::None, Glow::Hero, Glow::Winner].map(|glow| AvatarArt {
                persona,
                initial,
                glow,
            })
        });
        if let Err(error) = art.prepare(cards, chips, avatars) {
            tracing::warn!(message = "Painting failed.", %error);
        }
    }

    fn view(&self) -> Element<'_, Message> {
        let Some(art) = self.art.as_ref() else {
            return iced::widget::text(wording::ART_FAILED).into();
        };
        let lobby = self
            .online
            .as_ref()
            .and_then(|online| online.lobby.as_ref());
        let content = match (self.screen, self.snapshot(), lobby) {
            (Screen::Table, Some(snapshot), _) => {
                let settings = self.table_settings();
                let view = scene::table_view(&snapshot);
                let hero_turn = matches!(view.dock.kind, DockKind::Turn { .. });
                table::view(
                    art,
                    &table::State {
                        settings,
                        hand_number: snapshot.hand_number,
                        table: view,
                        raise_to: self.raise_to,
                        paused: self.paused,
                        turn_share: self
                            .turn_left()
                            .zip(settings.turn_seconds)
                            .filter(|_| hero_turn)
                            .map(|(left, total)| {
                                left.as_secs_f32()
                                    / f32::from(u16::try_from(total).unwrap_or(u16::MAX)).max(1.0)
                            }),
                        deal_in: AUTO_DEAL.saturating_sub(self.elapsed),
                        turn_low: hero_turn && self.turn_left().is_some_and(|left| left < TURN_LOW),
                        fold_armed: self.fold_armed,
                        elapsed: self.elapsed,
                        online: self.online.is_some(),
                    },
                    &self.motion,
                    self.now,
                )
            }
            (Screen::Lobby, _, Some(lobby)) => lobby::view(
                art,
                lobby,
                self.online
                    .as_ref()
                    .and_then(|online| online.code.as_deref()),
            ),
            _ => setup::view(art, self.settings, &self.form),
        };
        stage::room(art, content)
    }
}
