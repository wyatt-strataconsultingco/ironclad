use std::collections::HashMap;

use crate::crypto::Address;
use crate::error::{IcldError, Result};
use crate::hash::Hash256;
use crate::state::ChainState;
use crate::types::Transaction;

#[derive(Default)]
pub struct Mempool {
    txs: HashMap<Hash256, Transaction>,
}

impl Mempool {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn len(&self) -> usize {
        self.txs.len()
    }

    pub fn is_empty(&self) -> bool {
        self.txs.is_empty()
    }

    pub fn insert(
        &mut self,
        tx: Transaction,
        state: &ChainState,
        chain_id: &str,
    ) -> Result<Hash256> {
        if tx.chain_id != chain_id {
            return Err(IcldError::msg("wrong chain id"));
        }
        tx.verify_signature()?;
        let txid = tx.txid();
        if self.txs.contains_key(&txid) {
            return Ok(txid);
        }
        // Apply pending txs from the same sender in nonce order on a scratch state.
        let from = tx.from_address()?;
        let mut scratch = state.clone();
        let mut pending: Vec<&Transaction> = self
            .txs
            .values()
            .filter(|t| t.from_address().ok() == Some(from))
            .collect();
        pending.sort_by_key(|t| t.nonce);
        for p in pending {
            scratch.apply_tx(p)?;
        }
        scratch.apply_tx(&tx)?;
        self.txs.insert(txid, tx);
        Ok(txid)
    }

    pub fn remove_included(&mut self, txs: &[Transaction]) {
        for tx in txs {
            self.txs.remove(&tx.txid());
        }
    }

    pub fn revalidate(&mut self, state: &ChainState) {
        let mut keep = HashMap::new();
        let mut ordered: Vec<Transaction> = self.txs.values().cloned().collect();
        ordered.sort_by_key(|t| t.nonce);
        let mut scratch = state.clone();
        // Group by sender for sequential apply.
        ordered.sort_by(|a, b| {
            let fa = a.from_address().unwrap_or(Address::zero());
            let fb = b.from_address().unwrap_or(Address::zero());
            fa.cmp(&fb).then(a.nonce.cmp(&b.nonce))
        });
        for tx in ordered {
            let mut trial = scratch.clone();
            if trial.apply_tx(&tx).is_ok() {
                scratch = trial;
                keep.insert(tx.txid(), tx);
            }
        }
        self.txs = keep;
    }

    pub fn take_for_block(&self, limit: usize) -> Vec<Transaction> {
        let mut txs: Vec<Transaction> = self.txs.values().cloned().collect();
        txs.sort_by(|a, b| {
            let fa = a.from_address().unwrap_or(crate::crypto::Address::zero());
            let fb = b.from_address().unwrap_or(crate::crypto::Address::zero());
            fa.cmp(&fb).then(a.nonce.cmp(&b.nonce))
        });
        txs.truncate(limit);
        txs
    }

    pub fn contains(&self, txid: &Hash256) -> bool {
        self.txs.contains_key(txid)
    }

    /// Next nonce for `addr`, counting consecutive pending mempool transactions.
    pub fn next_nonce(&self, state: &ChainState, addr: &Address) -> u64 {
        let mut nonce = state.nonce(addr);
        loop {
            let pending = self
                .txs
                .values()
                .any(|tx| tx.from_address().ok().as_ref() == Some(addr) && tx.nonce == nonce);
            if pending {
                nonce = nonce.saturating_add(1);
            } else {
                return nonce;
            }
        }
    }
}
