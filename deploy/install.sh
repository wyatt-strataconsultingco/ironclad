#!/usr/bin/env bash
# One-command Ironclad testnet node install for Ubuntu 22.04/24.04 (x86_64 and ARM64).
# TESTNET ONLY. UNAUDITED. No real value.
set -euo pipefail

if [[ ${EUID} -ne 0 ]]; then
  echo "Run as root: sudo $0" >&2
  exit 1
fi

. /etc/os-release
if [[ "${ID}" != "ubuntu" || ( "${VERSION_ID}" != "22.04" && "${VERSION_ID}" != "24.04" ) ]]; then
  echo "This installer supports Ubuntu 22.04 and 24.04 only." >&2
  exit 1
fi

ARCH="$(uname -m)"
case "${ARCH}" in
  x86_64) REL_ARCH="linux-x86_64" ;;
  aarch64|arm64) REL_ARCH="linux-aarch64" ;;
  *) echo "Unsupported architecture: ${ARCH}" >&2; exit 1 ;;
esac

REPO_URL="${IRONCLAD_REPO_URL:-https://github.com/wyatt-strataconsultingco/ironclad}"
RELEASE_BASE="${IRONCLAD_RELEASE_BASE:-${REPO_URL}/releases/latest/download}"
PREFIX=/usr/local/bin
DATA_DIR=/var/lib/ironclad
CONF_DIR=/etc/ironclad

export DEBIAN_FRONTEND=noninteractive
apt-get update
apt-get install -y --no-install-recommends ca-certificates curl tar ufw

id -u ironclad >/dev/null 2>&1 || useradd --system --home "${DATA_DIR}" --shell /usr/sbin/nologin ironclad
mkdir -p "${DATA_DIR}" "${CONF_DIR}"
chown ironclad:ironclad "${DATA_DIR}"

TMP="$(mktemp -d)"
trap 'rm -rf "${TMP}"' EXIT

installed=0
if curl -fsSL "${RELEASE_BASE}/icld-${REL_ARCH}.tar.gz" -o "${TMP}/icld.tar.gz"; then
  tar -C "${TMP}" -xzf "${TMP}/icld.tar.gz"
  install -m 0755 "${TMP}/icld-node" "${PREFIX}/icld-node"
  install -m 0755 "${TMP}/icld-wallet" "${PREFIX}/icld-wallet"
  if [[ -f "${TMP}/icld-faucet" ]]; then
    install -m 0755 "${TMP}/icld-faucet" "${PREFIX}/icld-faucet"
  fi
  installed=1
fi

if [[ "${installed}" -eq 0 ]]; then
  echo "No published release found; building from source."
  apt-get install -y --no-install-recommends build-essential pkg-config git curl
  if ! command -v cargo >/dev/null 2>&1; then
    curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y
    # shellcheck disable=SC1091
    source "${HOME}/.cargo/env"
  fi
  SRC="${TMP}/src"
  git clone --depth 1 "${REPO_URL}" "${SRC}"
  (cd "${SRC}" && cargo build --release --bins)
  install -m 0755 "${SRC}/target/release/icld-node" "${PREFIX}/icld-node"
  install -m 0755 "${SRC}/target/release/icld-wallet" "${PREFIX}/icld-wallet"
  install -m 0755 "${SRC}/target/release/icld-faucet" "${PREFIX}/icld-faucet"
fi

if [[ -f deploy/icld-node.service ]]; then
  install -m 0644 deploy/icld-node.service /etc/systemd/system/icld-node.service
elif [[ -f "$(dirname "$0")/icld-node.service" ]]; then
  install -m 0644 "$(dirname "$0")/icld-node.service" /etc/systemd/system/icld-node.service
else
  cat >/etc/systemd/system/icld-node.service <<'EOF'
[Unit]
Description=Ironclad ICLD testnet node (TESTNET ONLY, unaudited, no real value)
After=network-online.target
Wants=network-online.target

[Service]
Type=simple
User=ironclad
Group=ironclad
WorkingDirectory=/var/lib/ironclad
Environment=RUST_LOG=info
ExecStart=/usr/local/bin/icld-node --config /etc/ironclad/testnet.toml
Restart=on-failure
RestartSec=5
NoNewPrivileges=true

[Install]
WantedBy=multi-user.target
EOF
fi

if [[ -f config/testnet.toml ]]; then
  install -m 0644 config/testnet.toml "${CONF_DIR}/testnet.toml"
elif [[ -f "$(dirname "$0")/../config/testnet.toml" ]]; then
  install -m 0644 "$(dirname "$0")/../config/testnet.toml" "${CONF_DIR}/testnet.toml"
else
  cat >"${CONF_DIR}/testnet.toml" <<'EOF'
chain = "testnet"
data_dir = "/var/lib/ironclad"
rpc = "127.0.0.1:8545"
p2p = "0.0.0.0:30333"
seeds = ["seed.ironclad-testnet.example:30333"]
peers = []
mine = false
EOF
fi

# Keep data_dir aligned with the service account.
sed -i 's|^data_dir = .*|data_dir = "/var/lib/ironclad"|' "${CONF_DIR}/testnet.toml"
sed -i 's|^rpc = .*|rpc = "127.0.0.1:8545"|' "${CONF_DIR}/testnet.toml"

# Firewall: P2P open, RPC stays on localhost.
ufw allow OpenSSH
ufw allow 30333/tcp comment 'Ironclad P2P'
ufw --force enable || true

systemctl daemon-reload
systemctl enable --now icld-node.service

echo
echo "Ironclad testnet node installed."
echo "TESTNET ONLY. UNAUDITED. No real value."
echo "RPC is bound to 127.0.0.1:8545. P2P listens on 30333."
echo "Status: systemctl status icld-node"
echo "Logs:   journalctl -u icld-node -f"
