use std::io;
use std::path::Path;
use std::sync::Arc;
use thiserror::Error;
use tokio::fs;
use tokio_rustls::rustls::{self, Certificate, ClientConfig, RootCertStore};
use tokio_rustls::TlsConnector;

#[derive(Error, Debug)]
pub enum Error {
    #[error(transparent)]
    Rustls(#[from] rustls::Error),
    #[error(transparent)]
    Io(#[from] io::Error),
}

pub async fn configure(certificate: &Path, with_client_id: bool) -> Result<TlsConnector, Error> {
    let certificate = fs::read(certificate).await?;
    let certificates = rustls_pemfile::certs(&mut certificate.as_slice())?;

    let mut store = RootCertStore::empty();
    for certificate in certificates {
        store.add(&Certificate(certificate))?;
    }

    let mut config = ClientConfig::builder()
        .with_safe_defaults()
        .with_root_certificates(store)
        .with_no_client_auth();
    if with_client_id {
        config
            .alpn_protocols
            .push(rkvm_net::version::CLIENT_ID_ALPN.to_vec());
    }

    Ok(Arc::new(config).into())
}
