//! Ironclad testnet faucet — TESTNET ONLY, UNAUDITED, no real value.

use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;

use axum::extract::{ConnectInfo, State};
use axum::http::Method;
use axum::routing::{get, post};
use axum::{Json, Router};
use clap::Parser;
use ironclad::crypto::WalletFile;
use ironclad::faucet::{
    check_rate_limit, default_ledger_path, now_secs, parse_recipient, record_drip, verify_captcha,
    FaucetLedger, FaucetPolicy,
};
use ironclad::params::{TESTNET_CHAIN_ID, UNIT};
use ironclad::types::Transaction;
use parking_lot::Mutex;
use serde::Deserialize;
use serde_json::{json, Value};
use tower_http::cors::{Any, CorsLayer};

#[derive(Parser, Debug)]
#[command(
    name = "icld-faucet",
    about = "Ironclad testnet faucet — TESTNET ONLY, no real value"
)]
struct Args {
    /// Faucet wallet that holds testnet coins
    #[arg(long, default_value = "faucet.wallet.json")]
    wallet: PathBuf,
    /// Node JSON-RPC URL
    #[arg(long, default_value = "http://127.0.0.1:8545")]
    rpc: String,
    /// HTTP listen address
    #[arg(long, default_value = "127.0.0.1:8081")]
    listen: SocketAddr,
    /// Data directory for rate-limit state
    #[arg(long, default_value = "./data-faucet")]
    data_dir: PathBuf,
    /// Drip amount in tICLD
    #[arg(long, default_value_t = 10)]
    drip: u64,
    /// Optional captcha verify URL (Turnstile/hCaptcha style). Unset disables captcha.
    #[arg(long)]
    captcha_verify_url: Option<String>,
    /// Captcha secret. Prefer FAUCET_CAPTCHA_SECRET. Never commit a real secret.
    #[arg(long)]
    captcha_secret: Option<String>,
}

#[derive(Clone)]
struct AppState {
    wallet: WalletFile,
    rpc: String,
    policy: FaucetPolicy,
    ledger_path: PathBuf,
    ledger: Arc<Mutex<FaucetLedger>>,
    /// Serializes drip signing so pending nonces stay unique.
    send_lock: Arc<Mutex<()>>,
    next_nonce: Arc<Mutex<Option<u64>>>,
}

#[derive(Deserialize)]
struct DripReq {
    address: String,
    captcha: Option<String>,
    captcha_token: Option<String>,
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()),
        )
        .init();
    let args = Args::parse();
    let wallet: WalletFile = serde_json::from_str(&std::fs::read_to_string(&args.wallet)?)?;
    let captcha_secret = args
        .captcha_secret
        .or_else(|| std::env::var("FAUCET_CAPTCHA_SECRET").ok());
    let policy = FaucetPolicy {
        drip_sparks: (args.drip.max(1) as u128).saturating_mul(UNIT),
        window_secs: ironclad::faucet::DAY_SECS,
        captcha_verify_url: args.captcha_verify_url,
        captcha_secret,
    };
    let ledger_path = default_ledger_path(&args.data_dir);
    let state = AppState {
        wallet,
        rpc: args.rpc,
        policy,
        ledger_path: ledger_path.clone(),
        ledger: Arc::new(Mutex::new(FaucetLedger::load(&ledger_path))),
        send_lock: Arc::new(Mutex::new(())),
        next_nonce: Arc::new(Mutex::new(None)),
    };

    tracing::warn!("TESTNET FAUCET ONLY — coins have no real value");

    let cors = CorsLayer::new()
        .allow_origin(Any)
        .allow_methods([Method::GET, Method::POST, Method::OPTIONS])
        .allow_headers(Any);
    let app = Router::new()
        .route("/health", get(health))
        .route("/api/info", get(info))
        .route("/api/drip", post(drip))
        .route("/", get(index))
        .layer(cors)
        .with_state(state);

    let listener = tokio::net::TcpListener::bind(args.listen).await?;
    tracing::info!("faucet listening on http://{}", args.listen);
    axum::serve(
        listener,
        app.into_make_service_with_connect_info::<SocketAddr>(),
    )
    .await?;
    Ok(())
}

async fn health() -> Json<Value> {
    Json(json!({"ok": true, "service": "icld-faucet", "network": "testnet"}))
}

async fn info(State(st): State<AppState>) -> Json<Value> {
    Json(json!({
        "network": "testnet",
        "chain_id": TESTNET_CHAIN_ID,
        "drip_ticld": st.policy.drip_sparks / UNIT,
        "window_hours": 24,
        "captcha_required": st.policy.captcha_verify_url.is_some(),
        "notice": "Testnet only, unaudited, no real value.",
        "from": st.wallet.address,
    }))
}

async fn drip(
    State(st): State<AppState>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    Json(req): Json<DripReq>,
) -> Json<Value> {
    match drip_inner(&st, &addr.ip().to_string(), req).await {
        Ok(v) => Json(v),
        Err(e) => Json(json!({"ok": false, "error": e})),
    }
}

