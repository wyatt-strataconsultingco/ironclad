use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use parking_lot::Mutex;
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::broadcast;

use crate::chain::Blockchain;
use crate::crypto::{Address, WalletFile, WalletKeys};
use crate::error::{IcldError, Result};
use crate::hash::Hash256;
use crate::mempool::Mempool;
use crate::p2p::{P2pMsg, SecureConn};
use crate::params::{ChainParams, MAX_TXS_PER_BLOCK};
use crate::peers::{PeerDir, PeerTable};
use crate::types::{Block, Transaction};

pub type SharedNode = Arc<Mutex<NodeInner>>;

pub struct NodeConfig {
    pub params: ChainParams,
    pub data_dir: PathBuf,
    pub rpc_addr: SocketAddr,
    pub p2p_addr: SocketAddr,
    pub peers: Vec<String>,
    pub seeds: Vec<String>,
    pub mine: bool,
    pub miner: Option<Address>,
}

pub struct NodeInner {
    pub chain: Blockchain,
    pub mempool: Mempool,
    pub mining: bool,
    pub miner: Option<Address>,
    pub p2p_addr: String,
    pub peer_count: usize,
    pub peers: PeerTable,
    pub node_id: [u8; 32],
    pub outbound: broadcast::Sender<P2pMsg>,
}

impl NodeInner {
    pub fn submit_tx(&mut self, tx: Transaction) -> Result<Hash256> {
        let txid = tx.txid();
        if self.mempool.contains(&txid) || self.chain.find_tx(&txid).is_some() {
            return Err(IcldError::msg("transaction already known"));
        }
        self.mempool
            .insert(tx.clone(), self.chain.state(), &self.chain.params.chain_id)?;
        let _ = self.outbound.send(P2pMsg::NewTx(tx));
        Ok(txid)
    }

    fn on_block(&mut self, block: Block) -> Result<Hash256> {
        let hash = self.chain.add_block(block.clone())?;
        self.mempool.remove_included(&block.transactions);
        self.mempool.revalidate(self.chain.state());
        let _ = self.outbound.send(P2pMsg::NewBlock(block));
        Ok(hash)
    }
}

pub struct NodeHandle {
    pub inner: SharedNode,
    pub rpc_addr: SocketAddr,
    pub p2p_addr: SocketAddr,
    shutdown: broadcast::Sender<()>,
}

impl NodeHandle {
    pub fn shutdown(&self) {
        let _ = self.shutdown.send(());
    }
}

