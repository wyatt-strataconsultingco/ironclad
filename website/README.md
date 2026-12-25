# Ironclad website

Static project site for Ironclad (ICLD). Testnet only, unaudited, no real value.

Brand: see `docs/BRAND.md`. Tagline: Built to outlast.

## Build

One command from the repository root:

```bash
./website/build.sh
```

That installs dependencies and writes the static output to `website/dist`.

For local preview:

```bash
npm run dev
```

## Deploy as a static site

Upload the contents of `website/dist` to any static host.

Examples:

```bash
# local check of the production build
npm run preview

# any static host that serves a directory
npx --yes serve dist
```

On a VPS, copy `dist/` to the web root, for example `/var/www/ironclad`, and point nginx or Caddy at that directory. No server-side runtime is required.

Do not publish this site as a mainnet launch page. Keep the testnet notice visible.