async fn drip_inner(st: &AppState, ip: &str, req: DripReq) -> Result<Value, String> {
    let recipient = parse_recipient(&req.address)?;
    let token = req.captcha.as_deref().or(req.captcha_token.as_deref());
    verify_captcha(&st.policy, token)?;

    let info = rpc_call(&st.rpc, "icld_getChainInfo", json!({}))?;
    let chain_id = info["chain_id"].as_str().unwrap_or("");
    if chain_id != TESTNET_CHAIN_ID {
        return Err("faucet only serves icld-testnet-1".into());
    }

    let now = now_secs();
    {
        let ledger = st.ledger.lock();
        check_rate_limit(
            &ledger,
            &recipient.to_string(),
            ip,
            now,
            st.policy.window_secs,
        )?;
    }

    let _guard = st.send_lock.lock();
    let keys = st.wallet.keys().map_err(|e| e.to_string())?;
    let remote = rpc_call(
        &st.rpc,
        "icld_getNextNonce",
        json!({"address": st.wallet.address}),
    )?;
    let remote_nonce = remote["nonce"].as_u64().unwrap_or(0);
    let nonce = {
        let mut local = st.next_nonce.lock();
        let n = local.map(|v| v.max(remote_nonce)).unwrap_or(remote_nonce);
        *local = Some(n.saturating_add(1));
        n
    };
    let mut tx = Transaction {
        chain_id: chain_id.to_string(),
        to: recipient,
        amount: st.policy.drip_sparks,
        fee: ironclad::params::MIN_FEE,
        nonce,
        public_key: keys.public_key_bytes(),
        signature: vec![],
    };
    tx.signature = keys.sign(&tx.signing_bytes());
    let raw = bincode::serialize(&tx).map_err(|e| e.to_string())?;
    let sent = match rpc_call(
        &st.rpc,
        "icld_sendRawTransaction",
        json!({"tx": hex::encode(raw)}),
    ) {
        Ok(v) => v,
        Err(e) => {
            *st.next_nonce.lock() = Some(nonce);
            return Err(e);
        }
    };

    {
        let mut ledger = st.ledger.lock();
        record_drip(&mut ledger, &recipient.to_string(), ip, now);
        ledger.save(&st.ledger_path).map_err(|e| e.to_string())?;
    }

    Ok(json!({
        "ok": true,
        "txid": sent["txid"],
        "amount_ticld": st.policy.drip_sparks / UNIT,
        "to": recipient.to_string(),
        "notice": "Testnet only, unaudited, no real value.",
    }))
}

async fn index(State(st): State<AppState>) -> axum::response::Html<String> {
    let captcha = if st.policy.captcha_verify_url.is_some() {
        r#"<label>Captcha token <input id="captcha" name="captcha" /></label>"#
    } else {
        r#"<p class="quiet">Captcha is not configured on this faucet.</p>"#
    };
    axum::response::Html(format!(
        r#"<!doctype html>
<html lang="en"><head>
<meta charset="utf-8"/><meta name="viewport" content="width=device-width, initial-scale=1"/>
<title>Ironclad testnet faucet</title>
<link rel="icon" href="data:image/svg+xml,<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 64 64'><rect width='64' height='64' rx='14' fill='%2314181C'/></svg>"/>
<style>
body{{margin:0;background:#F5F4F1;color:#14181C;font-family:Inter,Helvetica,Arial,sans-serif;line-height:1.6}}
.banner{{background:#14181C;color:#F5F4F1;text-align:center;padding:.65rem 1rem;font-size:.84rem}}
main{{max-width:40rem;margin:2.5rem auto;padding:0 1.25rem}}
h1{{font-weight:600;letter-spacing:.04em}}
input{{width:100%;padding:.7rem;border:1px solid #DDD9D2;background:#fff;font-family:"IBM Plex Mono",monospace}}
button{{margin-top:1rem;background:#3F5A6B;color:#F5F4F1;border:0;padding:.7rem 1.1rem;cursor:pointer}}
.quiet{{color:#5C656C}}
#out{{white-space:pre-wrap;font-family:"IBM Plex Mono",monospace;font-size:.9rem}}
</style></head>
<body>
<div class="banner">Testnet only, unaudited, no real value. tICLD has no cash value.</div>
<main>
<h1>Testnet faucet</h1>
<p>Request {drip} tICLD. One drip per address and per IP every 24 hours. These coins are worthless test data.</p>
<form id="f">
<label>Address <input id="address" placeholder="icld1…" required /></label>
{captcha}
<button type="submit">Request testnet coins</button>
</form>
<p id="out"></p>
</main>
<script>
document.getElementById('f').onsubmit = async (e) => {{
  e.preventDefault();
  const body = {{ address: document.getElementById('address').value }};
  const c = document.getElementById('captcha');
  if (c) body.captcha = c.value;
  const res = await fetch('/api/drip', {{ method:'POST', headers:{{'content-type':'application/json'}}, body: JSON.stringify(body) }});
  document.getElementById('out').textContent = JSON.stringify(await res.json(), null, 2);
}};
</script>
</body></html>"#,
        drip = st.policy.drip_sparks / UNIT,
        captcha = captcha
    ))
}

fn rpc_call(rpc: &str, method: &str, params: Value) -> Result<Value, String> {
    let body = json!({"jsonrpc":"2.0","id":1,"method":method,"params":params});
    let resp: Value = ureq::post(rpc)
        .send_json(body)
        .map_err(|e| e.to_string())?
        .into_json()
        .map_err(|e| e.to_string())?;
    if let Some(err) = resp.get("error") {
        return Err(err.to_string());
    }
    Ok(resp["result"].clone())
}
