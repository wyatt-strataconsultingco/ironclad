use serde::{Deserialize, Serialize};

use crate::crypto::{verify_ml_dsa, Address};
use crate::error::{IcldError, Result};
use crate::hash::{merkle_root, sha3_256, Hash256};
use crate::params::{BLOCK_VERSION, MIN_FEE};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Transaction {
    pub chain_id: String,
    pub to: Address,
    pub amount: u128,
    pub fee: u128,
    pub nonce: u64,
    pub public_key: Vec<u8>,
    pub signature: Vec<u8>,
}

impl Transaction {
    pub fn from_address(&self) -> Result<Address> {
        Address::from_public_key(&self.public_key)
    }

    pub fn signing_bytes(&self) -> Vec<u8> {
        let mut buf = Vec::new();
        buf.extend_from_slice(b"ICLD-TX-v1");
        put_str(&mut buf, &self.chain_id);
        buf.extend_from_slice(self.to.as_bytes());
        buf.extend_from_slice(&self.amount.to_le_bytes());
        buf.extend_from_slice(&self.fee.to_le_bytes());
        buf.extend_from_slice(&self.nonce.to_le_bytes());
        put_bytes(&mut buf, &self.public_key);
        buf
    }

    pub fn signed_bytes(&self) -> Vec<u8> {
        let mut buf = self.signing_bytes();
        put_bytes(&mut buf, &self.signature);
        buf
    }

    pub fn txid(&self) -> Hash256 {
        sha3_256(&self.signed_bytes())
    }

    pub fn verify_signature(&self) -> Result<()> {
        if self.fee < MIN_FEE {
            return Err(IcldError::FeeTooLow {
                fee: self.fee,
                min: MIN_FEE,
            });
        }
        if self.amount == 0 {
            return Err(IcldError::msg("amount must be positive"));
        }
        let from = self.from_address()?;
        if from == self.to {
            // Allowed, but still must verify. Self-sends are legal.
        }
        verify_ml_dsa(&self.public_key, &self.signing_bytes(), &self.signature)
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct BlockHeader {
    pub version: u32,
    pub height: u64,
    pub prev_hash: Hash256,
    pub merkle_root: Hash256,
    pub timestamp: u64,
    /// Big-endian 256-bit PoW target. Hash must be <= target.
    pub target: Hash256,
    pub nonce: u64,
    pub miner: Address,
}

impl BlockHeader {
    pub fn encode(&self) -> Vec<u8> {
        let mut buf = Vec::with_capacity(160);
        buf.extend_from_slice(b"ICLDBK01");
        buf.extend_from_slice(&self.version.to_le_bytes());
        buf.extend_from_slice(&self.height.to_le_bytes());
        buf.extend_from_slice(&self.prev_hash);
        buf.extend_from_slice(&self.merkle_root);
        buf.extend_from_slice(&self.timestamp.to_le_bytes());
        buf.extend_from_slice(&self.target);
        buf.extend_from_slice(&self.nonce.to_le_bytes());
        buf.extend_from_slice(self.miner.as_bytes());
        buf
    }

    pub fn hash(&self) -> Hash256 {
        sha3_256(&self.encode())
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Block {
    pub header: BlockHeader,
    pub transactions: Vec<Transaction>,
}

impl Block {
    pub fn hash(&self) -> Hash256 {
        self.header.hash()
    }

    pub fn compute_merkle(&self) -> Hash256 {
        let ids: Vec<Hash256> = self.transactions.iter().map(|t| t.txid()).collect();
        merkle_root(&ids)
    }

    pub fn genesis(params: &crate::params::ChainParams, target: Hash256) -> Self {
        let merkle_root = if params.genesis_message.is_empty() {
            merkle_root(&[])
        } else {
            sha3_256(params.genesis_message.as_bytes())
        };
        let header = BlockHeader {
            version: BLOCK_VERSION,
            height: 0,
            prev_hash: [0u8; 32],
            merkle_root,
            timestamp: params.genesis_timestamp,
            target,
            nonce: 0,
            miner: Address::zero(),
        };
        Self {
            header,
            transactions: vec![],
        }
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Account {
    pub balance: u128,
    pub nonce: u64,
}

fn put_str(buf: &mut Vec<u8>, s: &str) {
    let b = s.as_bytes();
    buf.extend_from_slice(&(b.len() as u16).to_le_bytes());
    buf.extend_from_slice(b);
}

fn put_bytes(buf: &mut Vec<u8>, b: &[u8]) {
    buf.extend_from_slice(&(b.len() as u32).to_le_bytes());
    buf.extend_from_slice(b);
}

pub fn now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}
