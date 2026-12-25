//! Node configuration file and seed-node helpers.

use std::fs;
use std::net::{SocketAddr, ToSocketAddrs};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::params::{ChainParams, DEFAULT_P2P_PORT};

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct NodeFileConfig {
    pub chain: Option<String>,
    pub data_dir: Option<PathBuf>,
    pub rpc: Option<String>,
    pub p2p: Option<String>,
    #[serde(default)]
    pub peers: Vec<String>,
    #[serde(default)]
    pub seeds: Vec<String>,
    pub mine: Option<bool>,
    pub miner_wallet: Option<PathBuf>,
    pub miner_address: Option<String>,
}

impl NodeFileConfig {
    pub fn load(path: &Path) -> anyhow::Result<Self> {
        let text = fs::read_to_string(path)?;
        let cfg: Self = toml::from_str(&text)?;
        Ok(cfg)
    }
}

/// Resolve `host:port` entries, including DNS names, into dialable `host:port` strings.
pub fn resolve_endpoints(entries: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    for entry in entries {
        let entry = entry.trim();
        if entry.is_empty() {
            continue;
        }
        match resolve_one(entry) {
            Ok(addrs) => {
                if addrs.is_empty() {
                    tracing::warn!("seed {entry} resolved to no addresses");
                }
                for addr in addrs {
                    let s = addr.to_string();
                    if !out.contains(&s) {
                        out.push(s);
                    }
                }
            }
            Err(e) => tracing::warn!("could not resolve {entry}: {e}"),
        }
    }
    out
}

fn resolve_one(entry: &str) -> anyhow::Result<Vec<SocketAddr>> {
    let with_port = if entry.contains(':') {
        entry.to_string()
    } else {
        format!("{entry}:{DEFAULT_P2P_PORT}")
    };
    let addrs: Vec<SocketAddr> = with_port.to_socket_addrs()?.collect();
    Ok(addrs)
}

pub fn default_seeds_for(params: &ChainParams) -> Vec<String> {
    params.seed_nodes.clone()
}

pub fn testnet_config_template() -> &'static str {
    r#"# Ironclad public testnet node config.
# TESTNET ONLY. UNAUDITED. No real value.
chain = "testnet"
data_dir = "/var/lib/ironclad"
rpc = "127.0.0.1:8545"
p2p = "0.0.0.0:30333"
seeds = ["seed.ironclad-testnet.example:30333"]
peers = []
mine = false
"#
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_testnet_template() {
        let cfg: NodeFileConfig = toml::from_str(testnet_config_template()).unwrap();
        assert_eq!(cfg.chain.as_deref(), Some("testnet"));
        assert_eq!(cfg.rpc.as_deref(), Some("127.0.0.1:8545"));
        assert_eq!(cfg.seeds, vec!["seed.ironclad-testnet.example:30333"]);
    }

    #[test]
    fn resolve_literal_socket() {
        let got = resolve_endpoints(&["127.0.0.1:30333".into()]);
        assert_eq!(got, vec!["127.0.0.1:30333"]);
    }
}
