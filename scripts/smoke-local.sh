#!/usr/bin/env bash
# Bring up a local node + two wallets and send a signed transfer.
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"
cargo build --bins --offline >/dev/null
DATA="$(mktemp -d)"
WALLETS="$(mktemp -d)"
cleanup() {
  if [[ -n "${NODE_PID:-}" ]]; then kill "$NODE_PID" 2>/dev/null || true; fi
  rm -rf "$DATA" "$WALLETS"
}
trap cleanup EXIT

./target/debug/icld-wallet keygen --out "$WALLETS/miner.json" >/dev/null
./target/debug/icld-wallet keygen --out "$WALLETS/alice.json" >/dev/null
./target/debug/icld-wallet keygen --out "$WALLETS/bob.json" >/dev/null

./target/debug/icld-node --chain dev --data-dir "$DATA" --rpc 127.0.0.1:18545 --p2p 127.0.0.1:19333 \
  --mine --miner-wallet "$WALLETS/miner.json" --zero-bits 8 >/tmp/icld-smoke-node.log 2>&1 &
NODE_PID=$!

for i in $(seq 1 40); do
  if curl -sf http://127.0.0.1:18545/health >/dev/null; then break; fi
  sleep 0.25
done

echo "waiting for miner reward..."
for i in $(seq 1 40); do
  BAL=$(./target/debug/icld-wallet balance --wallet "$WALLETS/miner.json" --rpc http://127.0.0.1:18545 | sed -n 's/.*(\([0-9][0-9]*\) sparks).*/\1/p')
  if [[ "${BAL:-0}" != "0" ]]; then break; fi
  sleep 0.25
done

ALICE=$(./target/debug/icld-wallet address --wallet "$WALLETS/alice.json")
BOB=$(./target/debug/icld-wallet address --wallet "$WALLETS/bob.json")
./target/debug/icld-wallet transfer --wallet "$WALLETS/miner.json" --to "$ALICE" --amount 3 --rpc http://127.0.0.1:18545
sleep 2
./target/debug/icld-wallet transfer --wallet "$WALLETS/alice.json" --to "$BOB" --amount 1 --rpc http://127.0.0.1:18545
sleep 2
echo "=== bob balance ==="
./target/debug/icld-wallet balance --wallet "$WALLETS/bob.json" --rpc http://127.0.0.1:18545
echo "=== chain info ==="
./target/debug/icld-wallet info --rpc http://127.0.0.1:18545