pub async fn start(cfg: NodeConfig) -> anyhow::Result<NodeHandle> {
    let chain = Blockchain::open(cfg.params.clone(), Some(&cfg.data_dir))?;
    let (outbound, _) = broadcast::channel(256);
    let mut node_id = [0u8; 32];
    rand::RngCore::fill_bytes(&mut rand::rngs::OsRng, &mut node_id);
    let inner = Arc::new(Mutex::new(NodeInner {
        chain,
        mempool: Mempool::new(),
        mining: cfg.mine,
        miner: cfg.miner,
        p2p_addr: cfg.p2p_addr.to_string(),
        peer_count: 0,
        peers: PeerTable::new(),
        node_id,
        outbound: outbound.clone(),
    }));

    let rpc_listener = tokio::net::TcpListener::bind(cfg.rpc_addr).await?;
    let rpc_addr = rpc_listener.local_addr()?;
    let p2p_listener = TcpListener::bind(cfg.p2p_addr).await?;
    let p2p_addr = p2p_listener.local_addr()?;
    {
        let mut n = inner.lock();
        n.p2p_addr = p2p_addr.to_string();
    }

    let (shutdown, _) = broadcast::channel(8);

    // RPC
    {
        let node = inner.clone();
        let mut stop = shutdown.subscribe();
        tokio::spawn(async move {
            let app = crate::rpc::router(node);
            tokio::select! {
                res = axum::serve(rpc_listener, app) => {
                    if let Err(e) = res {
                        tracing::error!("rpc server: {e}");
                    }
                }
                _ = stop.recv() => {}
            }
        });
    }

    // P2P accept
    {
        let node = inner.clone();
        let mut stop = shutdown.subscribe();
        tokio::spawn(async move {
            loop {
                tokio::select! {
                    acc = p2p_listener.accept() => {
                        match acc {
                            Ok((stream, addr)) => {
                                let key = addr.to_string();
                                {
                                    let mut n = node.lock();
                                    if !n.peers.try_reserve_inbound(&key) {
                                        tracing::debug!("reject inbound {addr}: duplicate or inbound cap");
                                        continue;
                                    }
                                    n.peer_count = n.peers.total();
                                }
                                tracing::info!("inbound peer {addr}");
                                let node = node.clone();
                                tokio::spawn(async move {
                                    if let Err(e) = handle_peer(node, stream, false, key).await {
                                        tracing::warn!("peer {addr} closed: {e}");
                                    }
                                });
                            }
                            Err(e) => tracing::warn!("accept: {e}"),
                        }
                    }
                    _ = stop.recv() => break,
                }
            }
        });
    }

    // Dial configured peers and DNS/static seeds. Seeds are re-resolved on each pass.
    let mut dial = cfg.peers.clone();
    dial.extend(cfg.seeds.clone());
    if !dial.is_empty() {
        let node = inner.clone();
        let mut stop = shutdown.subscribe();
        tokio::spawn(async move {
            loop {
                tokio::select! {
                    _ = stop.recv() => break,
                    _ = tokio::time::sleep(Duration::from_secs(2)) => {}
                }
                let resolved = crate::config::resolve_endpoints(&dial);
                for peer in resolved {
                    {
                        let mut n = node.lock();
                        if !n.peers.try_reserve_outbound(&peer) {
                            continue;
                        }
                        n.peer_count = n.peers.total();
                    }
                    let node = node.clone();
                    tokio::spawn(async move {
                        match tokio::time::timeout(
                            Duration::from_secs(5),
                            TcpStream::connect(&peer),
                        )
                        .await
                        {
                            Ok(Ok(stream)) => {
                                tracing::info!("connected to peer {peer}");
                                if let Err(e) = handle_peer(node, stream, true, peer.clone()).await
                                {
                                    tracing::warn!("peer {peer} error: {e}");
                                }
                            }
                            Ok(Err(e)) => {
                                tracing::debug!("dial {peer}: {e}");
                                release_peer(&node, &peer, PeerDir::Outbound, None);
                            }
                            Err(_) => {
                                tracing::debug!("dial {peer}: timed out");
                                release_peer(&node, &peer, PeerDir::Outbound, None);
                            }
                        }
                    });
                }
                tokio::time::sleep(Duration::from_secs(20)).await;
            }
        });
    }

    // Miner
    if cfg.mine {
        let miner = cfg
            .miner
            .ok_or_else(|| anyhow::anyhow!("--mine requires a miner address or wallet"))?;
        let node = inner.clone();
        let mut stop = shutdown.subscribe();
        tokio::spawn(async move {
            tracing::info!("mining to {miner}");
            loop {
                tokio::select! {
                    _ = stop.recv() => break,
                    _ = tokio::task::yield_now() => {}
                }
                let (tip_hash, txs, chain_for_mine) = {
                    let n = node.lock();
                    (
                        n.chain.tip_hash(),
                        n.mempool.take_for_block(MAX_TXS_PER_BLOCK),
                        n.chain.clone(),
                    )
                };
                let mined = tokio::task::spawn_blocking(move || {
                    chain_for_mine.mine_block(miner, txs, 2_000_000)
                })
                .await
                .unwrap_or_else(|e| Err(crate::error::IcldError::msg(e.to_string())));
                match mined {
                    Ok(block) => {
                        let height = block.header.height;
                        let hash = block.hash();
                        let mut n = node.lock();
                        if n.chain.tip_hash() != tip_hash {
                            tracing::debug!("tip moved while mining; dropping candidate");
                            continue;
                        }
                        match n.on_block(block) {
                            Ok(_) => tracing::info!(
                                "mined block {height} {}",
                                crate::hash::hash_hex(&hash)
                            ),
                            Err(e) => tracing::warn!("rejected own block: {e}"),
                        }
                    }
                    Err(_) => {
                        tokio::time::sleep(Duration::from_millis(20)).await;
                    }
                }
            }
        });
    }

    tracing::info!(
        "Ironclad node chain={} rpc={} p2p={}",
        cfg.params.chain_id,
        rpc_addr,
        p2p_addr
    );

    Ok(NodeHandle {
        inner,
        rpc_addr,
        p2p_addr,
        shutdown,
    })
}

fn release_peer(node: &SharedNode, addr: &str, dir: PeerDir, node_id: Option<[u8; 32]>) {
    let mut n = node.lock();
    n.peers.release(addr, dir, node_id);
    n.peer_count = n.peers.total();
}

async fn handle_peer(
    node: SharedNode,
    stream: TcpStream,
    initiator: bool,
    addr: String,
) -> Result<()> {
    let dir = if initiator {
        PeerDir::Outbound
    } else {
        PeerDir::Inbound
    };
    let mut registered_id = None;
    let result = handle_peer_inner(&node, stream, initiator, &mut registered_id).await;
    release_peer(&node, &addr, dir, registered_id);
    result
}

async fn handle_peer_inner(
    node: &SharedNode,
    stream: TcpStream,
    initiator: bool,
    registered_id: &mut Option<[u8; 32]>,
) -> Result<()> {
    let mut conn = if initiator {
        SecureConn::initiator(stream).await?
    } else {
        SecureConn::responder(stream).await?
    };

    let hello = {
        let n = node.lock();
        P2pMsg::Hello {
            chain_id: n.chain.params.chain_id.clone(),
            genesis: n.chain.genesis_hash(),
            height: n.chain.height(),
            tip: n.chain.tip_hash(),
            node_id: n.node_id,
        }
    };
    conn.send(&hello).await?;

    let mut outbound = {
        let n = node.lock();
        n.outbound.subscribe()
    };

    peer_loop(node, &mut conn, &mut outbound, registered_id).await
}

