use std::time::Duration;

use ironclad::crypto::WalletKeys;
use ironclad::node::{start, NodeConfig};
use ironclad::params::ChainParams;
use serde_json::json;

fn rpc(url: &str, method: &str) -> serde_json::Value {
    let body = json!({"jsonrpc":"2.0","id":1,"method":method,"params":{}});
    let resp: serde_json::Value = ureq::post(url)
        .send_json(body)
        .unwrap()
        .into_json()
        .unwrap();
    resp["result"].clone()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn dialer_does_not_stack_duplicate_peer_connections() {
    let dir_a = tempfile::tempdir().unwrap();
    let dir_b = tempfile::tempdir().unwrap();
    let miner = WalletKeys::generate();

    let a = start(NodeConfig {
        params: ChainParams::dev(),
        data_dir: dir_a.path().to_path_buf(),
        rpc_addr: "127.0.0.1:0".parse().unwrap(),
        p2p_addr: "127.0.0.1:0".parse().unwrap(),
        peers: vec![],
        seeds: vec![],
        mine: false,
        miner: Some(miner.address()),
    })
    .await
    .unwrap();

    let b = start(NodeConfig {
        params: ChainParams::dev(),
        data_dir: dir_b.path().to_path_buf(),
        rpc_addr: "127.0.0.1:0".parse().unwrap(),
        p2p_addr: "127.0.0.1:0".parse().unwrap(),
        peers: vec![a.p2p_addr.to_string()],
        seeds: vec![],
        mine: false,
        miner: None,
    })
    .await
    .unwrap();

    let url_a = format!("http://{}", a.rpc_addr);
    let url_b = format!("http://{}", b.rpc_addr);

    let mut connected = false;
    for _ in 0..40 {
        let pa = rpc(&url_a, "icld_getChainInfo")["peers"]
            .as_u64()
            .unwrap_or(0);
        let pb = rpc(&url_b, "icld_getChainInfo")["peers"]
            .as_u64()
            .unwrap_or(0);
        if pa >= 1 && pb >= 1 {
            connected = true;
            break;
        }
        tokio::time::sleep(Duration::from_millis(250)).await;
    }
    assert!(connected, "nodes never connected");

    // The dialer wakes about every 22s. Wait through more than one cycle.
    tokio::time::sleep(Duration::from_secs(24)).await;

    let pa = rpc(&url_a, "icld_getChainInfo")["peers"]
        .as_u64()
        .unwrap_or(99);
    let pb = rpc(&url_b, "icld_getChainInfo")["peers"]
        .as_u64()
        .unwrap_or(99);
    assert!(pa <= 2, "node A peer count grew to {pa}");
    assert!(pb <= 2, "node B peer count grew to {pb}");

    a.shutdown();
    b.shutdown();
}
