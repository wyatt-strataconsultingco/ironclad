use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{BufReader, BufWriter, Read, Write};
use std::path::{Path, PathBuf};

use crate::consensus::{check_pow, next_target_with_rules, target_from_zero_bits, work_for_target};
use crate::crypto::Address;
use crate::error::{IcldError, Result};
use crate::hash::Hash256;
use crate::params::{ChainParams, MAX_FUTURE_SECS};
use crate::state::ChainState;
use crate::types::{now_secs, Block, Transaction};

#[derive(Clone)]
struct BlockIndex {
    block: Block,
    work: u128,
    state: ChainState,
}

#[derive(Clone)]
pub struct Blockchain {
    pub params: ChainParams,
    blocks: HashMap<Hash256, BlockIndex>,
    by_height: HashMap<u64, Hash256>,
    tip: Hash256,
    data_dir: Option<PathBuf>,
}

impl Blockchain {
    pub fn open(params: ChainParams, data_dir: Option<&Path>) -> Result<Self> {
        let mut chain = Self {
            params: params.clone(),
            blocks: HashMap::new(),
            by_height: HashMap::new(),
            tip: [0u8; 32],
            data_dir: data_dir.map(|p| p.to_path_buf()),
        };
        if let Some(dir) = data_dir {
            fs::create_dir_all(dir)?;
        }
        if let Some(loaded) = chain.try_load()? {
            return Ok(loaded);
        }
        let genesis = Block::genesis(&params, target_from_zero_bits(params.initial_zero_bits));
        chain.insert_genesis(genesis)?;
        chain.persist()?;
        Ok(chain)
    }

    fn try_load(&mut self) -> Result<Option<Blockchain>> {
        let Some(dir) = &self.data_dir else {
            return Ok(None);
        };
        let path = dir.join("chain.bin");
        if !path.exists() {
            return Ok(None);
        }
        let mut file = BufReader::new(File::open(&path)?);
        let mut len_buf = [0u8; 8];
        let mut blocks = Vec::new();
        loop {
            match file.read_exact(&mut len_buf) {
                Ok(()) => {}
                Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => break,
                Err(e) => return Err(e.into()),
            }
            let len = u64::from_le_bytes(len_buf) as usize;
            if len > 16 * 1024 * 1024 {
                return Err(IcldError::msg("corrupt chain file"));
            }
            let mut buf = vec![0u8; len];
            file.read_exact(&mut buf)?;
            let block: Block =
                bincode::deserialize(&buf).map_err(|e| IcldError::Codec(e.to_string()))?;
            blocks.push(block);
        }
        if blocks.is_empty() {
            return Ok(None);
        }
        let mut chain = Blockchain {
            params: self.params.clone(),
            blocks: HashMap::new(),
            by_height: HashMap::new(),
            tip: [0u8; 32],
            data_dir: self.data_dir.clone(),
        };
        chain.insert_genesis(blocks[0].clone())?;
        for block in blocks.into_iter().skip(1) {
            chain.add_block(block)?;
        }
        Ok(Some(chain))
    }

    fn persist(&self) -> Result<()> {
        let Some(dir) = &self.data_dir else {
            return Ok(());
        };
        let path = dir.join("chain.bin");
        let tmp = dir.join("chain.bin.tmp");
        let mut file = BufWriter::new(File::create(&tmp)?);
        let mut height = 0u64;
        while let Some(hash) = self.by_height.get(&height) {
            let block = &self.blocks.get(hash).unwrap().block;
            let bytes = bincode::serialize(block).map_err(|e| IcldError::Codec(e.to_string()))?;
            file.write_all(&(bytes.len() as u64).to_le_bytes())?;
            file.write_all(&bytes)?;
            height += 1;
        }
        file.flush()?;
        fs::rename(tmp, path)?;
        Ok(())
    }

    fn insert_genesis(&mut self, genesis: Block) -> Result<()> {
        if genesis.header.height != 0 {
            return Err(IcldError::InvalidBlock("genesis height".into()));
        }
        if genesis.header.prev_hash != [0u8; 32] {
            return Err(IcldError::InvalidBlock("genesis prev".into()));
        }
        if !genesis.transactions.is_empty() {
            return Err(IcldError::InvalidBlock("genesis must be empty".into()));
        }
        let expected_genesis = Block::genesis(
            &self.params,
            target_from_zero_bits(self.params.initial_zero_bits),
        );
        if genesis.hash() != expected_genesis.hash() {
            return Err(IcldError::InvalidBlock(
                "genesis does not match chain params".into(),
            ));
        }
        let hash = genesis.hash();
        let work = work_for_target(&genesis.header.target);
        self.blocks.insert(
            hash,
            BlockIndex {
                block: genesis,
                work,
                state: ChainState::new(),
            },
        );
        self.by_height.insert(0, hash);
        self.tip = hash;
        Ok(())
    }

