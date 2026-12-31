// What host and players say to each other, and how a message travels: its
// length on four bytes, big-endian, then its postcard encoding.

use serde::Serialize;
use serde::de::DeserializeOwned;
use tokio::io::{
    AsyncRead,
    AsyncReadExt,
    AsyncWrite,
    AsyncWriteExt,
};

use crate::game::Action;
use crate::play::Snapshot;
use crate::room::Rules;

// Names the protocol in the connection handshake: both ends must speak it.
pub const ALPN: &[u8] = b"poker/1";
// The largest message, far above a six-seat snapshot.
pub const MESSAGE_MAX: u32 = 64 * 1024;

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum ToHost {
    // The first message of a connection.
    Join { name: String },
    // From the host's own player only: seats the lobby and deals.
    Start,
    Act(Action),
    Rebuy,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum ToPlayer {
    Lobby(Lobby),
    Table(Box<Snapshot>),
    Refused(Refusal),
}

// The players waiting for the host to start, in their seating order.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Lobby {
    pub rules: Rules,
    pub players: Vec<String>,
    // The receiver's place in `players`.
    pub you: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Refusal {
    Full,
    // The game started without this name at the table.
    Started,
    NameTaken,
    InvalidName,
}

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("the stream failed")]
    Io(#[from] std::io::Error),
    #[error("a message of {length} bytes is over the {MESSAGE_MAX} byte limit")]
    TooLong { length: usize },
    #[error("a message cannot be encoded or decoded")]
    Encoding(#[from] postcard::Error),
}

pub async fn write<W: AsyncWrite + Unpin, T: Serialize>(
    writer: &mut W,
    message: &T,
) -> Result<(), Error> {
    let bytes = postcard::to_stdvec(message)?;
    let length = u32::try_from(bytes.len())
        .ok()
        .filter(|length| *length <= MESSAGE_MAX)
        .ok_or(Error::TooLong {
            length: bytes.len(),
        })?;
    writer.write_all(&length.to_be_bytes()).await?;
    writer.write_all(&bytes).await?;
    writer.flush().await?;
    Ok(())
}

// The next message, or None once the other end finished the stream.
pub async fn read<R: AsyncRead + Unpin, T: DeserializeOwned>(
    reader: &mut R
) -> Result<Option<T>, Error> {
    let mut header = [0_u8; 4];
    match reader.read_exact(&mut header).await {
        Ok(_) => {}
        Err(error) if error.kind() == std::io::ErrorKind::UnexpectedEof => return Ok(None),
        Err(error) => return Err(error.into()),
    }
    let length = u32::from_be_bytes(header);
    let too_long = Error::TooLong {
        length: usize::try_from(length).unwrap_or(usize::MAX),
    };
    if length > MESSAGE_MAX {
        return Err(too_long);
    }
    let mut body = vec![0_u8; usize::try_from(length).map_err(|_| too_long)?];
    reader.read_exact(&mut body).await?;
    Ok(Some(postcard::from_bytes(&body)?))
}

#[cfg(test)]
mod tests {
    use super::{
        Error,
        Lobby,
        MESSAGE_MAX,
        Refusal,
        ToHost,
        ToPlayer,
        read,
        write,
    };
    use crate::chips::Chips;
    use crate::game::{
        Action,
        SeatId,
    };
    use crate::room::{
        Room,
        Rules,
    };

    fn rules() -> Rules {
        Rules {
            big_blind: 10,
            stack_big_blinds: 100,
            hand_limit: Some(50),
            turn_seconds: Some(30),
        }
    }

    #[tokio::test]
    async fn messages_arrive_as_they_were_sent() {
        let (mut near, mut far) = tokio::io::duplex(MESSAGE_MAX.try_into().expect("fits"));
        let snapshot = Room::start(rules(), vec!["Ada".to_owned(), "Basile".to_owned()], 1)
            .expect("valid room")
            .snapshot(SeatId::new(1));
        let sent = [
            ToPlayer::Lobby(Lobby {
                rules: rules(),
                players: vec!["Ada".to_owned()],
                you: 0,
            }),
            ToPlayer::Table(Box::new(snapshot)),
            ToPlayer::Refused(Refusal::Full),
        ];
        for message in &sent {
            write(&mut near, message).await.expect("written");
        }
        write(
            &mut near,
            &ToHost::Act(Action::Raise {
                to: Chips::new(60),
            }),
        )
        .await
        .expect("written");
        drop(near);
        for message in &sent {
            let received: Option<ToPlayer> = read(&mut far).await.expect("read");
            assert_eq!(received.as_ref(), Some(message));
        }
        let action: Option<ToHost> = read(&mut far).await.expect("read");
        assert_eq!(
            action,
            Some(ToHost::Act(Action::Raise {
                to: Chips::new(60)
            }))
        );
        // The stream ended between two messages.
        let end: Option<ToHost> = read(&mut far).await.expect("read");
        assert_eq!(end, None);
    }

    #[tokio::test]
    async fn an_announced_length_over_the_limit_is_refused() {
        let (mut near, mut far) = tokio::io::duplex(64);
        let header = (MESSAGE_MAX + 1).to_be_bytes();
        tokio::io::AsyncWriteExt::write_all(&mut near, &header)
            .await
            .expect("written");
        let read: Result<Option<ToHost>, Error> = read(&mut far).await;
        assert!(matches!(read, Err(Error::TooLong { .. })));
    }
}
