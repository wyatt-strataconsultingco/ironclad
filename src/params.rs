//! Consensus parameters and tokenomics for Ironclad (ICLD).
//!
//! Fair launch: genesis pays no reward and allocates nothing to a founder.
//! Emission follows a Bitcoin-style halving schedule that sums to the cap.

use crate::consensus::target_from_zero_bits;
use crate::hash::Hash256;

/// Ticker.
pub const TICKER: &str = "ICLD";
/// Human-readable chain name.
pub const CHAIN_NAME: &str = "Ironclad";
/// Decimal places. 1 ICLD = 10^8 base units ("sparks").
pub const DECIMALS: u32 = 8;
/// Base units in one ICLD.
pub const UNIT: u128 = 100_000_000;
/// Hard cap: 21,000,000 ICLD.
pub const MAX_SUPPLY: u128 = 21_000_000 * UNIT;
/// Initial block subsidy: 50 ICLD.
pub const INITIAL_REWARD: u128 = 50 * UNIT;
/// Halve the subsidy every 210,000 blocks.
pub const HALVING_INTERVAL: u64 = 210_000;
/// Fixed genesis timestamp (2026-01-01 00:00:00 UTC) so every node builds the same genesis.
pub const GENESIS_TIMESTAMP: u64 = 1_767_225_600;
/// Protocol version in block headers.
pub const BLOCK_VERSION: u32 = 1;
/// Maximum user transactions in a block (PQ signatures are ~3.3 KiB each).
pub const MAX_TXS_PER_BLOCK: usize = 128;
/// Minimum fee in sparks (0.0001 ICLD).
pub const MIN_FEE: u128 = 10_000;
/// How far in the future a block timestamp may be.
pub const MAX_FUTURE_SECS: u64 = 2 * 60 * 60;
/// Difficulty adjustment window.
pub const DIFFICULTY_WINDOW: u64 = 16;
/// ML-DSA-65 public key length (FIPS 204).
pub const ML_DSA_65_PK_LEN: usize = 1952;
/// ML-DSA-65 signature length (FIPS 204).
pub const ML_DSA_65_SIG_LEN: usize = 3309;

/// Public testnet chain id. Transactions and P2P Hello must use this value.
pub const TESTNET_CHAIN_ID: &str = "icld-testnet-1";
/// Dev chain id.
pub const DEV_CHAIN_ID: &str = "ironclad-dev";
/// Genesis message committed into the public testnet genesis merkle root.
pub const TESTNET_GENESIS_MESSAGE: &str =
    "Ironclad ICLD public testnet icld-testnet-1. Testnet only, unaudited, no real value.";
/// Placeholder DNS seed. Operators replace this with a live hostname.
pub const TESTNET_DNS_SEED: &str = "seed.ironclad-testnet.example:30333";
/// Default P2P port.
pub const DEFAULT_P2P_PORT: u16 = 30333;

#[derive(Clone, Debug)]
pub struct ChainParams {
    pub chain_id: String,
    pub target_block_time_secs: u64,
    /// Easier targets have more leading-zero bits unset; this is the initial
    /// required leading zero bits of the BLAKE3 PoW hash.
    pub initial_zero_bits: u32,
    pub mine: bool,
    /// Genesis timestamp committed into block 0.
    pub genesis_timestamp: u64,
    /// Optional genesis message. Empty on the dev chain.
    pub genesis_message: String,
    /// Built-in seed nodes (`host:port` or DNS names).
    pub seed_nodes: Vec<String>,
    /// Max retarget change per window, as a multiplier (4 = Bitcoin-style).
    pub retarget_clamp: u64,
    /// If a block timestamp is at least this many multiples of the target
    /// spacing after its parent, ease difficulty. 0 disables the rule.
    pub emergency_ease_multiple: u64,
    /// Hardest allowed target (smallest numeric value). None = no extra cap.
    pub hardest_target: Option<Hash256>,
    /// Easiest allowed target (largest numeric value). None = no extra cap.
    pub easiest_target: Option<Hash256>,
}

impl ChainParams {
    pub fn dev() -> Self {
        Self {
            chain_id: DEV_CHAIN_ID.into(),
            target_block_time_secs: 1,
            initial_zero_bits: 12,
            mine: false,
            genesis_timestamp: GENESIS_TIMESTAMP,
            genesis_message: String::new(),
            seed_nodes: vec![],
            retarget_clamp: 4,
            emergency_ease_multiple: 0,
            hardest_target: None,
            easiest_target: None,
        }
    }

    pub fn testnet() -> Self {
        // 20 zero bits is reachable by a single CPU miner. Difficulty may rise
        // at most 8× harder than genesis and may ease back to the genesis target.
        let initial_zero_bits = 20;
        let initial = target_from_zero_bits(initial_zero_bits);
        Self {
            chain_id: TESTNET_CHAIN_ID.into(),
            target_block_time_secs: 8,
            initial_zero_bits,
            mine: false,
            genesis_timestamp: GENESIS_TIMESTAMP,
            genesis_message: TESTNET_GENESIS_MESSAGE.into(),
            seed_nodes: vec![TESTNET_DNS_SEED.into()],
            retarget_clamp: 2,
            emergency_ease_multiple: 6,
            hardest_target: Some(target_from_zero_bits(initial_zero_bits + 3)),
            easiest_target: Some(initial),
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "dev" => Some(Self::dev()),
            "testnet" | "icld-testnet-1" => Some(Self::testnet()),
            _ => None,
        }
    }

    pub fn is_testnet(&self) -> bool {
        self.chain_id == TESTNET_CHAIN_ID
    }
}

/// Block subsidy at `height`. Genesis (height 0) pays nothing.
pub fn block_reward(height: u64) -> u128 {
    if height == 0 {
        return 0;
    }
    let halvings = (height - 1) / HALVING_INTERVAL;
    if halvings >= 64 {
        return 0;
    }
    INITIAL_REWARD >> halvings
}

/// Circulating-supply upper bound after `height` blocks (subsidy only).
pub fn emitted_supply(height: u64) -> u128 {
    let mut total = 0u128;
    let mut h = 1u64;
    while h <= height {
        total = total.saturating_add(block_reward(h));
        h += 1;
        if total >= MAX_SUPPLY {
            return MAX_SUPPLY;
        }
    }
    total.min(MAX_SUPPLY)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::Block;

    #[test]
    fn testnet_genesis_is_reproducible() {
        let params = ChainParams::testnet();
        assert_eq!(params.chain_id, "icld-testnet-1");
        assert_eq!(params.genesis_timestamp, GENESIS_TIMESTAMP);
        assert_eq!(params.genesis_message, TESTNET_GENESIS_MESSAGE);
        let a = Block::genesis(&params, target_from_zero_bits(params.initial_zero_bits));
        let b = Block::genesis(&params, target_from_zero_bits(params.initial_zero_bits));
        assert_eq!(a.hash(), b.hash());
        assert_eq!(a.header.timestamp, GENESIS_TIMESTAMP);
        assert!(a.transactions.is_empty());
        assert_ne!(
            a.header.merkle_root,
            crate::hash::merkle_root(&[]),
            "testnet genesis commits to the genesis message"
        );
    }

    #[test]
    fn from_name_accepts_public_testnet_id() {
        assert_eq!(
            ChainParams::from_name("icld-testnet-1").unwrap().chain_id,
            TESTNET_CHAIN_ID
        );
    }
}
