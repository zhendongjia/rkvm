// This is not really public API.
#![allow(async_fn_in_trait)]

pub mod auth;
mod legacy;
pub mod message;
pub mod version;

use rkvm_input::abs::{AbsAxis, AbsInfo};
use rkvm_input::bus::BusType;
use rkvm_input::event::Event;
use rkvm_input::key::Key;
use rkvm_input::property::Property;
use rkvm_input::rel::RelAxis;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::ffi::CString;
use std::future::Future;
use std::io::{Error, ErrorKind};
use std::time::Duration;
use tokio::time;

pub const PING_INTERVAL: Duration = Duration::from_secs(1);

// Message read timeout (does not apply to updates, only auth negotiation and replies).
pub const READ_TIMEOUT: Duration = Duration::from_millis(500);

// Message write timeout (applies to all messages).
pub const WRITE_TIMEOUT: Duration = Duration::from_millis(500);

// TLS negotiation timeout.
pub const TLS_TIMEOUT: Duration = Duration::from_millis(500);

#[derive(Deserialize, Serialize, Debug)]
pub enum Update {
    CreateDevice {
        id: usize,
        name: CString,
        bus_type: BusType,
        vendor: u16,
        product: u16,
        version: u16,
        rel: HashSet<RelAxis>,
        abs: HashMap<AbsAxis, AbsInfo>,
        keys: HashSet<Key>,
        properties: HashSet<Property>,
        delay: Option<i32>,
        period: Option<i32>,
    },
    DestroyDevice {
        id: usize,
    },
    Event {
        id: usize,
        event: Event,
    },
    Ping,
}

#[derive(Deserialize, Serialize, Debug)]
pub struct Pong;

pub async fn timeout<T: Future<Output = Result<U, Error>>, U>(
    duration: Duration,
    future: T,
) -> Result<U, Error> {
    time::timeout(duration, future)
        .await
        .map_err(|_| Error::new(ErrorKind::TimedOut, "Message timeout"))?
}

#[cfg(test)]
mod test {
    use super::message::Message;
    use super::*;
    use crate::version::Version;

    #[tokio::test]
    async fn pong_is_not_empty() {
        let mut data = Vec::new();
        Pong.encode(Version::CURRENT, &mut data).await.unwrap();

        assert!(!data.is_empty());
    }

    #[tokio::test]
    async fn client_id_frame_validates_peer_input_and_leaves_the_next_frame_intact() {
        use super::auth::ClientId;
        let mut data = Vec::new();
        let id = ClientId::try_from("Work-PC.2".to_owned()).unwrap();
        id.encode(Version::CURRENT, &mut data).await.unwrap();
        Pong.encode(Version::CURRENT, &mut data).await.unwrap();
        let mut stream = data.as_slice();
        assert_eq!(
            ClientId::decode(Version::CURRENT, &mut stream)
                .await
                .unwrap(),
            id
        );
        Pong::decode(Version::CURRENT, &mut stream).await.unwrap();
        assert!(stream.is_empty());

        for invalid in ["two words".to_string(), "x".repeat(65)] {
            data.clear();
            invalid.encode(Version::CURRENT, &mut data).await.unwrap();
            let err = ClientId::decode(Version::CURRENT, &mut data.as_slice())
                .await
                .unwrap_err();
            assert_eq!(err.kind(), ErrorKind::InvalidData);
        }
    }

    // Wire captures from unmodified rkvm-net in 0.6.1 and 0.7.1. Large IDs
    // and negative motion distinguish bincode varints from postcard varints.
    #[tokio::test]
    async fn released_client_frames_are_compatible_in_both_directions() {
        use rkvm_input::rel::RelEvent;
        for (protocol, frames) in [
            (
                Version::LEGACY,
                &[
                    0, 21, 0, 251, 44, 1, 3, 107, 98, 100, 251, 52, 18, 2, 1, 0, 0, 0, 1, 251, 232,
                    3, 0, 0, 9, 2, 251, 44, 1, 0, 1, 251, 89, 2, 0, 4, 1, 251, 44, 1, 0, 1, 3,
                ][..],
            ),
            (
                Version::CURRENT,
                &[
                    0, 21, 0, 172, 2, 3, 107, 98, 100, 2, 180, 36, 2, 1, 0, 0, 0, 1, 0, 1, 232, 7,
                    0, 0, 7, 2, 172, 2, 0, 1, 217, 4, 0, 3, 1, 172, 2, 0, 1, 3,
                ][..],
            ),
        ] {
            let mut bytes = Vec::new();
            for update in [
                Update::CreateDevice {
                    id: 300,
                    name: CString::new("kbd").unwrap(),
                    bus_type: BusType::Usb,
                    vendor: 0x1234,
                    product: 2,
                    version: 1,
                    rel: HashSet::new(),
                    abs: HashMap::new(),
                    keys: HashSet::new(),
                    properties: [Property::Pointer].into(),
                    delay: Some(500),
                    period: None,
                },
                Update::Event {
                    id: 300,
                    event: Event::Rel(RelEvent {
                        axis: RelAxis::Y,
                        value: -301,
                    }),
                },
                Update::DestroyDevice { id: 300 },
                Update::Ping,
            ] {
                protocol.write_update(&mut bytes, update).await.unwrap();
            }
            assert_eq!(bytes, frames);
            let mut input = frames;
            let Update::CreateDevice {
                id: 300,
                bus_type,
                properties,
                vendor: 0x1234,
                delay: Some(500),
                ..
            } = protocol.read_update(&mut input).await.unwrap()
            else {
                panic!()
            };
            if protocol == Version::LEGACY {
                assert_eq!(bus_type, BusType::Virtual);
                assert!(properties.is_empty());
            } else {
                assert_eq!(bus_type, BusType::Usb);
                assert_eq!(properties, [Property::Pointer].into());
            }
            assert!(matches!(
                protocol.read_update(&mut input).await.unwrap(),
                Update::Event {
                    id: 300,
                    event: Event::Rel(RelEvent {
                        axis: RelAxis::Y,
                        value: -301
                    })
                }
            ));
            assert!(matches!(
                protocol.read_update(&mut input).await.unwrap(),
                Update::DestroyDevice { id: 300 }
            ));
            assert!(matches!(
                protocol.read_update(&mut input).await.unwrap(),
                Update::Ping
            ));
            assert!(input.is_empty());
            let err = protocol
                .read_update(&mut &[0, 2, 3, 0][..])
                .await
                .unwrap_err();
            assert_eq!(err.kind(), ErrorKind::InvalidData);
        }
    }
}
