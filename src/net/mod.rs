// Playing with friends over the internet. One player hosts: their app keeps
// the table and every other player connects to it with the table's code. The
// connections are iroh's: QUIC between the two machines, through NATs, or
// through a public relay when no direct path is found.
//
// The host is the only one to hold the deck and the hidden cards: each
// player receives the snapshot of their own seat and sends their actions.

mod client;
mod host;
mod protocol;

use std::future::Future;

use iced::futures::Stream;
use tokio::sync::{
    mpsc,
    oneshot,
};

pub use self::protocol::{
    Lobby,
    Refusal,
    ToHost,
    ToPlayer,
};
use crate::room::Rules;

// What the game screen hears from its table.
#[derive(Debug, Clone)]
pub enum Event {
    // Connected: messages for the table go through `link`. The host also
    // gets the code to share.
    Ready { code: Option<String>, link: Link },
    Message(ToPlayer),
    Closed(Closing),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Closing {
    // The table could not be opened.
    OpenFailed,
    // The code does not name a table.
    InvalidCode,
    // The host could not be reached.
    Unreachable,
    // The connection to the host was lost or the host left.
    HostLeft,
}

// Sends the player's messages to the table.
#[derive(Debug, Clone)]
pub struct Link(mpsc::Sender<ToHost>);

impl Link {
    // Queues `message`; a full or closed link drops it, which only happens
    // when the table is gone or far behind.
    pub fn send(
        &self,
        message: ToHost,
    ) {
        if let Err(error) = self.0.try_send(message) {
            tracing::warn!(message = "A message to the table was dropped.", %error);
        }
    }
}

// Opens a table with `rules` and seats `name` at it. The table lives as long
// as the stream is polled.
pub fn host(
    rules: Rules,
    name: String,
) -> impl Stream<Item = Event> {
    iced::stream::channel(32, async move |output| {
        detached(move |stop| host::run(rules, name, output, stop)).await;
    })
}

// Joins the table named by `code` as `name`.
pub fn join(
    code: String,
    name: String,
) -> impl Stream<Item = Event> {
    iced::stream::channel(32, async move |output| {
        detached(move |stop| client::run(code, name, output, stop)).await;
    })
}

// Runs `work` on a task of its own until it ends. When the app lets go of
// the table first, `work` hears it through the receiver it is given and
// closes its connections properly, so the others learn at once that this
// player left, instead of when the connection times out.
async fn detached<F: Future<Output = ()> + Send + 'static>(
    work: impl FnOnce(oneshot::Receiver<()>) -> F
) {
    let (stop, stopped) = oneshot::channel::<()>();
    let task = tokio::spawn(work(stopped));
    if let Err(error) = task.await {
        tracing::error!(message = "The connection task failed.", %error);
    }
    drop(stop);
}
