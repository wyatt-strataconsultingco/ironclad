# Contributing to Ironclad

Thank you for considering a contribution. Ironclad is a **testnet-only,
unaudited** prototype. Do not use it with real funds.

By participating, you agree to follow the [Code of Conduct](CODE_OF_CONDUCT.md).

## Before you start

- Read the [README](README.md), including the testnet and unaudited notices.
- For security issues, follow [SECURITY.md](SECURITY.md). Do not open a public
  issue for a vulnerability.
- Keep pull requests focused. One change, or one closely related set of
  changes, is easier to review.

## Development

Requirements:

- Linux x86_64
- Rust stable 1.87 or newer
- Docker Engine and Docker Compose, if you run the three-node testnet

```bash
cargo build --bins
cargo test
```

The website lives in `website/`:

```bash
./website/build.sh
```

## Pull requests

1. Fork or branch from `main`.
2. Make the change and add or update tests when behavior changes.
3. Run `cargo test` before you open the pull request.
4. Describe what changed and why. Note any consensus, cryptography, or
   tokenomics impact.

Do not commit wallet files, seeds, private keys, API tokens, or machine-local
paths.

## Licensing of contributions

Unless you state otherwise, any contribution you intentionally submit for
inclusion in Ironclad is dual-licensed under MIT or Apache-2.0, at the
recipient's option, as described in [LICENSE](LICENSE).

## What we will not merge

- Changes that present testnet ICLD as having real value
- Price, returns, or investment claims
- Unaudited claims that the software is ready for mainnet
