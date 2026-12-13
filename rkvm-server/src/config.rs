use rkvm_input::key::KeyName;
use rkvm_net::auth::ClientId;
use serde::Deserialize;
use std::collections::HashSet;
use std::net::SocketAddr;
use std::path::PathBuf;

#[derive(Deserialize)]
#[serde(rename_all = "kebab-case")]
pub struct Config {
    pub listen: SocketAddr,
    // TLS is disabled if neither is set, setting only one of them is an error.
    pub certificate: Option<PathBuf>,
    pub key: Option<PathBuf>,
    pub password: String,
    pub switch_keys: HashSet<KeyName>,
    pub propagate_switch_keys: Option<bool>,
    #[serde(default, deserialize_with = "client_order")]
    pub client_order: Vec<ClientId>,
}

fn client_order<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<Vec<ClientId>, D::Error> {
    let order = Vec::<ClientId>::deserialize(deserializer)?;
    let mut seen = HashSet::new();
    for id in &order {
        if !seen.insert(id) {
            return Err(serde::de::Error::custom(format!(
                "duplicate client ID in client-order: {id}"
            )));
        }
    }
    Ok(order)
}

#[cfg(test)]
mod test {
    use super::*;

    #[test]
    fn example_parses() {
        let config = include_str!("../../example/server.toml");
        assert!(toml::from_str::<Config>(config)
            .unwrap()
            .client_order
            .is_empty());
    }

    #[test]
    fn client_order_rejects_duplicate_and_invalid_ids() {
        let config = include_str!("../../example/server.toml");
        for invalid in [r#"["pc", "laptop", "pc"]"#, r#"[""]"#, r#"["two words"]"#] {
            let text = format!("{config}\nclient-order = {invalid}");
            assert!(
                toml::from_str::<Config>(&text).is_err(),
                "accepted {invalid}"
            );
        }
    }
}