    pub fn tip_hash(&self) -> Hash256 {
        self.tip
    }

    pub fn height(&self) -> u64 {
        self.tip_block().header.height
    }

    pub fn tip_block(&self) -> &Block {
        &self.blocks.get(&self.tip).unwrap().block
    }

    pub fn state(&self) -> &ChainState {
        &self.blocks.get(&self.tip).unwrap().state
    }

    pub fn get_block_by_height(&self, height: u64) -> Option<&Block> {
        let hash = self.by_height.get(&height)?;
        Some(&self.blocks.get(hash)?.block)
    }

    pub fn get_block(&self, hash: &Hash256) -> Option<&Block> {
        Some(&self.blocks.get(hash)?.block)
    }

    pub fn genesis_hash(&self) -> Hash256 {
        *self.by_height.get(&0).unwrap()
    }

    pub fn expected_target_for_next(&self) -> Hash256 {
        let tip = self.tip_block();
        let child_ts = now_secs().max(tip.header.timestamp);
        self.expected_target_after(tip, child_ts)
    }

    fn window_start_timestamp(&self, parent: &Block) -> Result<u64> {
        let parent_height = parent.header.height;
        let window_start_height = parent_height
            .saturating_sub(crate::params::DIFFICULTY_WINDOW - 1)
            .max(1);
        let mut window_ts = parent.header.timestamp;
        if parent_height >= 1 {
            let mut h = parent.clone();
            while h.header.height > window_start_height {
                h = self
                    .blocks
                    .get(&h.header.prev_hash)
                    .ok_or(IcldError::UnknownParent)?
                    .block
                    .clone();
            }
            window_ts = h.header.timestamp;
        }
        Ok(window_ts)
    }

    fn expected_target_after(&self, parent: &Block, child_timestamp: u64) -> Hash256 {
        let window_ts = self
            .window_start_timestamp(parent)
            .unwrap_or(parent.header.timestamp);
        next_target_with_rules(
            parent.header.height,
            &parent.header.target,
            window_ts,
            parent.header.timestamp,
            child_timestamp,
            self.params.target_block_time_secs,
            self.params.retarget_clamp,
            self.params.emergency_ease_multiple,
            self.params.hardest_target.as_ref(),
            self.params.easiest_target.as_ref(),
        )
    }

    pub fn validate_tx_against_tip(&self, tx: &Transaction) -> Result<()> {
        if tx.chain_id != self.params.chain_id {
            return Err(IcldError::msg("wrong chain id"));
        }
        tx.verify_signature()?;
        // Simulate against a clone of tip state, including mempool? Caller handles mempool nonces.
        let mut state = self.state().clone();
        state.apply_tx(tx)
    }

    pub fn add_block(&mut self, block: Block) -> Result<Hash256> {
        let hash = self.validate_and_index(block)?;
        self.persist()?;
        Ok(hash)
    }

    fn validate_and_index(&mut self, block: Block) -> Result<Hash256> {
        let hash = block.hash();
        if self.blocks.contains_key(&hash) {
            return Ok(hash);
        }
        if block.header.version != crate::params::BLOCK_VERSION {
            return Err(IcldError::InvalidBlock("bad version".into()));
        }
        let parent = self
            .blocks
            .get(&block.header.prev_hash)
            .ok_or(IcldError::UnknownParent)?;
        if block.header.height != parent.block.header.height + 1 {
            return Err(IcldError::InvalidBlock("bad height".into()));
        }
        if block.header.timestamp < parent.block.header.timestamp {
            return Err(IcldError::InvalidBlock("timestamp before parent".into()));
        }
        if block.header.timestamp > now_secs().saturating_add(MAX_FUTURE_SECS) {
            return Err(IcldError::InvalidBlock(
                "timestamp too far in the future".into(),
            ));
        }
        if block.compute_merkle() != block.header.merkle_root {
            return Err(IcldError::InvalidBlock("merkle mismatch".into()));
        }
        if block.header.height > 0 && !check_pow(&block.header) {
            return Err(IcldError::InvalidPow);
        }
        let expected_target = self.expected_target_after(&parent.block, block.header.timestamp);
        if block.header.target != expected_target {
            return Err(IcldError::InvalidBlock(
                "unexpected difficulty target".into(),
            ));
        }
        for tx in &block.transactions {
            if tx.chain_id != self.params.chain_id {
                return Err(IcldError::InvalidBlock("tx chain id".into()));
            }
        }

        let mut state = parent.state.clone();
        state.apply_block_body(&block)?;
        let work = parent
            .work
            .saturating_add(work_for_target(&block.header.target));
        let height = block.header.height;
        self.blocks.insert(hash, BlockIndex { block, work, state });

        let tip_work = self.blocks.get(&self.tip).unwrap().work;
        if work > tip_work || (work == tip_work && hash < self.tip) {
            self.rebuild_canonical(hash);
        }
        let _ = height;
        Ok(hash)
    }

