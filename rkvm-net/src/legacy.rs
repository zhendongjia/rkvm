//! v5 has no bus type or device properties. Keep its exact enum order and
//! field layout separate from v6 so v6 metadata never shifts a v5 frame.
use super::{AbsAxis, AbsInfo, BusType, CString, Event, HashMap, HashSet, Key, RelAxis, Update};
use crate::{message::Message, version::Version};
use serde::{Deserialize, Serialize};
use std::io;
use tokio::io::{AsyncRead, AsyncWrite};

#[derive(Deserialize, Serialize, Debug)]
enum LegacyUpdate {
    CreateDevice {
        id: usize,
        name: CString,
        vendor: u16,
        product: u16,
        version: u16,
        rel: HashSet<RelAxis>,
        abs: HashMap<AbsAxis, AbsInfo>,
        keys: HashSet<Key>,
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

impl From<Update> for LegacyUpdate {
    fn from(update: Update) -> Self {
        match update {
            Update::CreateDevice {
                id,
                name,
                bus_type: _,
                vendor,
                product,
                version,
                rel,
                abs,
                keys,
                properties: _,
                delay,
                period,
            } => Self::CreateDevice {
                id,
                name,
                vendor,
                product,
                version,
                rel,
                abs,
                keys,
                delay,
                period,
            },
            Update::DestroyDevice { id } => Self::DestroyDevice { id },
            Update::Event { id, event } => Self::Event { id, event },
            Update::Ping => Self::Ping,
        }
    }
}

impl From<LegacyUpdate> for Update {
    fn from(update: LegacyUpdate) -> Self {
        match update {
            LegacyUpdate::CreateDevice {
                id,
                name,
                vendor,
                product,
                version,
                rel,
                abs,
                keys,
                delay,
                period,
            } => Self::CreateDevice {
                id,
                name,
                bus_type: BusType::Virtual,
                vendor,
                product,
                version,
                rel,
                abs,
                keys,
                properties: HashSet::new(),
                delay,
                period,
            },
            LegacyUpdate::DestroyDevice { id } => Self::DestroyDevice { id },
            LegacyUpdate::Event { id, event } => Self::Event { id, event },
            LegacyUpdate::Ping => Self::Ping,
        }
    }
}

impl Version {
    pub async fn write_update<W: AsyncWrite + Send + Unpin>(
        self,
        stream: &mut W,
        update: Update,
    ) -> io::Result<()> {
        if self == Self::LEGACY {
            LegacyUpdate::from(update).encode(self, stream).await
        } else {
            update.encode(self, stream).await
        }
    }

    pub async fn read_update<R: AsyncRead + Send + Unpin>(
        self,
        stream: &mut R,
    ) -> io::Result<Update> {
        if self == Self::LEGACY {
            LegacyUpdate::decode(self, stream).await.map(Into::into)
        } else {
            Update::decode(self, stream).await
        }
    }
}
