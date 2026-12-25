# Ironclad brand

Quiet, premium, and minimal. The site is written for a general audience, not only for crypto specialists.

## Tagline and values

- Tagline: **Built to outlast.**
- Values: **Secure**, **Fair**, **Enduring**

Copy should speak to security, fairness, durability, and simplicity. Do not use price, returns, or investment language. Keep the notice: **Testnet only, unaudited, no real value.**

## Palette

| Role | Name | Hex |
| --- | --- | --- |
| Main light background | Paper | `#F5F4F1` |
| Text and dark sections | Graphite | `#14181C` |
| Small accent, links, buttons | Iron Blue | `#3F5A6B` |
| Rare highlight only | Brushed Brass | `#A8875A` |

Steel neutrals sit between Paper and Graphite:

| Token | Hex | Use |
| --- | --- | --- |
| Steel 100 | `#ECEAE6` | Soft fills |
| Steel 200 | `#DDD9D2` | Hairline borders |
| Steel 400 | `#8B9196` | Quiet UI chrome |
| Steel 600 | `#5C656C` | Secondary text |

Most pages use a Paper background and Graphite type. Dark Graphite sections are used sparingly.

## Type

- **Inter** for all UI and headings.
- Wordmark: uppercase `IRONCLAD` in Inter, weight 600, letter-spacing about `0.24em`.
- **IBM Plex Mono** for addresses, numbers, and code.

## Logomark

A shield/ingot with an I slot. Use it in the header next to the wordmark, and as the favicon.

On light backgrounds the mark is Graphite `#14181C`. On dark backgrounds the fill is Paper `#F5F4F1`.

Header / light background:

```svg
<svg xmlns="http://www.w3.org/2000/svg" width="120" height="180" viewBox="0 0 120 180"><defs><mask id="slotmask" maskUnits="userSpaceOnUse" x="0" y="0" width="120" height="180"><rect x="0" y="0" width="120" height="180" fill="#fff"/><path d="M60,44 L60,134" stroke="#000" stroke-width="9" stroke-linecap="round" fill="none"/></mask></defs><g><path d="M60,6 C34,6 12,26 12,54 L12,104 C12,132 32,156 56,172 Q60,175 64,172 C88,156 108,132 108,104 L108,54 C108,26 86,6 60,6 Z" fill="#14181C" mask="url(#slotmask)"/></g></svg>
```

Favicon:

```svg
<svg xmlns="http://www.w3.org/2000/svg" width="64" height="64" viewBox="0 0 64 64"><defs><mask id="slotmask" maskUnits="userSpaceOnUse" x="0" y="0" width="120" height="180"><rect x="0" y="0" width="120" height="180" fill="#fff"/><path d="M60,44 L60,134" stroke="#000" stroke-width="9" stroke-linecap="round" fill="none"/></mask></defs><rect width="64" height="64" rx="14" fill="#14181C"/><g transform="translate(17.33,10.00) scale(0.2444)"><path d="M60,6 C34,6 12,26 12,54 L12,104 C12,132 32,156 56,172 Q60,175 64,172 C88,156 108,132 108,104 L108,54 C108,26 86,6 60,6 Z" fill="#F5F4F1" mask="url(#slotmask)"/></g></svg>
```

Site files: `website/public/logomark.svg`, `website/public/logomark-light.svg`, `website/public/favicon.svg`.
