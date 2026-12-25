use sha3::{Digest, Sha3_256};

pub type Hash256 = [u8; 32];

pub fn sha3_256(data: &[u8]) -> Hash256 {
    let mut hasher = Sha3_256::new();
    hasher.update(data);
    hasher.finalize().into()
}

pub fn blake3_256(data: &[u8]) -> Hash256 {
    *blake3::hash(data).as_bytes()
}

pub fn hash_hex(h: &Hash256) -> String {
    hex::encode(h)
}

pub fn parse_hash_hex(s: &str) -> Option<Hash256> {
    let bytes = hex::decode(s.trim_start_matches("0x")).ok()?;
    bytes.try_into().ok()
}

/// Merkle root over transaction ids. Empty list hashes to SHA3-256 of empty input.
pub fn merkle_root(txids: &[Hash256]) -> Hash256 {
    if txids.is_empty() {
        return sha3_256(&[]);
    }
    let mut layer: Vec<Hash256> = txids.to_vec();
    while layer.len() > 1 {
        if layer.len() % 2 == 1 {
            let last = *layer.last().unwrap();
            layer.push(last);
        }
        let mut next = Vec::with_capacity(layer.len() / 2);
        for pair in layer.chunks(2) {
            let mut buf = [0u8; 64];
            buf[..32].copy_from_slice(&pair[0]);
            buf[32..].copy_from_slice(&pair[1]);
            next.push(sha3_256(&buf));
        }
        layer = next;
    }
    layer[0]
}
