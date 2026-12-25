use std::net::SocketAddr;
use std::path::PathBuf;

use clap::Parser;
use ironclad::config::{default_seeds_for, NodeFileConfig};
use ironclad::crypto::Address;
use ironclad::node::{load_miner_wallet, start, NodeConfig};
use ironclad::params::ChainParams;

#[derive(Parser, Debug)]
#[command(
    name = "icld-node",
    about = "Ironclad (ICLD) full node — TESTNET ONLY, UNAUDITED"
)]
struct Args {
    /// Optional TOML config file. CLI flags override file values.
    #[arg(long)]
    config: Option<PathBuf>,
    /// Chain preset: dev, testnet, or icld-testnet-1
    #[arg(long)]
    chain: Option<String>,
    /// Data directory
    #[arg(long)]
    data_dir: Option<PathBuf>,
    /// JSON-RPC listen address
    #[arg(long)]
    rpc: Option<SocketAddr>,
    /// P2P listen address
    #[arg(long)]
    p2p: Option<SocketAddr>,
    /// Comma-separated peer host:port list
    #[arg(long)]
    peers: Option<String>,
    /// Comma-separated seed nodes (host:port or DNS names)
    #[arg(long)]
    seeds: Option<String>,
    /// Enable mining
    #[arg(long)]
    mine: bool,
    /// Miner payout address (icld1...)
    #[arg(long)]
    miner_address: Option<String>,
    /// Wallet file whose address receives mining rewards
    #[arg(long)]
    miner_wallet: Option<PathBuf>,
    /// Override initial PoW leading-zero bits (dev/test only)
    #[arg(long)]
    zero_bits: Option<u32>,
}

fn split_list(value: Option<String>) -> Vec<String> {
    value
        .unwrap_or_default()
        .split(',')
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect()
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()),
        )
        .init();

    let args = Args::parse();
    let file = if let Some(path) = &args.config {
        NodeFileConfig::load(path)?
    } else {
        NodeFileConfig::default()
    };

    let chain_name = args
        .chain
        .clone()
        .or(file.chain.clone())
        .unwrap_or_else(|| "dev".into());
    let mut params = ChainParams::from_name(&chain_name).ok_or_else(|| {
        anyhow::anyhow!("unknown chain {chain_name}; use dev, testnet, or icld-testnet-1")
    })?;
    if let Some(bits) = args.zero_bits {
        params.initial_zero_bits = bits;
        params.hardest_target = None;
        params.easiest_target = None;
    }

    let data_dir = args
        .data_dir
        .clone()
        .or(file.data_dir.clone())
        .unwrap_or_else(|| PathBuf::from("./data"));
    let rpc: SocketAddr = args
        .rpc
        .or_else(|| file.rpc.as_deref().and_then(|s| s.parse().ok()))
        .unwrap_or_else(|| "127.0.0.1:8545".parse().unwrap());
    let p2p: SocketAddr = args
        .p2p
        .or_else(|| file.p2p.as_deref().and_then(|s| s.parse().ok()))
        .unwrap_or_else(|| "0.0.0.0:30333".parse().unwrap());

    let mine = args.mine || file.mine.unwrap_or(false);
    params.mine = mine;

    let miner_wallet = args.miner_wallet.clone().or(file.miner_wallet.clone());
    let miner_address = args.miner_address.clone().or(file.miner_address.clone());
    let miner = if let Some(path) = &miner_wallet {
        Some(load_miner_wallet(path.to_str().unwrap())?)
    } else if let Some(addr) = &miner_address {
        Some(Address::parse(addr)?)
    } else {
        None
    };

    if mine && miner.is_none() {
        anyhow::bail!("mining requires --miner-wallet or --miner-address");
    }

    let mut peers = split_list(args.peers.clone());
    if peers.is_empty() {
        peers = file.peers.clone();
    }
    let mut seeds = split_list(args.seeds.clone());
    if seeds.is_empty() {
        seeds = file.seeds.clone();
    }
    if seeds.is_empty() {
        seeds = default_seeds_for(&params);
    }

    tracing::warn!("TESTNET/DEV ONLY — Ironclad is unaudited and not for mainnet funds");
    if params.is_testnet() {
        tracing::info!(
            "public testnet {} genesis_ts={} seeds={:?}",
            params.chain_id,
            params.genesis_timestamp,
            seeds
        );
    }

    let handle = start(NodeConfig {
        params,
        data_dir,
        rpc_addr: rpc,
        p2p_addr: p2p,
        peers,
        seeds,
        mine,
        miner,
    })
    .await?;

    tracing::info!("RPC http://{}", handle.rpc_addr);
    tracing::info!("P2P {}", handle.p2p_addr);

    tokio::signal::ctrl_c().await?;
    handle.shutdown();
    Ok(())
}
