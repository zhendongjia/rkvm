use crate::config::Config;
use crate::updates;
use rkvm_net::auth::{AuthChallenge, AuthStatus, ClientId};
use rkvm_net::message::Message;
use rkvm_net::version::Version;
use rkvm_net::{Pong, Update};
use std::io;
use std::net::IpAddr;
use std::time::Instant;
use thiserror::Error;
use tokio::io::{AsyncRead, AsyncWrite, AsyncWriteExt, BufStream};
use tokio::net::TcpStream;
use tokio::time;
use tokio_rustls::rustls::pki_types::ServerName;
use tokio_rustls::TlsConnector;

use crate::output::{Device, Output};

#[derive(Error, Debug)]
pub enum Error {
    #[error("Network error: {0}")]
    Network(io::Error),
    #[error("Input error: {0}")]
    Input(io::Error),
    #[error("Incompatible server version (got {server}, expected {client})")]
    Version { server: Version, client: Version },
    #[error("Invalid password")]
    Auth,
    #[error("Client ID is already connected")]
    DuplicateClientId,
}

#[cfg(target_os = "macos")]
fn require_post_access() -> Result<(), Error> {
    if !rkvm_input::writer::post_event_access(false) {
        return Err(Error::Input(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "macOS has not granted rkvm permission to post events in this session",
        )));
    }
    Ok(())
}

// The server sent something that doesn't make sense.
pub fn protocol_error(message: &str) -> Error {
    Error::Network(io::Error::new(io::ErrorKind::InvalidData, message))
}

pub async fn run<T: Output>(
    config: &Config,
    connector: Option<TlsConnector>,
    output: &mut T,
) -> Result<(), Error> {
    // A denied session should not occupy a switching slot.
    #[cfg(target_os = "macos")]
    require_post_access()?;

    let first = connect(config, connector.as_ref(), Version::CURRENT, output).await;
    // Old servers without a negotiated ID announce v5 before authentication.
    // Retry once with the same TLS configuration, never on I/O or auth errors.
    match first {
        Err(Error::Version {
            server: Version::LEGACY,
            client: Version::CURRENT,
        }) if connector.is_some() => {
            tracing::info!("Reconnecting to a v5 server");
            connect(config, connector.as_ref(), Version::LEGACY, output).await
        }
        other => other,
    }
}

async fn connect<T: Output>(
    config: &Config,
    connector: Option<&TlsConnector>,
    preferred: Version,
    output: &mut T,
) -> Result<(), Error> {
    let hostname = &config.server.hostname;
    let port = config.server.port;
    // Intentionally don't impose any timeout for TCP connect.
    let stream = match hostname {
        ServerName::DnsName(name) => TcpStream::connect(&(name.as_ref(), port)).await,
        ServerName::IpAddress(address) => TcpStream::connect(&(IpAddr::from(*address), port)).await,
        _ => unimplemented!("Unhandled rustls ServerName variant: {:?}", hostname),
    }
    .map_err(Error::Network)?;

    stream.set_nodelay(true).map_err(Error::Network)?;
    tracing::info!("Connected to server");

    match connector {
        Some(connector) => {
            let stream = rkvm_net::timeout(
                rkvm_net::TLS_TIMEOUT,
                connector.connect(hostname.clone(), stream),
            )
            .await
            .map_err(Error::Network)?;

            tracing::info!("TLS connected");

            let id_version = Version::client_id_version(stream.get_ref().1.alpn_protocol());
            let client_id = config.client_id.as_ref().filter(|_| id_version.is_some());
            if config.client_id.is_some() && client_id.is_none() {
                tracing::warn!("Server does not support client IDs, connecting without one");
            }
            session(
                stream,
                id_version.unwrap_or(preferred),
                client_id,
                &config.password,
                output,
            )
            .await
        }
        None => session(stream, preferred, None, &config.password, output).await,
    }
}

async fn session<S: AsyncRead + AsyncWrite + Send + Unpin, T: Output>(
    stream: S,
    protocol: Version,
    client_id: Option<&ClientId>,
    password: &str,
    output: &mut T,
) -> Result<(), Error> {
    let mut stream = BufStream::with_capacity(1024, 1024, stream);

    rkvm_net::timeout(rkvm_net::WRITE_TIMEOUT, async {
        protocol.encode(&mut stream).await?;
        stream.flush().await?;

        Ok(())
    })
    .await
    .map_err(Error::Network)?;

    let version = rkvm_net::timeout(rkvm_net::READ_TIMEOUT, Version::decode(&mut stream))
        .await
        .map_err(Error::Network)?;

    if version != protocol {
        return Err(Error::Version {
            server: version,
            client: protocol,
        });
    }

    let challenge = rkvm_net::timeout(
        rkvm_net::READ_TIMEOUT,
        AuthChallenge::decode(protocol, &mut stream),
    )
    .await
    .map_err(Error::Network)?;

    let response = challenge.respond(password);

    rkvm_net::timeout(rkvm_net::WRITE_TIMEOUT, async {
        response.encode(protocol, &mut stream).await?;
        if let Some(id) = client_id {
            id.encode(protocol, &mut stream).await?;
        }
        stream.flush().await?;

        Ok(())
    })
    .await
    .map_err(Error::Network)?;

    let status = rkvm_net::timeout(
        rkvm_net::READ_TIMEOUT,
        AuthStatus::decode(protocol, &mut stream),
    )
    .await
    .map_err(Error::Network)?;

    match status {
        AuthStatus::Passed => {}
        AuthStatus::Failed => return Err(Error::Auth),
        AuthStatus::DuplicateClientId => return Err(Error::DuplicateClientId),
    }

    tracing::info!(%protocol, "Authenticated successfully");

    let mut start = Instant::now();

    let mut interval = time::interval(rkvm_net::PING_INTERVAL + rkvm_net::READ_TIMEOUT);

    // Interval ticks immediately after creation.
    interval.tick().await;

    loop {
        let update = updates::receive(protocol, &mut stream, &mut interval, output)
            .await
            .map_err(|err| match err {
                updates::ReceiveError::Network(err) => Error::Network(err),
                updates::ReceiveError::Input(err) => Error::Input(err),
            })?;

        match update {
            Update::CreateDevice {
                id,
                name,
                bus_type,
                vendor,
                product,
                version,
                rel,
                abs,
                keys,
                properties,
                delay,
                period,
            } => {
                output
                    .create_device(
                        id,
                        Device {
                            name: name.clone(),
                            bus_type,
                            vendor,
                            product,
                            version,
                            rel,
                            abs,
                            keys,
                            properties,
                            delay,
                            period,
                        },
                    )
                    .await?;

                tracing::info!(
                    %id,
                    ?name,
                    %vendor,
                    %product,
                    %version,
                    "Created new device"
                );
            }
            Update::DestroyDevice { id } => {
                output.destroy_device(id).await?;

                tracing::info!(%id, "Destroyed device");
            }
            Update::Event { id, event } => {
                output.write(id, &event).await?;

                tracing::trace!(%id, "Wrote an event to device");
            }
            Update::Ping => {
                #[cfg(target_os = "macos")]
                require_post_access()?;
                let duration = start.elapsed();
                tracing::debug!(?duration, "Received ping");

                start = Instant::now();
                interval.reset();

                rkvm_net::timeout(rkvm_net::WRITE_TIMEOUT, async {
                    Pong.encode(protocol, &mut stream).await?;
                    stream.flush().await?;

                    Ok(())
                })
                .await
                .map_err(Error::Network)?;

                let duration = start.elapsed();
                tracing::debug!(?duration, "Sent pong");
            }
        }
    }
}
