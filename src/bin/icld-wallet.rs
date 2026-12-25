use std::fs;
use std::path::PathBuf;

use clap::{Parser, Subcommand};
use ironclad::crypto::{Address, WalletFile, WalletKeys};
use ironclad::params::{MIN_FEE, UNIT};
use ironclad::types::Transaction;
use serde_json::json;

#[derive(Parser, Debug)]
#[command(
    name = "icld-wallet",
    about = "Ironclad CLI wallet (ML-DSA-65) — TESTNET ONLY"
)]
struct Args {
    #[command(subcommand)]
    cmd: Command,
}

#[derive(Subcommand, Debug)]
enum Command {
    /// Generate a new ML-DSA-65 wallet
    Keygen {
        #[arg(long, default_value = "wallet.json")]
        out: PathBuf,
    },
    /// Show the address for a wallet
    Address {
        #[arg(long, default_value = "wallet.json")]
        wallet: PathBuf,
    },
    /// Query balance from a node
    Balance {
        #[arg(long, default_value = "wallet.json")]
        wallet: PathBuf,
        #[arg(long, default_value = "http://127.0.0.1:8545")]
        rpc: String,
        #[arg(long)]
        address: Option<String>,
    },
    /// Sign and send a transfer
    Transfer {
        #[arg(long, default_value = "wallet.json")]
        wallet: PathBuf,
        #[arg(long)]
        to: String,
        /// Amount in ICLD (decimal) or sparks if --sparks is set
        #[arg(long)]
        amount: String,
        #[arg(long, default_value_t = false)]
        sparks: bool,
        #[arg(long, default_value = "0.0001")]
        fee: String,
        #[arg(long, default_value = "http://127.0.0.1:8545")]
        rpc: String,
        #[arg(long, default_value = "ironclad-dev")]
        chain_id: String,
    },
    /// Show chain info
    Info {
        #[arg(long, default_value = "http://127.0.0.1:8545")]
        rpc: String,
    },
}

fn main() -> anyhow::Result<()> {
    let args = Args::parse();
    match args.cmd {
        Command::Keygen { out } => {
            let keys = WalletKeys::generate();
            let file = WalletFile::from_keys(&keys);
            if let Some(parent) = out.parent() {
                if !parent.as_os_str().is_empty() {
                    fs::create_dir_all(parent)?;
                }
            }
            fs::write(&out, serde_json::to_string_pretty(&file)?)?;
            println!("algorithm: ML-DSA-65");
            println!("address:   {}", file.address);
            println!("wrote:     {}", out.display());
            println!("WARNING: seed is stored unencrypted. Testnet only.");
        }
        Command::Address { wallet } => {
            let file = load_wallet(&wallet)?;
            println!("{}", file.address);
        }
        Command::Balance {
            wallet,
            rpc,
            address,
        } => {
            let addr = if let Some(a) = address {
                a
            } else {
                load_wallet(&wallet)?.address
            };
            let res = rpc_call(&rpc, "icld_getBalance", json!({"address": addr}))?;
            println!("address: {}", res["address"].as_str().unwrap_or(&addr));
            println!(
                "balance: {} ICLD ({} sparks)",
                res["balance_icld"].as_str().unwrap_or("?"),
                res["balance"].as_str().unwrap_or("?")
            );
            println!("nonce:   {}", res["nonce"]);
        }
        Command::Transfer {
            wallet,
            to,
            amount,
            sparks,
            fee,
            rpc,
            chain_id,
        } => {
            let file = load_wallet(&wallet)?;
            let keys = file.keys()?;
            let to_addr = Address::parse(&to)?;
            let amount_sparks = if sparks {
                amount.parse::<u128>()?
            } else {
                parse_icld(&amount)?
            };
            let fee_sparks = parse_icld(&fee)?.max(MIN_FEE);
            let info = rpc_call(&rpc, "icld_getChainInfo", json!({}))?;
            let chain_id = info["chain_id"].as_str().unwrap_or(&chain_id).to_string();
            let next = rpc_call(&rpc, "icld_getNextNonce", json!({"address": file.address}))?;
            let nonce = next["nonce"].as_u64().unwrap_or(0);
            let mut tx = Transaction {
                chain_id,
                to: to_addr,
                amount: amount_sparks,
                fee: fee_sparks,
                nonce,
                public_key: keys.public_key_bytes(),
                signature: vec![],
            };
            tx.signature = keys.sign(&tx.signing_bytes());
            let raw = bincode::serialize(&tx)?;
            let res = rpc_call(
                &rpc,
                "icld_sendRawTransaction",
                json!({"tx": hex::encode(raw)}),
            )?;
            if res.get("txid").and_then(|v| v.as_str()).is_none() {
                anyhow::bail!("node did not return a txid");
            }
            println!("txid: {}", res["txid"].as_str().unwrap_or("?"));
            println!("from: {}", file.address);
            println!("to:   {to}");
        }
        Command::Info { rpc } => {
            let res = rpc_call(&rpc, "icld_getChainInfo", json!({}))?;
            println!("{}", serde_json::to_string_pretty(&res)?);
        }
    }
    Ok(())
}

fn load_wallet(path: &PathBuf) -> anyhow::Result<WalletFile> {
    let data = fs::read_to_string(path)?;
    Ok(serde_json::from_str(&data)?)
}

fn parse_icld(s: &str) -> anyhow::Result<u128> {
    let s = s.trim();
    if let Some((w, f)) = s.split_once('.') {
        let whole: u128 = if w.is_empty() { 0 } else { w.parse()? };
        let mut frac = f.to_string();
        if frac.len() > 8 {
            anyhow::bail!("too many decimal places");
        }
        while frac.len() < 8 {
            frac.push('0');
        }
        let frac_n: u128 = frac.parse()?;
        Ok(whole * UNIT + frac_n)
    } else {
        Ok(s.parse::<u128>()? * UNIT)
    }
}

fn rpc_call(
    rpc: &str,
    method: &str,
    params: serde_json::Value,
) -> anyhow::Result<serde_json::Value> {
    let body = json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": method,
        "params": params,
    });
    let resp: serde_json::Value = ureq::post(rpc).send_json(body)?.into_json()?;
    if let Some(err) = resp.get("error") {
        let text = err.to_string();
        if text.contains("already known") {
            anyhow::bail!("transaction already known: {text}");
        }
        anyhow::bail!("rpc error: {err}");
    }
    Ok(resp["result"].clone())
}
