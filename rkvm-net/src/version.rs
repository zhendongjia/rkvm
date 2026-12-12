use crate::message::Message;

use std::fmt::{self, Display, Formatter};
use std::io::Error;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

/// Only peers negotiating this ALPN value send a ClientId frame immediately
/// after AuthResponse. With no ALPN selection the entire v5 exchange is unchanged.
pub const CLIENT_ID_ALPN: &[u8] = b"rkvm/5+client-id";

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Version(u16);

impl Version {
    pub const CURRENT: Self = Self(5);
}

impl Display for Version {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        write!(f, "v{}", self.0)
    }
}

impl Message for Version {
    async fn decode<R: AsyncRead + Send + Unpin>(stream: &mut R) -> Result<Self, Error> {
        stream.read_u16_le().await.map(Self)
    }

    async fn encode<W: AsyncWrite + Send + Unpin>(&self, stream: &mut W) -> Result<(), Error> {
        stream.write_u16_le(self.0).await
    }
}
