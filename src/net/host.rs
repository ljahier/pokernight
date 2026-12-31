// The host's side: the lobby, then the room, and a connection per player.
// One task owns them; the connections reach it through a channel, so the
// table is only ever changed in one place.

use std::time::Duration;

use iced::futures::SinkExt;
use iced::futures::channel::mpsc::Sender;
use iroh::endpoint::{
    Incoming,
    presets,
};
use iroh::{
    Endpoint,
    EndpointAddr,
    TransportAddr,
};
use iroh_tickets::Ticket;
use iroh_tickets::endpoint::EndpointTicket;
use rand::RngExt;
use tokio::sync::{
    mpsc,
    oneshot,
};
use tokio::task::JoinSet;

use super::protocol::{
    self,
    ALPN,
    Lobby,
    Refusal,
    ToHost,
    ToPlayer,
};
use super::{
    Closing,
    Event,
    Link,
};
use crate::game::{
    self,
    SeatId,
};
use crate::room::{
    self,
    Room,
    Rules,
};

// The host's own player.
const HOST: u64 = 0;
const TICK: Duration = Duration::from_millis(100);
// How long the host waits for a relay before giving out its code anyway.
const ONLINE_WAIT: Duration = Duration::from_secs(10);
// How long a new connection has to say who it is.
const JOIN_WAIT: Duration = Duration::from_secs(10);
const OUTBOX: usize = 16;

pub async fn run(
    rules: Rules,
    name: String,
    mut output: Sender<Event>,
    stop: oneshot::Receiver<()>,
) {
    if let Some(closing) = serve(rules, name, &mut output, stop).await {
        let _ = output.send(Event::Closed(closing)).await;
    }
}

// Hosts until the app lets go of the table; returns why it stopped early.
async fn serve(
    rules: Rules,
    name: String,
    output: &mut Sender<Event>,
    mut stop: oneshot::Receiver<()>,
) -> Option<Closing> {
    let endpoint = match Endpoint::builder(presets::N0)
        .alpns(vec![ALPN.to_vec()])
        .bind()
        .await
    {
        Ok(endpoint) => endpoint,
        Err(error) => {
            tracing::warn!(message = "The table could not be opened.", %error);
            return Some(Closing::OpenFailed);
        }
    };
    // With a relay, the code works from anywhere; without one, it still
    // carries the direct addresses.
    if tokio::time::timeout(ONLINE_WAIT, endpoint.online())
        .await
        .is_err()
    {
        tracing::warn!(message = "No relay answered; the code holds direct addresses only.");
    }
    let code = EndpointTicket::new(shared_addr(endpoint.addr())).encode_string();

    let (inputs, mut incoming) = mpsc::channel::<Input>(64);
    // Every task of the table stops with it.
    let mut tasks = JoinSet::new();
    tasks.spawn(accept(endpoint.clone(), inputs));

    let (link, mut from_host) = mpsc::channel::<ToHost>(OUTBOX);
    let (to_host, mut for_host) = mpsc::channel::<ToPlayer>(OUTBOX);
    let mut host = Host::new(rules, name, to_host);
    let ready = Event::Ready {
        code: Some(code),
        link: Link(link),
    };
    if output.send(ready).await.is_err() {
        return None;
    }
    host.publish();

    let mut ticker = tokio::time::interval(TICK);
    loop {
        let changed = tokio::select! {
            Some(input) = incoming.recv() => host.input(input),
            message = from_host.recv() => match message {
                Some(message) => host.message(HOST, message),
                None => break,
            },
            Some(message) = for_host.recv() => {
                if output.send(Event::Message(message)).await.is_err() {
                    break;
                }
                false
            }
            _ = ticker.tick() => host.tick(TICK),
            _ = &mut stop => break,
        };
        if changed {
            host.publish();
        }
    }
    tasks.abort_all();
    endpoint.close().await;
    None
}