async fn peer_loop(
    node: &SharedNode,
    conn: &mut SecureConn,
    outbound: &mut broadcast::Receiver<P2pMsg>,
    registered_id: &mut Option<[u8; 32]>,
) -> Result<()> {
    loop {
        tokio::select! {
            msg = conn.recv() => {
                let msg = msg?;
                handle_p2p(node, conn, msg, registered_id).await?;
            }
            out = outbound.recv() => {
                match out {
                    Ok(msg) => conn.send(&msg).await?,
                    Err(broadcast::error::RecvError::Lagged(_)) => {}
                    Err(_) => break,
                }
            }
        }
    }
    Ok(())
}

async fn handle_p2p(
    node: &SharedNode,
    conn: &mut SecureConn,
    msg: P2pMsg,
    registered_id: &mut Option<[u8; 32]>,
) -> Result<()> {
    match msg {
        P2pMsg::Hello {
            chain_id,
            genesis,
            height,
            tip,
            node_id,
        } => {
            let (our_chain, our_genesis, our_height, our_tip, our_id) = {
                let n = node.lock();
                (
                    n.chain.params.chain_id.clone(),
                    n.chain.genesis_hash(),
                    n.chain.height(),
                    n.chain.tip_hash(),
                    n.node_id,
                )
            };
            if chain_id != our_chain || genesis != our_genesis {
                return Err(IcldError::msg("peer is on a different chain"));
            }
            if node_id == our_id {
                return Err(IcldError::msg("refusing connection to self"));
            }
            if registered_id.is_none() {
                let mut n = node.lock();
                if !n.peers.try_register_node_id(node_id) {
                    return Err(IcldError::msg("peer already connected"));
                }
                *registered_id = Some(node_id);
            }
            if height > our_height || (height == our_height && tip != our_tip) {
                // Pull from genesis+1 so a competing fork can be indexed and reorged.
                let from = if tip != our_tip && height <= our_height {
                    1
                } else {
                    our_height + 1
                };
                conn.send(&P2pMsg::GetBlocks {
                    from_height: from,
                    max: 64,
                })
                .await?;
            }
        }
        P2pMsg::GetBlocks { from_height, max } => {
            let blocks = {
                let n = node.lock();
                let mut out = Vec::new();
                let mut h = from_height;
                while out.len() < max as usize {
                    match n.chain.get_block_by_height(h) {
                        Some(b) => out.push(b.clone()),
                        None => break,
                    }
                    h += 1;
                }
                out
            };
            if !blocks.is_empty() {
                conn.send(&P2pMsg::Blocks(blocks)).await?;
            }
        }
        P2pMsg::Blocks(blocks) => {
            let mut need_more = false;
            let mut next = 0u64;
            {
                let mut n = node.lock();
                let batch = blocks.len();
                for block in blocks {
                    next = block.header.height + 1;
                    if let Err(e) = n.chain.add_block(block.clone()) {
                        tracing::debug!("sync block rejected: {e}");
                    } else {
                        n.mempool.remove_included(&block.transactions);
                    }
                }
                let state = n.chain.state().clone();
                n.mempool.revalidate(&state);
                if batch == 64 {
                    need_more = true;
                }
            }
            if need_more {
                conn.send(&P2pMsg::GetBlocks {
                    from_height: next,
                    max: 64,
                })
                .await?;
            }
        }
        P2pMsg::NewBlock(block) => {
            let request_from = {
                let mut n = node.lock();
                if n.chain.get_block(&block.hash()).is_none() {
                    if let Err(e) = n.on_block(block) {
                        tracing::debug!("new block rejected: {e}");
                        Some(n.chain.height() + 1)
                    } else {
                        None
                    }
                } else {
                    None
                }
            };
            if request_from.is_some() {
                conn.send(&P2pMsg::GetBlocks {
                    from_height: 1,
                    max: 64,
                })
                .await?;
            }
        }
        P2pMsg::NewTx(tx) => {
            let mut n = node.lock();
            let _ = n.submit_tx(tx);
        }
        P2pMsg::Ping => conn.send(&P2pMsg::Pong).await?,
        P2pMsg::Pong => {}
    }
    Ok(())
}

pub fn load_miner_wallet(path: &str) -> anyhow::Result<Address> {
    let data = std::fs::read_to_string(path)?;
    let file: WalletFile = serde_json::from_str(&data)?;
    Ok(file.keys()?.address())
}

pub fn generate_wallet_file(path: &str) -> anyhow::Result<WalletKeys> {
    let keys = WalletKeys::generate();
    let file = WalletFile::from_keys(&keys);
    if let Some(parent) = std::path::Path::new(path).parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(path, serde_json::to_string_pretty(&file)?)?;
    Ok(keys)
}
