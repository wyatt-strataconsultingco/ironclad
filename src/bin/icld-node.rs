use std::net::SocketAddr;
use std::path::PathBuf;

use clap::Parser;
use ironclad::crypto::Address;
use ironclad::node::{load_miner_wallet, start, NodeConfig};
use ironclad::params::ChainParams;

#[derive(Parser, Debug)]
#[command(
    name = "icld-node",
    about = "Ironclad (ICLD) full node — TESTNET ONLY, UNAUDITED"
)]
struct Args {
    /// Chain preset: dev or testnet
    #[arg(long, default_value = "dev")]
    chain: String,
    /// Data directory
    #[arg(long, default_value = "./data")]
    data_dir: PathBuf,
    /// JSON-RPC listen address
    #[arg(long, default_value = "127.0.0.1:8545")]
    rpc: SocketAddr,
    /// P2P listen address
    #[arg(long, default_value = "0.0.0.0:30333")]
    p2p: SocketAddr,
    /// Comma-separated peer host:port list
    #[arg(long, default_value = "")]
    peers: String,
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

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()),
        )
        .init();

    let args = Args::parse();
    let mut params = ChainParams::from_name(&args.chain)
        .ok_or_else(|| anyhow::anyhow!("unknown chain {}; use dev or testnet", args.chain))?;
    if let Some(bits) = args.zero_bits {
        params.initial_zero_bits = bits;
    }
    params.mine = args.mine;

    let miner = if let Some(path) = &args.miner_wallet {
        Some(load_miner_wallet(path.to_str().unwrap())?)
    } else if let Some(addr) = &args.miner_address {
        Some(Address::parse(addr)?)
    } else {
        None
    };

    if args.mine && miner.is_none() {
        anyhow::bail!("mining requires --miner-wallet or --miner-address");
    }

    let peers = args
        .peers
        .split(',')
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect();

    tracing::warn!("TESTNET/DEV ONLY — Ironclad is unaudited and not for mainnet funds");

    let handle = start(NodeConfig {
        params,
        data_dir: args.data_dir,
        rpc_addr: args.rpc,
        p2p_addr: args.p2p,
        peers,
        mine: args.mine,
        miner,
    })
    .await?;

    tracing::info!("RPC http://{}", handle.rpc_addr);
    tracing::info!("P2P {}", handle.p2p_addr);

    tokio::signal::ctrl_c().await?;
    handle.shutdown();
    Ok(())
}
