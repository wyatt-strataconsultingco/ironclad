# Ironclad (ICLD)

**TESTNET ONLY. UNAUDITED. Do not use this software with real funds.**

Ironclad is a quantum-safe Layer-1 cryptocurrency prototype. Accounts and
transactions are authenticated with NIST **ML-DSA-65** (FIPS 204). Consensus is
proof of work with a fair launch: no premine and no founder allocation.

Project owner: **Wyatt Peterson**.

## AI assistance and audit status

This repository was written with AI assistance. The code, tests, documentation,
and website have **not** been independently audited. Treat every part of this
project as unaudited testnet software. Do not use it with real funds.

This repository is a working prototype with a local development chain, a CLI
wallet, automated tests, a three-node Docker testnet, and a public-testnet
join path. It is not mainnet software.

## Design choice: standalone Rust node

The research blueprint preferred the Polkadot SDK (Substrate) as a solo chain.
This prototype is a lean from-scratch Rust node instead, for two practical
reasons:

1. **Signature scheme.** Substrate account IDs, `MultiSignature`, and the
   default FRAME pallets assume 32-byte classical keys (sr25519 / ed25519 /
   ECDSA). ML-DSA-65 public keys are 1,952 bytes and signatures are 3,309
   bytes. Swapping that through `sp-core`, `frame-system`, balances, and
   transaction payment is a fork of the SDK, not a configuration change.
2. **Proof of work.** Substrate's production consensus is Aura/BABE + GRANDPA
   (proof of stake). A PoW solo chain with custom difficulty adjustment would
   still sit on top of the classical crypto stack above.

A from-scratch node keeps the quantum-safe authentication path small enough to
read, test, and later audit. Revisit Substrate only after a PQ account model
exists upstream.

## Architecture

