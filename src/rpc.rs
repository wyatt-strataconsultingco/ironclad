use std::sync::Arc;

use axum::extract::State;
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::crypto::Address;
use crate::hash::hash_hex;
use crate::node::SharedNode;
use crate::params::{DECIMALS, TICKER, UNIT};
use crate::types::Transaction;

#[derive(Clone)]
struct RpcState {
    node: SharedNode,
}

#[derive(Deserialize)]
struct RpcReq {
    jsonrpc: Option<String>,
    id: Option<Value>,
    method: String,
    params: Option<Value>,
}

#[derive(Serialize)]
struct RpcRes {
    jsonrpc: &'static str,
    id: Value,
    #[serde(skip_serializing_if = "Option::is_none")]
    result: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<Value>,
}

pub fn router(node: SharedNode) -> Router {
    Router::new()
        .route("/health", get(health))
        .route("/", post(rpc))
        .with_state(RpcState { node })
}

async fn health() -> Json<Value> {
    Json(json!({"ok": true, "ticker": TICKER}))
}

async fn rpc(State(st): State<RpcState>, Json(req): Json<RpcReq>) -> Json<RpcRes> {
    let id = req.id.unwrap_or(Value::Null);
    let _ = req.jsonrpc;
    match handle(&st.node, &req.method, req.params.unwrap_or(Value::Null)).await {
        Ok(result) => Json(RpcRes {
            jsonrpc: "2.0",
            id,
            result: Some(result),
            error: None,
        }),
        Err(e) => Json(RpcRes {
            jsonrpc: "2.0",
            id,
            result: None,
            error: Some(json!({"code": -32000, "message": e})),
        }),
    }
}

async fn handle(node: &SharedNode, method: &str, params: Value) -> Result<Value, String> {
    match method {
        "icld_getChainInfo" => {
            let n = node.lock();
            let tip = n.chain.tip_block();
            Ok(json!({
                "name": crate::params::CHAIN_NAME,
                "ticker": TICKER,
                "chain_id": n.chain.params.chain_id,
                "height": n.chain.height(),
                "tip": hash_hex(&n.chain.tip_hash()),
                "genesis": hash_hex(&n.chain.genesis_hash()),
                "target": hash_hex(&tip.header.target),
                "issued": n.chain.state().issued.to_string(),
                "mempool": n.mempool.len(),
                "mining": n.mining,
                "p2p": n.p2p_addr,
                "peers": n.peer_count,
            }))
        }
        "icld_getBalance" => {
            let addr = parse_addr(&params)?;
            let n = node.lock();
            let acct = n.chain.state().account(&addr);
            Ok(json!({
                "address": addr.to_string(),
                "balance": acct.balance.to_string(),
                "balance_icld": format_amount(acct.balance),
                "nonce": acct.nonce,
            }))
        }
        "icld_getNonce" => {
            let addr = parse_addr(&params)?;
            let n = node.lock();
            Ok(json!({ "nonce": n.chain.state().nonce(&addr) }))
        }
        "icld_sendRawTransaction" => {
            let hex_tx = param_str(&params, "tx").or_else(|_| {
                params
                    .as_array()
                    .and_then(|a| a.first())
                    .and_then(|v| v.as_str())
                    .map(|s| s.to_string())
                    .ok_or_else(|| "missing tx".to_string())
            })?;
            let bytes = hex::decode(hex_tx.trim_start_matches("0x")).map_err(|e| e.to_string())?;
            let tx: Transaction =
                bincode::deserialize(&bytes).map_err(|e| format!("decode tx: {e}"))?;
            let txid = {
                let mut n = node.lock();
                n.submit_tx(tx).map_err(|e| e.to_string())?
            };
            Ok(json!({ "txid": hash_hex(&txid) }))
        }
        "icld_getBlock" => {
            let n = node.lock();
            if let Some(h) = params.get("height").and_then(|v| v.as_u64()).or_else(|| {
                params
                    .as_array()
                    .and_then(|a| a.first())
                    .and_then(|v| v.as_u64())
            }) {
                let block = n
                    .chain
                    .get_block_by_height(h)
                    .ok_or_else(|| "block not found".to_string())?;
                return Ok(block_json(block));
            }
            if let Ok(hash_s) = param_str(&params, "hash") {
                let hash =
                    crate::hash::parse_hash_hex(&hash_s).ok_or_else(|| "bad hash".to_string())?;
                let block = n
                    .chain
                    .get_block(&hash)
                    .ok_or_else(|| "block not found".to_string())?;
                return Ok(block_json(block));
            }
            Ok(block_json(n.chain.tip_block()))
        }
        "icld_getTransaction" => {
            let txid_s = param_str(&params, "txid").or_else(|_| {
                params
                    .as_array()
                    .and_then(|a| a.first())
                    .and_then(|v| v.as_str())
                    .map(|s| s.to_string())
                    .ok_or_else(|| "missing txid".to_string())
            })?;
            let txid =
                crate::hash::parse_hash_hex(&txid_s).ok_or_else(|| "bad txid".to_string())?;
            let n = node.lock();
            if n.mempool.contains(&txid) {
                return Ok(json!({"status": "mempool", "txid": txid_s}));
            }
            match n.chain.find_tx(&txid) {
                Some((height, tx)) => Ok(json!({
                    "status": "confirmed",
                    "height": height,
                    "txid": txid_s,
                    "to": tx.to.to_string(),
                    "amount": tx.amount.to_string(),
                    "fee": tx.fee.to_string(),
                    "nonce": tx.nonce,
                    "from": tx.from_address().map(|a| a.to_string()).unwrap_or_default(),
                })),
                None => Err("transaction not found".into()),
            }
        }
        other => Err(format!("unknown method {other}")),
    }
}

fn parse_addr(params: &Value) -> Result<Address, String> {
    let s = param_str(params, "address").or_else(|_| {
        params
            .as_array()
            .and_then(|a| a.first())
            .and_then(|v| v.as_str())
            .map(|s| s.to_string())
            .ok_or_else(|| "missing address".to_string())
    })?;
    Address::parse(&s).map_err(|e| e.to_string())
}

fn param_str(params: &Value, key: &str) -> Result<String, String> {
    if let Some(s) = params.get(key).and_then(|v| v.as_str()) {
        return Ok(s.to_string());
    }
    if let Some(s) = params.as_str() {
        return Ok(s.to_string());
    }
    Err(format!("missing {key}"))
}

fn format_amount(sparks: u128) -> String {
    let whole = sparks / UNIT;
    let frac = sparks % UNIT;
    format!("{whole}.{frac:0width$}", width = DECIMALS as usize)
}

fn block_json(block: &crate::types::Block) -> Value {
    json!({
        "hash": hash_hex(&block.hash()),
        "height": block.header.height,
        "prev_hash": hash_hex(&block.header.prev_hash),
        "merkle_root": hash_hex(&block.header.merkle_root),
        "timestamp": block.header.timestamp,
        "nonce": block.header.nonce,
        "miner": block.header.miner.to_string(),
        "tx_count": block.transactions.len(),
        "txids": block.transactions.iter().map(|t| hash_hex(&t.txid())).collect::<Vec<_>>(),
    })
}

pub async fn serve(node: SharedNode, addr: std::net::SocketAddr) -> anyhow::Result<()> {
    let listener = tokio::net::TcpListener::bind(addr).await?;
    tracing::info!("RPC listening on http://{addr}");
    axum::serve(listener, router(node)).await?;
    Ok(())
}

// silence unused import if compiler complains
#[allow(dead_code)]
fn _keep_arc() -> Option<Arc<()>> {
    None
}
