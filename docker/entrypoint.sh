#!/bin/sh
set -eu

CHAIN="${CHAIN:-testnet}"
DATA_DIR="${DATA_DIR:-/data}"
RPC="${RPC:-0.0.0.0:8545}"
P2P="${P2P:-0.0.0.0:30333}"
PEERS="${PEERS:-}"
SEEDS="${SEEDS:-}"
MINE="${MINE:-0}"
ZERO_BITS="${ZERO_BITS:-}"
CONFIG="${CONFIG:-}"

mkdir -p "$DATA_DIR"

set -- icld-node --chain "$CHAIN" --data-dir "$DATA_DIR" --rpc "$RPC" --p2p "$P2P"
if [ -n "$CONFIG" ]; then
  set -- "$@" --config "$CONFIG"
fi
if [ -n "$PEERS" ]; then
  set -- "$@" --peers "$PEERS"
fi
if [ -n "$SEEDS" ]; then
  set -- "$@" --seeds "$SEEDS"
fi
if [ -n "$ZERO_BITS" ]; then
  set -- "$@" --zero-bits "$ZERO_BITS"
fi
if [ "$MINE" = "1" ]; then
  WALLET="$DATA_DIR/miner.wallet.json"
  if [ ! -f "$WALLET" ]; then
    icld-wallet keygen --out "$WALLET"
  fi
  echo "miner address: $(icld-wallet address --wallet "$WALLET")"
  set -- "$@" --mine --miner-wallet "$WALLET"
fi

exec "$@"
