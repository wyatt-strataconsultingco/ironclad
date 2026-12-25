# Ironclad public testnet deployment kit

**TESTNET ONLY. UNAUDITED. No real value.**

This directory installs a public-testnet node and, optionally, an explorer and
faucet. Testnet coins are worthless test data.

Public testnet identity:

| Field | Value |
| --- | --- |
| Chain id | `icld-testnet-1` |
| Genesis timestamp | `1767225600` (2026-01-01 00:00:00 UTC) |
| Genesis message | `Ironclad ICLD public testnet icld-testnet-1. Testnet only, unaudited, no real value.` |
| DNS seed placeholder | `seed.ironclad-testnet.example:30333` |
| P2P | TCP `30333` |
| RPC | `127.0.0.1:8545` (localhost only) |

Replace the DNS seed placeholder with a live hostname before inviting the public
to join. Until then, pass `--peers host:30333` or set `peers` in the config.

## Ubuntu 22.04 / 24.04 (x86_64 and ARM64)

From a clone of this repository:

```bash
sudo ./deploy/install.sh
```

The script:

- installs `icld-node`, `icld-wallet`, and `icld-faucet`
- writes `/etc/ironclad/testnet.toml`
- installs the systemd unit `icld-node.service`
- opens P2P port `30333`
- leaves RPC bound to localhost

Check the node:

```bash
systemctl status icld-node
curl -s http://127.0.0.1:8545 -H 'content-type: application/json' \
  -d '{"jsonrpc":"2.0","id":1,"method":"icld_getChainInfo","params":{}}'
```

## Docker Compose: node + explorer + faucet + Caddy

```bash
cp deploy/.env.example deploy/.env
# Set ICLD_DOMAIN to your hostname for automatic HTTPS.
docker compose -f deploy/docker-compose.yml --env-file deploy/.env up --build -d
```

Caddy serves:

- `/` explorer
- `/rpc` node JSON-RPC
- `/faucet/` faucet

Fund the faucet after the miner has a balance:

```bash
FAUCET=$(docker compose -f deploy/docker-compose.yml exec -T faucet icld-wallet address --wallet /data/faucet.wallet.json)
MINER=$(docker compose -f deploy/docker-compose.yml exec -T node icld-wallet address --wallet /data/miner.wallet.json)
docker compose -f deploy/docker-compose.yml exec node icld-wallet transfer \
  --wallet /data/miner.wallet.json \
  --to "$FAUCET" \
  --amount 1000 \
  --rpc http://127.0.0.1:8545
```

Captcha stays off until `CAPTCHA_VERIFY_URL` is set. Put the matching secret in
`FAUCET_CAPTCHA_SECRET`. Do not commit secrets.

## Oracle Cloud Always Free (Ampere ARM64)

Oracle Always Free Ampere instances are Ubuntu ARM64. Use the install script
above, or the Compose kit.

1. Create an Always Free VM.Standard.A1.Flex instance with Ubuntu 22.04 or 24.04.
2. In the Oracle security list / NSG, allow TCP `22`, `80`, `443`, and `30333`.
   Do **not** open RPC `8545` to the internet.
3. SSH in and clone the public GitHub repository:

   ```bash
   sudo apt-get update
   sudo apt-get install -y git
   git clone https://github.com/wyatt-strataconsultingco/ironclad.git
   cd ironclad
   sudo ./deploy/install.sh
   ```

4. Point DNS for your hostname at the instance public IP. For the explorer and
   faucet, use the Compose kit and set `ICLD_DOMAIN`.
5. Confirm P2P is reachable on `30333` and that RPC answers only on localhost.

Ampere is `linux-aarch64`. Release artifacts use that name.

## Windows PC with Cloudflare Tunnel

A Windows PC can run a node and publish the explorer/faucet without opening
inbound ports, using Cloudflare Tunnel.

1. Install the Windows release zip from GitHub Releases, or build with Rust.
2. Create `C:\ironclad\testnet.toml` from `config/testnet.toml`. Keep
   `rpc = "127.0.0.1:8545"`.
3. Start the node:

   ```powershell
   icld-node.exe --config C:\ironclad\testnet.toml
   ```

4. Install [cloudflared](https://developers.cloudflare.com/cloudflare-one/connections/connect-networks/downloads/).
5. Create a tunnel and route hostnames, for example:

   ```powershell
   cloudflared tunnel login
   cloudflared tunnel create icld-testnet
   cloudflared tunnel route dns icld-testnet explorer.example.com
   ```

6. Point the tunnel at local services only:

   ```yaml
   ingress:
     - hostname: explorer.example.com
       service: http://127.0.0.1:8080
     - hostname: faucet.example.com
       service: http://127.0.0.1:8081
     - service: http_status:404
   ```

   Serve `explorer/` on `127.0.0.1:8080` with any static file server, and run
   `icld-faucet.exe` on `127.0.0.1:8081`. Keep RPC on localhost; do not publish
   `8545` through the tunnel unless you intend a private admin path.

7. Allow outbound P2P. If this PC should accept inbound peers, forward TCP
   `30333` or use a VPS seed instead.

Windows Firewall: allow `icld-node.exe` for P2P if you want inbound peers. Keep
RPC blocked from the LAN unless you need it.

## Notices

Testnet only, unaudited, no real value. Do not reuse wallets or seeds on any
future network. Do not describe tICLD as having a price or cash value.