// The address the code gives out: the relay alone when there is one, so the
// code stays short and does not carry the host's IP addresses, which the
// connection finds by itself; every address otherwise.
fn shared_addr(addr: EndpointAddr) -> EndpointAddr {
    let relays: Vec<TransportAddr> = addr
        .addrs
        .iter()
        .filter(|transport| matches!(transport, TransportAddr::Relay(_)))
        .cloned()
        .collect();
    if relays.is_empty() {
        addr
    } else {
        EndpointAddr::from_parts(addr.id, relays)
    }
}

// Accepts connections for as long as the endpoint is open.
async fn accept(
    endpoint: Endpoint,
    inputs: mpsc::Sender<Input>,
) {
    let mut connections = JoinSet::new();
    let mut next = HOST;
    while let Some(incoming) = endpoint.accept().await {
        next = next.saturating_add(1);
        connections.spawn(connect(next, incoming, inputs.clone()));
    }
}

// One player's connection, from their join to their leaving.
async fn connect(
    id: u64,
    incoming: Incoming,
    inputs: mpsc::Sender<Input>,
) {
    let connection = match incoming.await {
        Ok(connection) => connection,
        Err(error) => {
            tracing::info!(message = "A connection failed.", %error);
            return;
        }
    };
    let Ok((mut send, mut recv)) = connection.accept_bi().await else {
        return;
    };
    let joined = tokio::time::timeout(JOIN_WAIT, protocol::read::<_, ToHost>(&mut recv)).await;
    let Ok(Ok(Some(ToHost::Join {
        name,
    }))) = joined
    else {
        connection.close(1_u32.into(), b"expected a join");
        return;
    };
    let (outbox, mut messages) = mpsc::channel::<ToPlayer>(OUTBOX);
    let (reply, answer) = oneshot::channel();
    let join = Input::Joined {
        id,
        name,
        outbox,
        reply,
    };
    if inputs.send(join).await.is_err() {
        return;
    }
    if let Ok(Err(refusal)) | Err(refusal) = answer.await.map_err(|_| Refusal::Full) {
        let _ = protocol::write(&mut send, &ToPlayer::Refused(refusal)).await;
        let _ = send.finish();
        let _ = tokio::time::timeout(JOIN_WAIT, connection.closed()).await;
        return;
    }

    let writer = async {
        while let Some(message) = messages.recv().await {
            protocol::write(&mut send, &message).await?;
        }
        Ok::<_, protocol::Error>(())
    };
    let reader = async {
        while let Some(message) = protocol::read::<_, ToHost>(&mut recv).await? {
            if inputs.send(Input::Message(id, message)).await.is_err() {
                break;
            }
        }
        Ok::<_, protocol::Error>(())
    };
    let ended = tokio::select! {
        ended = writer => ended,
        ended = reader => ended,
    };
    if let Err(error) = ended {
        tracing::info!(message = "A player's connection ended.", %error);
    }
    let _ = inputs.send(Input::Left(id)).await;
    connection.close(0_u32.into(), b"bye");
}

#[derive(Debug)]
enum Input {
    Joined {
        id: u64,
        name: String,
        outbox: mpsc::Sender<ToPlayer>,
        reply: oneshot::Sender<Result<(), Refusal>>,
    },
    Message(u64, ToHost),
    Left(u64),
}

#[derive(Debug)]
struct Player {
    id: u64,
    name: String,
    // None once they left; the seat stays theirs if they come back.
    outbox: Option<mpsc::Sender<ToPlayer>>,
}

// The table as the host keeps it: who sits where, and the room once dealt.
#[derive(Debug)]
struct Host {
    rules: Rules,
    // In seating order; the host is first.
    players: Vec<Player>,
    room: Option<Room>,
}

impl Host {
    fn new(
        rules: Rules,
        name: String,
        outbox: mpsc::Sender<ToPlayer>,
    ) -> Self {
        Self {
            rules,
            players: vec![Player {
                id: HOST,
                name,
                outbox: Some(outbox),
            }],
            room: None,
        }
    }

    fn seat_of(
        &self,
        id: u64,
    ) -> Option<usize> {
        self.players.iter().position(|player| player.id == id)
    }

