const RPC =
  window.ICLD_RPC ||
  (location.hostname === "127.0.0.1" || location.hostname === "localhost"
    ? "http://127.0.0.1:8545"
    : "/rpc");

async function rpc(method, params) {
  const res = await fetch(RPC, {
    method: "POST",
    headers: { "content-type": "application/json" },
    body: JSON.stringify({ jsonrpc: "2.0", id: 1, method, params: params || {} }),
  });
  const body = await res.json();
  if (body.error) throw new Error(body.error.message || JSON.stringify(body.error));
  return body.result;
}

function sparksToIcld(sparks) {
  const n = BigInt(sparks || "0");
  const whole = n / 100000000n;
  const frac = (n % 100000000n).toString().padStart(8, "0");
  return `${whole}.${frac}`;
}

function fmtHashrate(hps) {
  if (!hps || !isFinite(hps)) return "—";
  if (hps > 1e9) return (hps / 1e9).toFixed(2) + " GH/s";
  if (hps > 1e6) return (hps / 1e6).toFixed(2) + " MH/s";
  if (hps > 1e3) return (hps / 1e3).toFixed(2) + " kH/s";
  return hps.toFixed(1) + " H/s";
}

function el(html) {
  const d = document.createElement("div");
  d.innerHTML = html;
  return d;
}

async function loadStats() {
  const stats = document.getElementById("stats");
  try {
    const s = await rpc("icld_getNetworkStats");
    stats.innerHTML = `
      <div class="stat"><b>${s.height}</b><span>Height</span></div>
      <div class="stat"><b>${s.issued_icld}</b><span>Issued tICLD</span></div>
      <div class="stat"><b>${fmtHashrate(s.hashrate_hps)}</b><span>Hashrate</span></div>
      <div class="stat"><b>${Number(s.avg_block_time_secs).toFixed(1)}s</b><span>Avg block time</span></div>
    `;
  } catch (e) {
    stats.innerHTML = `<p class="error">Node RPC unavailable: ${e.message}</p>`;
  }
}

async function renderHome() {
  const view = document.getElementById("view");
  const data = await rpc("icld_getBlocks", { from: 0, limit: 1 });
  const tip = data.tip || 0;
  const from = Math.max(0, tip - 14);
  const recent = await rpc("icld_getBlocks", { from, limit: 15 });
  const rows = (recent.blocks || [])
    .slice()
    .reverse()
    .map(
      (b) => `<tr>
        <td><a href="#/block/${b.height}">${b.height}</a></td>
        <td class="mono"><a href="#/block/${b.hash}">${b.hash}</a></td>
        <td>${b.tx_count}</td>
        <td class="mono">${b.miner}</td>
      </tr>`
    )
    .join("");
  view.innerHTML = `<div class="card"><h2>Latest blocks</h2>
    <table><thead><tr><th>Height</th><th>Hash</th><th>Txs</th><th>Miner</th></tr></thead>
    <tbody>${rows}</tbody></table></div>`;
}

async function renderBlock(id) {
  const params = /^\d+$/.test(id) ? { height: Number(id) } : { hash: id };
  const b = await rpc("icld_getBlock", params);
  const txs = (b.txids || [])
    .map((t) => `<li class="mono"><a href="#/tx/${t}">${t}</a></li>`)
    .join("");
  document.getElementById("view").innerHTML = `<div class="card">
    <h2>Block ${b.height}</h2>
    <p class="mono">${b.hash}</p>
    <p>Prev: <span class="mono">${b.prev_hash}</span></p>
    <p>Time: ${new Date(b.timestamp * 1000).toISOString()}</p>
    <p>Miner: <a class="mono" href="#/address/${b.miner}">${b.miner}</a></p>
    <p>Nonce: ${b.nonce}</p>
    <h3>Transactions</h3>
    <ul>${txs || "<li>None</li>"}</ul>
  </div>`;
}

async function renderTx(txid) {
  const t = await rpc("icld_getTransaction", { txid });
  document.getElementById("view").innerHTML = `<div class="card">
    <h2>Transaction</h2>
    <p class="mono">${t.txid}</p>
    <p>Status: ${t.status}</p>
    <p>Height: ${t.height ?? "mempool"}</p>
    <p>From: <a class="mono" href="#/address/${t.from || ""}">${t.from || "—"}</a></p>
    <p>To: <a class="mono" href="#/address/${t.to || ""}">${t.to || "—"}</a></p>
    <p>Amount: ${t.amount ? sparksToIcld(t.amount) : "—"} tICLD</p>
    <p>Fee: ${t.fee ? sparksToIcld(t.fee) : "—"} tICLD</p>
  </div>`;
}

async function renderAddress(addr) {
  const a = await rpc("icld_getAddress", { address: addr, limit: 50 });
  const rows = (a.history || [])
    .map(
      (h) => `<tr>
        <td>${h.height}</td>
        <td>${h.kind}</td>
        <td>${sparksToIcld(h.amount)}</td>
        <td class="mono">${h.txid ? `<a href="#/tx/${h.txid}">${h.txid}</a>` : "coinbase"}</td>
      </tr>`
    )
    .join("");
  document.getElementById("view").innerHTML = `<div class="card">
    <h2>Address</h2>
    <p class="mono">${a.address}</p>
    <p>Balance: ${a.balance_icld} tICLD</p>
    <p>Nonce: ${a.nonce}</p>
    <table><thead><tr><th>Height</th><th>Kind</th><th>Amount</th><th>Tx</th></tr></thead>
    <tbody>${rows || "<tr><td colspan=4>No history</td></tr>"}</tbody></table>
  </div>`;
}

async function route() {
  const hash = location.hash.replace(/^#\/?/, "");
  const view = document.getElementById("view");
  try {
    if (!hash || hash === "blocks") await renderHome();
    else if (hash.startsWith("block/")) await renderBlock(hash.slice(6));
    else if (hash.startsWith("tx/")) await renderTx(hash.slice(3));
    else if (hash.startsWith("address/")) await renderAddress(hash.slice(8));
    else await renderHome();
  } catch (e) {
    view.innerHTML = `<p class="error">${e.message}</p>`;
  }
}

document.getElementById("search").addEventListener("submit", (e) => {
  e.preventDefault();
  const q = document.getElementById("q").value.trim();
  if (!q) return;
  if (q.startsWith("icld1")) location.hash = "#/address/" + q;
  else if (/^\d+$/.test(q)) location.hash = "#/block/" + q;
  else if (q.length === 64) location.hash = "#/tx/" + q;
  else location.hash = "#/block/" + q;
});

const faucetLink = document.getElementById("faucet-link");
if (faucetLink) {
  faucetLink.href =
    window.ICLD_FAUCET ||
    (location.hostname === "127.0.0.1" || location.hostname === "localhost"
      ? "http://127.0.0.1:8081/"
      : "/faucet/");
}

window.addEventListener("hashchange", route);
loadStats();
route();
setInterval(loadStats, 15000);
