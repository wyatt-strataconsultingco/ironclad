//! Ironclad (ICLD) — quantum-safe proof-of-work Layer-1 prototype.
//!
//! TESTNET ONLY. UNAUDITED. Not for mainnet funds.

pub mod chain;
pub mod config;
pub mod consensus;
pub mod crypto;
pub mod error;
pub mod faucet;
pub mod hash;
pub mod mempool;
pub mod node;
pub mod p2p;
pub mod params;
pub mod peers;
pub mod rpc;
pub mod state;
pub mod types;

pub use crypto::{Address, WalletFile, WalletKeys};
pub use error::{IcldError, Result};
pub use params::{ChainParams, TICKER};
