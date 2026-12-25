use std::collections::HashMap;

use crate::crypto::Address;
use crate::error::{IcldError, Result};
use crate::params::{block_reward, MAX_SUPPLY, MAX_TXS_PER_BLOCK};
use crate::types::{Account, Block, Transaction};

#[derive(Clone, Debug, Default)]
pub struct ChainState {
    pub accounts: HashMap<Address, Account>,
    pub issued: u128,
}

impl ChainState {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn account(&self, addr: &Address) -> Account {
        self.accounts.get(addr).cloned().unwrap_or_default()
    }

    pub fn balance(&self, addr: &Address) -> u128 {
        self.account(addr).balance
    }

    pub fn nonce(&self, addr: &Address) -> u64 {
        self.account(addr).nonce
    }

    /// Apply a user transaction. Fees stay unallocated until the block payout.
    pub fn apply_tx(&mut self, tx: &Transaction) -> Result<()> {
        tx.verify_signature()?;
        let from = tx.from_address()?;
        let mut sender = self.account(&from);
        if sender.nonce != tx.nonce {
            return Err(IcldError::BadNonce {
                expected: sender.nonce,
                got: tx.nonce,
            });
        }
        let total = tx
            .amount
            .checked_add(tx.fee)
            .ok_or_else(|| IcldError::msg("amount overflow"))?;
        if sender.balance < total {
            return Err(IcldError::InsufficientFunds);
        }
        sender.balance -= total;
        sender.nonce += 1;
        self.accounts.insert(from, sender);

        let mut recv = self.account(&tx.to);
        recv.balance = recv
            .balance
            .checked_add(tx.amount)
            .ok_or_else(|| IcldError::msg("balance overflow"))?;
        self.accounts.insert(tx.to, recv);
        Ok(())
    }

    pub fn apply_block_body(&mut self, block: &Block) -> Result<u128> {
        if block.transactions.len() > MAX_TXS_PER_BLOCK {
            return Err(IcldError::InvalidBlock("too many transactions".into()));
        }
        let miner = block.header.miner;
        let mut fees = 0u128;
        for tx in &block.transactions {
            self.apply_tx(tx)?;
            fees = fees
                .checked_add(tx.fee)
                .ok_or_else(|| IcldError::msg("fee overflow"))?;
        }
        let subsidy = block_reward(block.header.height);
        let payout = subsidy
            .checked_add(fees)
            .ok_or_else(|| IcldError::msg("reward overflow"))?;
        if payout > 0 {
            if miner == Address::zero() {
                return Err(IcldError::InvalidBlock("miner address required".into()));
            }
            let mut m = self.account(&miner);
            m.balance = m
                .balance
                .checked_add(payout)
                .ok_or_else(|| IcldError::msg("miner balance overflow"))?;
            self.accounts.insert(miner, m);
            self.issued = self.issued.saturating_add(subsidy);
            if self.issued > MAX_SUPPLY {
                return Err(IcldError::InvalidBlock("supply cap exceeded".into()));
            }
        }
        Ok(fees)
    }
}
