use std::fmt::{self, Display, Formatter};
use std::io::Error;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

/// The client ID frame follows AuthResponse only if TLS selected the
/// extension for this exact wire version. Prefer v6 on new connections.
pub const CLIENT_ID_ALPN: &[u8] = b"rkvm/6+client-id";
pub const LEGACY_CLIENT_ID_ALPN: &[u8] = b"rkvm/5+client-id";

pub fn client_id_protocols() -> Vec<Vec<u8>> {
    vec![CLIENT_ID_ALPN.to_vec(), LEGACY_CLIENT_ID_ALPN.to_vec()]
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Version(u16);

impl Version {
    pub const LEGACY: Self = Self(5);
    pub const CURRENT: Self = Self(6);

    pub fn client_id_version(alpn: Option<&[u8]>) -> Option<Self> {
        match alpn {
            Some(CLIENT_ID_ALPN) => Some(Self::CURRENT),
            Some(LEGACY_CLIENT_ID_ALPN) => Some(Self::LEGACY),
            _ => None,
        }
    }

    // The version prefix predates both serializers and is always little-endian.
    pub async fn decode<R: AsyncRead + Send + Unpin>(stream: &mut R) -> Result<Self, Error> {
        stream.read_u16_le().await.map(Self)
    }

    pub async fn encode<W: AsyncWrite + Send + Unpin>(&self, stream: &mut W) -> Result<(), Error> {
        stream.write_u16_le(self.0).await
    }
}

impl Display for Version {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        write!(f, "v{}", self.0)
    }
}