| Layer | Choice |
| --- | --- |
| Language | Rust |
| Binaries | `icld-node` (full node + miner + JSON-RPC), `icld-wallet` (CLI) |
| Accounts | Account model with per-account nonces |
| Signatures | ML-DSA-65 via the RustCrypto [`ml-dsa`](https://crates.io/crates/ml-dsa) crate (not PQClean) |
| Addresses | `icld1` + hex(SHA3-256(`ICLD-ADDR-v1` \|\| public key)) + 4-byte checksum |
| Block / tx ids | SHA3-256 |
| Merkle trees | SHA3-256 |
| PoW | BLAKE3-256 of the canonical header; hash must be ≤ the 256-bit target |
| Difficulty | Retarget every 16 blocks toward the chain's target spacing, clamped to 4× |
| Fork choice | Highest cumulative work |
| P2P | TCP with **ML-KEM-768 + X25519** hybrid handshake, then ChaCha20-Poly1305 |
| RPC | JSON-RPC over HTTP (`icld_getChainInfo`, `icld_getBalance`, `icld_sendRawTransaction`, …) |
| Launch | Genesis block pays **zero** reward and contains no allocations |

X25519 appears only as the classical half of the hybrid P2P KEM. It is not used
for account or transaction authentication.

### Transaction flow

1. The wallet loads an ML-DSA-65 seed, derives the public key and `icld1…` address.
2. It builds a transfer (`chain_id`, recipient, amount, fee, nonce, public key).
3. It signs the canonical `ICLD-TX-v1` payload with ML-DSA-65.
4. The node checks the signature, address derivation, nonce, fee, and balance,
   then gossips the transaction.
5. A miner includes valid mempool transactions, finds a BLAKE3 nonce, and
   broadcasts the block. Peers re-verify signatures and PoW before accepting.

## Tokenomics

Fair launch. Genesis issues nothing.

| Parameter | Value |
| --- | --- |
| Ticker | ICLD |
| Decimals | 8 (1 ICLD = 100,000,000 sparks) |
| Maximum supply | 21,000,000 ICLD |
| Initial subsidy | 50 ICLD per block (from height 1) |
| Halving interval | 210,000 blocks |
| Public testnet chain id | `icld-testnet-1` |
| Testnet target spacing | 8 seconds |
| Dev chain target spacing | 1 second |
| Minimum fee | 0.0001 ICLD |

The geometric series `50 × 210,000 × (1 + 1/2 + 1/4 + …) = 21,000,000`, so the
subsidy schedule meets the cap. Fees are paid to the miner and do not mint new
coins. There is no founder, treasury, or premine allocation.

At 8-second testnet blocks, one halving epoch is about 19.4 days. A later
mainnet can keep the same emission math and change only spacing and PoW.

## Deviations from the blueprint

| Blueprint default | Prototype choice | Why |
| --- | --- | --- |
| Polkadot SDK / Substrate solo chain | From-scratch Rust node | ML-DSA key sizes and PoW do not fit Substrate's classical account/consensus stack without a deep fork. |
| RandomX PoW | BLAKE3 PoW | RandomX needs a ~2 GiB dataset per process and a C++ build. BLAKE3 is explicitly allowed for this prototype. RandomX (or another ASIC-resistant PoW) is a mainnet requirement. |
| ML-KEM-768 hybrid P2P | Implemented | Handshake is ML-KEM-768 + X25519, then ChaCha20-Poly1305. Peer authentication and eclipse resistance are still prototype-grade. |

## Requirements

- Linux x86_64
- Rust stable (1.87 or newer; `rust-toolchain.toml` tracks stable)
- Docker Engine and Docker Compose, for the three-node testnet

## Build and test

```bash
cargo build --release --bins
cargo test
```

Tests cover:

- ML-DSA-65 verification (valid tx accepted; tampered and wrongly signed txs rejected)
- Mining and block production, including rejection of a broken nonce
- End-to-end transfer between two wallets through a mining node

## Run a local development chain

```bash
cargo build --bins
./target/debug/icld-wallet keygen --out miner.wallet.json

./target/debug/icld-node \
  --chain dev \
  --data-dir ./data-dev \
  --rpc 127.0.0.1:8545 \
  --p2p 127.0.0.1:30333 \
  --mine \
  --miner-wallet miner.wallet.json
```

In another terminal:

```bash
./target/debug/icld-wallet keygen --out alice.wallet.json
./target/debug/icld-wallet keygen --out bob.wallet.json

# Wait until the miner has a coinbase reward, then:
./target/debug/icld-wallet balance --wallet miner.wallet.json --rpc http://127.0.0.1:8545
./target/debug/icld-wallet transfer \
  --wallet miner.wallet.json \
  --to "$(./target/debug/icld-wallet address --wallet alice.wallet.json)" \
  --amount 3 \
  --rpc http://127.0.0.1:8545

# After Alice is credited:
./target/debug/icld-wallet transfer \
  --wallet alice.wallet.json \
  --to "$(./target/debug/icld-wallet address --wallet bob.wallet.json)" \
  --amount 1 \
  --rpc http://127.0.0.1:8545
./target/debug/icld-wallet balance --wallet bob.wallet.json --rpc http://127.0.0.1:8545
```

Wallet files store the 32-byte ML-DSA seed in hex **unencrypted**. Treat them as
testnet-only secrets.

A one-shot local smoke script is in `scripts/smoke-local.sh`.

## Three-node testnet (Docker Compose)

From the repository root:

```bash
docker compose up --build
```

This starts:

| Service | Role | Host RPC | Host P2P |
| --- | --- | --- | --- |
| `node1` | miner | `127.0.0.1:8545` | `30333` |
| `node2` | full node | `127.0.0.1:8546` | `30334` |
| `node3` | miner | `127.0.0.1:8547` | `30335` |

Each miner writes `miner.wallet.json` into its data volume on first start.
Inspect a miner address with:

```bash
docker compose exec node1 icld-wallet address --wallet /data/miner.wallet.json
```

Send a transfer against node1 after it has mined a reward:

```bash
MINER=$(docker compose exec -T node1 icld-wallet address --wallet /data/miner.wallet.json)
docker compose exec node1 icld-wallet keygen --out /tmp/alice.wallet.json
ALICE=$(docker compose exec -T node1 icld-wallet address --wallet /tmp/alice.wallet.json)
docker compose exec node1 icld-wallet transfer \
  --wallet /data/miner.wallet.json \
  --to "$ALICE" \
  --amount 1 \
  --rpc http://127.0.0.1:8545
```

Confirm the same balance from the non-mining node after sync:

```bash
docker compose exec node2 icld-wallet balance --address "$ALICE" --rpc http://127.0.0.1:8545
```

Stop with `docker compose down`. Add `-v` to wipe chain data.

## Join the public testnet

**TESTNET ONLY. UNAUDITED. No real value.**

Public testnet parameters:

| Field | Value |
| --- | --- |
| Chain id | `icld-testnet-1` |
| Genesis timestamp | `1767225600` (2026-01-01 00:00:00 UTC) |
| Genesis message | `Ironclad ICLD public testnet icld-testnet-1. Testnet only, unaudited, no real value.` |
| Default seeds | none (empty until live seeds are published) |
| P2P | TCP `30333` |
| RPC | localhost `8545` |

```bash
cargo build --release --bins
./target/release/icld-node --config config/testnet.toml
```

Or pass seeds and peers on the CLI:

```bash
./target/release/icld-node \
  --chain testnet \
  --data-dir ./data-testnet \
  --rpc 127.0.0.1:8545 \
  --p2p 0.0.0.0:30333 \
  --peers host:30333
```

The default seed list is empty. Add a live peer with `--peers host:30333` or
`seeds` in the config. Difficulty retargets every 16 blocks with a 2× clamp, and
eases if a block is late, so a chain with few miners can recover after a stall.

One-command Ubuntu install, Oracle Always Free notes, and a Windows +
Cloudflare Tunnel guide are in [deploy/README.md](deploy/README.md).

The explorer reads node RPC and shows blocks, transactions, addresses, supply,
and hashrate. The faucet drips 10 tICLD per address and per IP per day on
`icld-testnet-1` only. Captcha stays off until an operator sets a verify URL.

## Run the testnet on a single Linux VPS

These steps assume Ubuntu 24.04, a public IPv4 address, and SSH access.

1. Install Docker:

   ```bash
   sudo apt-get update
   sudo apt-get install -y docker.io docker-compose-v2 git
   sudo usermod -aG docker "$USER"
   ```

   Log out and back in so the docker group applies.

2. Clone this repository and start the compose stack:

   ```bash
   git clone <this-repo-url> ironclad
   cd ironclad
   docker compose up --build -d
   docker compose ps
   docker compose logs -f node1
   ```

3. Open only what you intend to publish. For a private operator testnet, keep
   RPC on localhost and use SSH tunnels:

   ```bash
   ssh -L 8545:127.0.0.1:8545 user@vps
   ```

   If you later expose P2P, allow TCP `30333-30335` and leave RPC firewalled.

4. Create wallets on your workstation, point `--rpc` at the tunnel, and mine or
   transfer as in the local instructions. Use `--chain testnet` if you run
   `icld-node` outside Docker.

5. Watch sync:

   ```bash
   curl -s http://127.0.0.1:8545 -H 'content-type: application/json' \
     -d '{"jsonrpc":"2.0","id":1,"method":"icld_getChainInfo","params":{}}'
   ```

   `height` should advance, and node2/node3 should report the same tip.

Prefer [deploy/README.md](deploy/README.md) for a public-testnet host. Keep RPC
on localhost. Testnet coins have no real value.

## JSON-RPC methods

POST `/` with JSON-RPC 2.0:

- `icld_getChainInfo`
- `icld_getBalance` `{ "address": "icld1…" }`
- `icld_getNonce` `{ "address": "icld1…" }`
- `icld_getNextNonce` `{ "address": "icld1…" }` (confirmed nonce plus pending mempool txs)
- `icld_sendRawTransaction` `{ "tx": "<bincode hex>" }`
- `icld_getBlock` `{ "height": 1 }` or `{ "hash": "…" }`
- `icld_getTransaction` `{ "txid": "…" }`
- `icld_getBlocks` `{ "from": 0, "limit": 20 }`
- `icld_getAddress` `{ "address": "icld1…" }`
- `icld_getNetworkStats`

`GET /health` returns a simple liveness object.

## Still required before mainnet

This prototype is **not** ready for a public currency launch. Before mainnet:

1. Independent cryptography and protocol audit (ML-DSA usage, sighash, PoW,
   difficulty, P2P handshake, RPC).
2. Legal review (issuance, mining, consumer protection, sanctions, marketing).
3. A production explorer with an index, beyond the lightweight testnet explorer.
4. A GUI wallet with encrypted key storage and hardware-wallet support if
   applicable.
5. Hardening of ML-KEM P2P: peer identity, eclipse/sybil resistance, and
   connection limits. The hybrid handshake is present; the surrounding network
   stack is still prototype code.
6. Live public seed nodes. The default seed list is empty until operators
   publish hostnames.
7. Replace `bincode` 1.x. The crate is unmaintained and must be replaced before
   mainnet. The testnet wire format still uses it so existing nodes stay compatible.
8. ASIC-resistant PoW (RandomX or equivalent) with public benchmarks.
9. Encrypted wallet files, mnemonic backup, and key-derivation standards.
10. Fee market / DoS limits sized for 3 KiB+ signatures.
11. Reproducible builds, signed releases, and a vulnerability disclosure policy.
12. Longer-running public testnet with external miners and upgrade rehearsals.

Until those items are done, treat every ICLD balance on this software as
worthless test data.

## Project website

The static site lives in `website/`. Brand notes are in `docs/BRAND.md`.

```bash
./website/build.sh
```

Deploy the contents of `website/dist` to any static host. See `website/README.md`.

## License

Licensed under either of

- Apache License, Version 2.0 ([LICENSE-APACHE](LICENSE-APACHE))
- MIT license ([LICENSE-MIT](LICENSE-MIT))

at your option. See [LICENSE](LICENSE).

Unless you explicitly state otherwise, any contribution intentionally submitted
for inclusion in this project shall be dual-licensed as above, without any
additional terms or conditions.

## Security and conduct

- Security reports: [SECURITY.md](SECURITY.md)
- Contribution guide: [CONTRIBUTING.md](CONTRIBUTING.md)
- Code of conduct: [CODE_OF_CONDUCT.md](CODE_OF_CONDUCT.md)

