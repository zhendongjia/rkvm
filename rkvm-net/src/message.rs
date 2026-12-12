use crate::version::Version;
use bincode::{DefaultOptions, Options};
use serde::de::DeserializeOwned;
use serde::Serialize;
use std::io::{Error, ErrorKind};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

pub trait Message: Sized {
    async fn decode<R: AsyncRead + Send + Unpin>(
        protocol: Version,
        stream: &mut R,
    ) -> Result<Self, Error>;

    async fn encode<W: AsyncWrite + Send + Unpin>(
        &self,
        protocol: Version,
        stream: &mut W,
    ) -> Result<(), Error>;
}

impl<T: DeserializeOwned + Serialize + Sync> Message for T {
    async fn decode<R: AsyncRead + Send + Unpin>(
        protocol: Version,
        stream: &mut R,
    ) -> Result<Self, Error> {
        let length = stream.read_u16().await?;

        let mut data = vec![0; length.into()];
        stream.read_exact(&mut data).await?;

        let data = if protocol == Version::LEGACY {
            legacy_options()
                .deserialize(&data)
                .map_err(|err| Error::new(ErrorKind::InvalidData, err))?
        } else {
            // postcard::from_bytes ignores trailing data, but a frame whose length prefix
            // overshoots the message is malformed, so reject the leftovers explicitly.
            let (data, rest) = postcard::take_from_bytes(&data)
                .map_err(|err| Error::new(ErrorKind::InvalidData, err))?;

            if !rest.is_empty() {
                return Err(Error::new(ErrorKind::InvalidData, "Trailing message data"));
            }

            data
        };

        tracing::trace!("Read {} bytes", 2 + usize::from(length));

        Ok(data)
    }

    async fn encode<W: AsyncWrite + Send + Unpin>(
        &self,
        protocol: Version,
        stream: &mut W,
    ) -> Result<(), Error> {
        let data = if protocol == Version::LEGACY {
            legacy_options()
                .serialize(self)
                .map_err(|err| Error::new(ErrorKind::InvalidInput, err))?
        } else {
            postcard::to_stdvec(self).map_err(|err| Error::new(ErrorKind::InvalidInput, err))?
        };

        let length = data
            .len()
            .try_into()
            .map_err(|_| Error::new(ErrorKind::InvalidInput, "Data too large"))?;

        stream.write_u16(length).await?;
        stream.write_all(&data).await?;

        tracing::trace!("Wrote {} bytes", 2 + data.len());

        Ok(())
    }
}

// 0.6.1 used DefaultOptions (variable-width integers, reject trailing bytes),
// which differs from bincode::serialize's fixed-width compatibility defaults.
fn legacy_options() -> impl Options {
    DefaultOptions::new().with_limit(u16::MAX.into())
}