    // Handles one input and tells whether the players must be told.
    fn input(
        &mut self,
        input: Input,
    ) -> bool {
        match input {
            Input::Joined {
                id,
                name,
                outbox,
                reply,
            } => {
                let joined = self.join(id, &name, outbox);
                let accepted = joined.is_ok();
                let _ = reply.send(joined);
                accepted
            }
            Input::Message(id, message) => self.message(id, message),
            Input::Left(id) => self.leave(id),
        }
    }

    // Seats a newcomer in the lobby, or gives a player back their seat once
    // the game started.
    fn join(
        &mut self,
        id: u64,
        typed: &str,
        outbox: mpsc::Sender<ToPlayer>,
    ) -> Result<(), Refusal> {
        let name = room::player_name(typed).ok_or(Refusal::InvalidName)?;
        let full = self.players.len() >= game::SEAT_COUNT_MAX;
        let same_name = self
            .players
            .iter_mut()
            .enumerate()
            .find(|(_, player)| player.name.to_lowercase() == name.to_lowercase());
        match (same_name, self.room.as_mut()) {
            (Some((seat, player)), Some(room)) if player.outbox.is_none() => {
                player.id = id;
                player.outbox = Some(outbox);
                room.set_connected(SeatId::new(seat), true);
                Ok(())
            }
            (Some(_), _) => Err(Refusal::NameTaken),
            (None, Some(_)) => Err(Refusal::Started),
            (None, None) if full => Err(Refusal::Full),
            (None, None) => {
                self.players.push(Player {
                    id,
                    name,
                    outbox: Some(outbox),
                });
                Ok(())
            }
        }
    }

    fn leave(
        &mut self,
        id: u64,
    ) -> bool {
        let Some(seat) = self.seat_of(id) else {
            return false;
        };
        match self.room.as_mut() {
            // In the lobby, the seat is freed.
            None => {
                self.players.remove(seat);
            }
            Some(room) => {
                room.set_connected(SeatId::new(seat), false);
                if let Some(player) = self.players.get_mut(seat) {
                    player.outbox = None;
                }
            }
        }
        true
    }

    fn message(
        &mut self,
        id: u64,
        message: ToHost,
    ) -> bool {
        let Some(seat) = self.seat_of(id) else {
            return false;
        };
        let seat = SeatId::new(seat);
        let result = match message {
            ToHost::Start if id == HOST && self.room.is_none() => self.start(),
            ToHost::Act(action) => match self.room.as_mut() {
                Some(room) => room.act(seat, action),
                None => return false,
            },
            ToHost::Rebuy => match self.room.as_mut() {
                Some(room) => room.rebuy(seat),
                None => return false,
            },
            ToHost::Join {
                ..
            }
            | ToHost::Start => return false,
        };
        match result {
            Ok(()) => true,
            Err(error) => {
                tracing::info!(message = "A player's message was refused.", %error, %seat);
                false
            }
        }
    }

    fn start(&mut self) -> Result<(), room::Error> {
        let names = self
            .players
            .iter()
            .map(|player| player.name.clone())
            .collect();
        self.room = Some(Room::start(self.rules, names, rand::rng().random())?);
        Ok(())
    }

    fn tick(
        &mut self,
        step: Duration,
    ) -> bool {
        let Some(room) = self.room.as_mut() else {
            return false;
        };
        room.advance(step).unwrap_or_else(|error| {
            tracing::error!(message = "The table could not go on.", %error);
            false
        })
    }

