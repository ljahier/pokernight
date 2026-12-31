// A player's side: connects to the host named by the code, joins, then
// forwards the player's messages and the host's.

use iced::futures::SinkExt;
use iced::futures::channel::mpsc::Sender;
use iroh::Endpoint;
use iroh::endpoint::presets;
use iroh_tickets::endpoint::EndpointTicket;
use tokio::sync::{
    mpsc,
    oneshot,
};

use super::protocol::{
    self,
    ALPN,
    ToHost,
    ToPlayer,
};
use super::{
    Closing,
    Event,
    Link,
};

pub async fn run(
    code: String,
    name: String,
    mut output: Sender<Event>,
    stop: oneshot::Receiver<()>,
) {
    if let Some(closing) = play(code, name, &mut output, stop).await {
        let _ = output.send(Event::Closed(closing)).await;
    }
}

// Plays until the connection ends, and tells why it did; None when the
// player left.
async fn play(
    code: String,
    name: String,
    output: &mut Sender<Event>,
    mut stop: oneshot::Receiver<()>,
) -> Option<Closing> {
    let Ok(ticket) = code.trim().parse::<EndpointTicket>() else {
        return Some(Closing::InvalidCode);
    };
    let endpoint = match Endpoint::bind(presets::N0).await {
        Ok(endpoint) => endpoint,
        Err(error) => {
            tracing::warn!(message = "The network could not be opened.", %error);
            return Some(Closing::Unreachable);
        }
    };
    let connection = match endpoint.connect(ticket, ALPN).await {
        Ok(connection) => connection,
        Err(error) => {
            tracing::warn!(message = "The host could not be reached.", %error);
            return Some(Closing::Unreachable);
        }
    };
    let (mut send, mut recv) = match connection.open_bi().await {
        Ok(streams) => streams,
        Err(error) => {
            tracing::warn!(message = "The host refused the stream.", %error);
            return Some(Closing::Unreachable);
        }
    };
    if let Err(error) = protocol::write(
        &mut send,
        &ToHost::Join {
            name,
        },
    )
    .await
    {
        tracing::warn!(message = "Joining the table failed.", %error);
        return Some(Closing::Unreachable);
    }
    let (link, mut outbox) = mpsc::channel::<ToHost>(16);
    if output
        .send(Event::Ready {
            code: None,
            link: Link(link),
        })
        .await
        .is_err()
    {
        return None;
    }

    // Reading and writing run side by side; neither is cut in the middle of
    // a message, as the first to end ends both.
    let writer = async {
        while let Some(message) = outbox.recv().await {
            protocol::write(&mut send, &message).await?;
        }
        Ok::<_, protocol::Error>(())
    };
    let mut forward = output.clone();
    let reader = async {
        while let Some(message) = protocol::read::<_, ToPlayer>(&mut recv).await? {
            if forward.send(Event::Message(message)).await.is_err() {
                break;
            }
        }
        Ok::<_, protocol::Error>(())
    };
    // None when the player left, else how the connection ended. The writer
    // only ends by itself when the app let go of the link.
    let ended = tokio::select! {
        ended = writer => ended.err().map(Err),
        ended = reader => Some(ended),
        _ = &mut stop => None,
    };
    if let Some(Err(error)) = &ended {
        tracing::info!(message = "The connection to the host ended.", %error);
    }
    connection.close(0_u32.into(), b"bye");
    endpoint.close().await;
    ended.map(|_| Closing::HostLeft)
}
