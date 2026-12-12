use hmac::{Hmac, KeyInit, Mac};
use rand::rngs::{SysError, SysRng};
use rand::TryRng;
use serde::{Deserialize, Serialize};
use sha2::Sha256;
use std::fmt;
use tokio::task;

type ChallengeHmac = Hmac<Sha256>;

/// A routing label chosen by a client sharing the server password.
#[derive(Debug, PartialEq, Eq, Hash, Deserialize, Serialize)]
#[serde(try_from = "String")]
pub struct ClientId(String);

impl TryFrom<String> for ClientId {
    type Error = &'static str;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        if !(1..=64).contains(&value.len())
            || !value
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
        {
            return Err(
                "client ID must be 1-64 ASCII letters, digits, dots, underscores or hyphens",
            );
        }
        Ok(Self(value))
    }
}

impl fmt::Display for ClientId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub struct AuthChallenge([u8; 32]);

impl AuthChallenge {
    pub async fn generate() -> Result<Self, SysError> {
        task::spawn_blocking(|| {
            let mut data = [0; 32];
            SysRng.try_fill_bytes(&mut data)?;

            Ok(Self(data))
        })
        .await
        .unwrap()
    }

    pub fn respond(&self, password: &str) -> AuthResponse {
        let mut mac = ChallengeHmac::new_from_slice(password.as_bytes()).unwrap();
        mac.update(&self.0);

        let result = mac.finalize();
        let result = result.into_bytes();
        let result = result[..].try_into().unwrap();

        AuthResponse(result)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub struct AuthResponse([u8; 32]);

impl AuthResponse {
    pub fn verify(&self, challenge: &AuthChallenge, password: &str) -> bool {
        let mut mac = ChallengeHmac::new_from_slice(password.as_bytes()).unwrap();
        mac.update(&challenge.0);

        mac.verify_slice(&self.0).is_ok()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub enum AuthStatus {
    Passed,
    Failed,
    DuplicateClientId,
}