    // Sends every player still here the lobby, or the snapshot of their seat.
    fn publish(&self) {
        let names: Vec<String> = self
            .players
            .iter()
            .map(|player| player.name.clone())
            .collect();
        for (seat, player) in self.players.iter().enumerate() {
            let Some(outbox) = &player.outbox else {
                continue;
            };
            let message = match &self.room {
                None => ToPlayer::Lobby(Lobby {
                    rules: self.rules,
                    players: names.clone(),
                    you: seat,
                }),
                Some(room) => ToPlayer::Table(Box::new(room.snapshot(SeatId::new(seat)))),
            };
            // A player too far behind misses a snapshot; the next one
            // carries the whole table again.
            if let Err(error) = outbox.try_send(message) {
                tracing::info!(message = "A player missed an update.", %error, seat);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use tokio::sync::mpsc;

    use super::{
        HOST,
        Host,
        Refusal,
        ToHost,
        ToPlayer,
    };
    use crate::game::{
        Action,
        SeatId,
    };
    use crate::room::Rules;

    fn rules() -> Rules {
        Rules {
            big_blind: 10,
            stack_big_blinds: 100,
            hand_limit: None,
            turn_seconds: Some(30),
        }
    }

    fn outbox() -> (mpsc::Sender<ToPlayer>, mpsc::Receiver<ToPlayer>) { mpsc::channel(16) }

    fn host() -> (Host, mpsc::Receiver<ToPlayer>) {
        let (sender, receiver) = outbox();
        (Host::new(rules(), "Ada".to_owned(), sender), receiver)
    }

    fn latest(receiver: &mut mpsc::Receiver<ToPlayer>) -> Option<ToPlayer> {
        let mut last = None;
        while let Ok(message) = receiver.try_recv() {
            last = Some(message);
        }
        last
    }

    #[test]
    fn players_join_the_lobby_in_order_until_it_is_full() {
        let (mut host, _own) = host();
        for id in 1..6 {
            assert_eq!(host.join(id, &format!("P{id}"), outbox().0), Ok(()));
        }
        assert_eq!(host.join(6, "Late", outbox().0), Err(Refusal::Full));
        assert_eq!(host.players.len(), 6);
    }

    #[test]
    fn a_name_is_taken_once_whatever_its_case() {
        let (mut host, _own) = host();
        assert_eq!(host.join(1, "ada", outbox().0), Err(Refusal::NameTaken));
        assert_eq!(host.join(2, " ", outbox().0), Err(Refusal::InvalidName));
    }

    #[test]
    fn leaving_the_lobby_frees_the_seat() {
        let (mut host, mut own) = host();
        host.join(1, "Basile", outbox().0).expect("joins");
        host.join(2, "Chloe", outbox().0).expect("joins");
        assert!(host.leave(1));
        host.publish();
        let Some(ToPlayer::Lobby(lobby)) = latest(&mut own) else {
            panic!("the host sees the lobby");
        };
        assert_eq!(lobby.players, vec!["Ada".to_owned(), "Chloe".to_owned()]);
        assert_eq!(lobby.you, 0);
    }

    #[test]
    fn only_the_host_starts_the_game() {
        let (mut host, _own) = host();
        host.join(1, "Basile", outbox().0).expect("joins");
        assert!(!host.message(1, ToHost::Start));
        assert!(host.room.is_none());
        assert!(host.message(HOST, ToHost::Start));
        assert!(host.room.is_some());
        // A newcomer cannot sit once the cards are out.
        assert_eq!(host.join(2, "Chloe", outbox().0), Err(Refusal::Started));
    }

    #[test]
    fn each_player_receives_their_own_seat() {
        let (mut host, mut own) = host();
        let (sender, mut guest) = outbox();
        host.join(1, "Basile", sender).expect("joins");
        host.message(HOST, ToHost::Start);
        host.publish();
        for (receiver, seat) in [(&mut own, 0), (&mut guest, 1)] {
            let Some(ToPlayer::Table(snapshot)) = latest(receiver) else {
                panic!("a snapshot is sent");
            };
            assert_eq!(snapshot.viewer, SeatId::new(seat));
            let other = snapshot
                .seats
                .get(1_usize.saturating_sub(seat))
                .expect("two seats");
            assert_eq!(other.hole_cards, None);
        }
    }

    #[test]
    fn a_player_who_comes_back_takes_their_seat_again() {
        let (mut host, _own) = host();
        host.join(1, "Basile", outbox().0).expect("joins");
        host.message(HOST, ToHost::Start);
        assert!(host.leave(1));
        assert_eq!(host.join(7, "Basile", outbox().0), Ok(()));
        assert_eq!(host.seat_of(7), Some(1));
        // Their actions count again, on their turn.
        let room = host.room.as_ref().expect("started");
        let acting = room.table().to_act().expect("someone acts");
        let id = if acting == SeatId::new(1) { 7 } else { HOST };
        assert!(host.message(id, ToHost::Act(Action::Fold)));
    }
}
