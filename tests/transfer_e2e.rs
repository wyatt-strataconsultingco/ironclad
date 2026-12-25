use std::time::Duration;

use ironclad::crypto::{WalletFile, WalletKeys};
use ironclad::node::{start, NodeConfig};
use ironclad::params::{ChainParams, MIN_FEE, UNIT};
use ironclad::types::Transaction;
use serde_json::json;
use tempfile::tempdir;

fn rpc(url: &str, method: &str, params: serde_json::Value) -> serde_json::Value {
    let body = json!({"jsonrpc":"2.0","id":1,"method":method,"params":params});
    let resp: serde_json::Value = ureq::post(url)
        .send_json(body)
        .unwrap()
        .into_json()
        .unwrap();
    if let Some(err) = resp.get("error") {
        panic!("rpc error: {err}");
    }
    resp["result"].clone()
}

fn wait_balance(url: &str, address: &str, min: u128) {
    for _ in 0..80 {
        let res = rpc(url, "icld_getBalance", json!({"address": address}));
        let bal: u128 = res["balance"].as_str().unwrap().parse().unwrap();
        if bal >= min {
            return;
        }
        std::thread::sleep(Duration::from_millis(250));
    }
    panic!("timeout waiting for balance {min} on {address}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn transfer_between_two_wallets_end_to_end() {
    let dir = tempdir().unwrap();
    let miner = WalletKeys::generate();
    let alice = WalletKeys::generate();
    let bob = WalletKeys::generate();

    let mut params = ChainParams::dev();
    params.initial_zero_bits = 8;
    params.target_block_time_secs = 1;

    let handle = start(NodeConfig {
        params,
        data_dir: dir.path().to_path_buf(),
        rpc_addr: "127.0.0.1:0".parse().unwrap(),
        p2p_addr: "127.0.0.1:0".parse().unwrap(),
        peers: vec![],
        seeds: vec![],
        mine: true,
        miner: Some(miner.address()),
    })
    .await
    .unwrap();

    let url = format!("http://{}", handle.rpc_addr);
    wait_balance(&url, &miner.address().to_string(), 50 * UNIT);

    // Miner funds Alice.
    let info = rpc(&url, "icld_getChainInfo", json!({}));
    let chain_id = info["chain_id"].as_str().unwrap().to_string();
    let nonce = rpc(
        &url,
        "icld_getBalance",
        json!({"address": miner.address().to_string()}),
    )["nonce"]
        .as_u64()
        .unwrap();

    let mut fund = Transaction {
        chain_id: chain_id.clone(),
        to: alice.address(),
        amount: 5 * UNIT,
        fee: MIN_FEE,
        nonce,
        public_key: miner.public_key_bytes(),
        signature: vec![],
    };
    fund.signature = miner.sign(&fund.signing_bytes());
    let raw = hex::encode(bincode::serialize(&fund).unwrap());
    rpc(&url, "icld_sendRawTransaction", json!({"tx": raw}));
    wait_balance(&url, &alice.address().to_string(), 5 * UNIT);

    // Alice pays Bob.
    let alice_nonce = rpc(
        &url,
        "icld_getBalance",
        json!({"address": alice.address().to_string()}),
    )["nonce"]
        .as_u64()
        .unwrap();
    let mut pay = Transaction {
        chain_id,
        to: bob.address(),
        amount: UNIT,
        fee: MIN_FEE,
        nonce: alice_nonce,
        public_key: alice.public_key_bytes(),
        signature: vec![],
    };
    pay.signature = alice.sign(&pay.signing_bytes());
    let raw = hex::encode(bincode::serialize(&pay).unwrap());
    let txid = rpc(&url, "icld_sendRawTransaction", json!({"tx": raw}));
    assert!(txid["txid"].as_str().unwrap().len() == 64);
    wait_balance(&url, &bob.address().to_string(), UNIT);

    let bob_bal = rpc(
        &url,
        "icld_getBalance",
        json!({"address": bob.address().to_string()}),
    );
    assert_eq!(bob_bal["balance"].as_str().unwrap(), UNIT.to_string());

    // Wallet files round-trip.
    let wf = WalletFile::from_keys(&alice);
    assert_eq!(wf.keys().unwrap().address(), alice.address());

    handle.shutdown();
}
