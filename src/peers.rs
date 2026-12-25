//! Connected-peer tracking and connection caps.

use std::collections::HashSet;

/// Maximum simultaneous outbound dials.
pub const MAX_OUTBOUND_PEERS: usize = 16;
/// Maximum simultaneous inbound peers.
pub const MAX_INBOUND_PEERS: usize = 64;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PeerDir {
    Inbound,
    Outbound,
}

#[derive(Debug, Default)]
pub struct PeerTable {
    outbound_addrs: HashSet<String>,
    inbound_addrs: HashSet<String>,
    node_ids: HashSet<[u8; 32]>,
    outbound: usize,
    inbound: usize,
}

impl PeerTable {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn outbound_count(&self) -> usize {
        self.outbound
    }

    pub fn inbound_count(&self) -> usize {
        self.inbound
    }

    pub fn total(&self) -> usize {
        self.outbound + self.inbound
    }

    pub fn is_connected_addr(&self, addr: &str) -> bool {
        self.outbound_addrs.contains(addr) || self.inbound_addrs.contains(addr)
    }

    pub fn has_node_id(&self, id: &[u8; 32]) -> bool {
        self.node_ids.contains(id)
    }

    /// Reserve an outbound slot for `addr`. Returns false if already connected
    /// or the outbound cap is reached.
    pub fn try_reserve_outbound(&mut self, addr: &str) -> bool {
        if self.outbound >= MAX_OUTBOUND_PEERS {
            return false;
        }
        if self.is_connected_addr(addr) {
            return false;
        }
        self.outbound_addrs.insert(addr.to_string());
        self.outbound += 1;
        true
    }

    /// Reserve an inbound slot for `addr`.
    pub fn try_reserve_inbound(&mut self, addr: &str) -> bool {
        if self.inbound >= MAX_INBOUND_PEERS {
            return false;
        }
        if self.is_connected_addr(addr) {
            return false;
        }
        self.inbound_addrs.insert(addr.to_string());
        self.inbound += 1;
        true
    }

    /// Record a remote node id after Hello. Returns false if this id is already connected.
    pub fn try_register_node_id(&mut self, id: [u8; 32]) -> bool {
        self.node_ids.insert(id)
    }

    pub fn release(&mut self, addr: &str, dir: PeerDir, node_id: Option<[u8; 32]>) {
        match dir {
            PeerDir::Outbound => {
                if self.outbound_addrs.remove(addr) {
                    self.outbound = self.outbound.saturating_sub(1);
                }
            }
            PeerDir::Inbound => {
                if self.inbound_addrs.remove(addr) {
                    self.inbound = self.inbound.saturating_sub(1);
                }
            }
        }
        if let Some(id) = node_id {
            self.node_ids.remove(&id);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn skips_duplicate_addresses_and_caps_outbound() {
        let mut t = PeerTable::new();
        assert!(t.try_reserve_outbound("127.0.0.1:30333"));
        assert!(!t.try_reserve_outbound("127.0.0.1:30333"));
        for i in 0..(MAX_OUTBOUND_PEERS - 1) {
            assert!(t.try_reserve_outbound(&format!("10.0.0.{i}:30333")));
        }
        assert!(!t.try_reserve_outbound("10.0.1.1:30333"));
        assert_eq!(t.outbound_count(), MAX_OUTBOUND_PEERS);
        t.release("127.0.0.1:30333", PeerDir::Outbound, None);
        assert!(t.try_reserve_outbound("10.0.1.1:30333"));
    }

    #[test]
    fn dedupes_node_ids_and_caps_inbound() {
        let mut t = PeerTable::new();
        let id = [7u8; 32];
        assert!(t.try_reserve_inbound("1.1.1.1:40000"));
        assert!(t.try_register_node_id(id));
        assert!(!t.try_register_node_id(id));
        for i in 0..(MAX_INBOUND_PEERS - 1) {
            assert!(t.try_reserve_inbound(&format!("2.2.2.2:{}", 40001 + i)));
        }
        assert!(!t.try_reserve_inbound("3.3.3.3:50000"));
        assert_eq!(t.inbound_count(), MAX_INBOUND_PEERS);
    }
}