    fn rebuild_canonical(&mut self, new_tip: Hash256) {
        self.by_height.clear();
        let mut cursor = new_tip;
        loop {
            let idx = self.blocks.get(&cursor).unwrap();
            self.by_height.insert(idx.block.header.height, cursor);
            if idx.block.header.height == 0 {
                break;
            }
            cursor = idx.block.header.prev_hash;
        }
        self.tip = new_tip;
    }

    pub fn mine_block(
        &self,
        miner: Address,
        mut txs: Vec<Transaction>,
        max_tries: u64,
    ) -> Result<Block> {
        let tip = self.tip_block().clone();
        let timestamp = now_secs().max(tip.header.timestamp);
        let target = self.expected_target_after(&tip, timestamp);
        // Drop txs that no longer apply, keep order.
        let mut state = self.state().clone();
        let mut included = Vec::new();
        for tx in txs.drain(..) {
            if included.len() >= crate::params::MAX_TXS_PER_BLOCK {
                break;
            }
            if state.apply_tx(&tx).is_ok() {
                included.push(tx);
            }
        }
        let merkle = {
            let ids: Vec<_> = included.iter().map(|t| t.txid()).collect();
            crate::hash::merkle_root(&ids)
        };
        let mut header = crate::types::BlockHeader {
            version: crate::params::BLOCK_VERSION,
            height: tip.header.height + 1,
            prev_hash: tip.hash(),
            merkle_root: merkle,
            timestamp,
            target,
            nonce: 0,
            miner,
        };
        for nonce in 0..max_tries {
            header.nonce = nonce;
            if check_pow(&header) {
                return Ok(Block {
                    header,
                    transactions: included,
                });
            }
        }
        Err(IcldError::msg("mining did not find a nonce"))
    }

    pub fn address_history(&self, addr: &Address, limit: usize) -> Vec<serde_json::Value> {
        let mut out = Vec::new();
        let mut height = self.height();
        loop {
            if let Some(block) = self.get_block_by_height(height) {
                if height > 0 && block.header.miner == *addr {
                    out.push(serde_json::json!({
                        "kind": "coinbase",
                        "height": height,
                        "txid": "",
                        "amount": crate::params::block_reward(height).to_string(),
                        "counterparty": "",
                    }));
                }
                for tx in block.transactions.iter().rev() {
                    let from = tx.from_address().ok();
                    if tx.to == *addr || from == Some(*addr) {
                        out.push(serde_json::json!({
                            "kind": "transfer",
                            "height": height,
                            "txid": crate::hash::hash_hex(&tx.txid()),
                            "amount": tx.amount.to_string(),
                            "fee": tx.fee.to_string(),
                            "from": from.map(|a| a.to_string()).unwrap_or_default(),
                            "to": tx.to.to_string(),
                        }));
                    }
                    if out.len() >= limit {
                        return out;
                    }
                }
                if out.len() >= limit {
                    return out;
                }
            }
            if height == 0 {
                break;
            }
            height -= 1;
        }
        out
    }

    pub fn find_tx(&self, txid: &Hash256) -> Option<(u64, Transaction)> {
        let mut height = 0u64;
        loop {
            let block = self.get_block_by_height(height)?;
            for tx in &block.transactions {
                if tx.txid() == *txid {
                    return Some((height, tx.clone()));
                }
            }
            height += 1;
            if height > self.height() {
                return None;
            }
        }
    }
}
