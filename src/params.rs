//! Consensus parameters and tokenomics for Ironclad (ICLD).
//!
//! Fair launch: genesis pays no reward and allocates nothing to a founder.
//! Emission follows a Bitcoin-style halving schedule that sums to the cap.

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

#[derive(Clone, Debug)]
pub struct ChainParams {
    pub chain_id: String,
    pub target_block_time_secs: u64,
    /// Easier targets have more leading-zero bits unset; this is the initial
    /// required leading zero bits of the BLAKE3 PoW hash.
    pub initial_zero_bits: u32,
    pub mine: bool,
}

impl ChainParams {
    pub fn dev() -> Self {
        Self {
            chain_id: "ironclad-dev".into(),
            target_block_time_secs: 1,
            initial_zero_bits: 12,
            mine: false,
        }
    }

    pub fn testnet() -> Self {
        Self {
            chain_id: "ironclad-testnet-1".into(),
            target_block_time_secs: 8,
            initial_zero_bits: 22,
            mine: false,
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "dev" => Some(Self::dev()),
            "testnet" => Some(Self::testnet()),
            _ => None,
        }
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
