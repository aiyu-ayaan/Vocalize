# Vocalize — Logo & Brand Usage Guide

## Concept: Kinetic Wave

Four 15° forward-leaning acoustic pillars expressing live, low-latency voice typing without microphone or cloud clichés, set inside Vocalize's native dark-mode surface (`#24262C` → `#1A1C21`).

## Master Files (`assets/icons/`)

| File | Use |
| --- | --- |
| `vocalize.svg` / `vocalize-logo.png` | Primary full-colour app icon (AppImage, desktop launcher, dock, README) |
| `vocalize-symbol.svg` | Standalone 4-bar symbol (transparent background, print, badges) |
| `vocalize-symbol-small.svg` | 3-bar optical small-size cut for `16 px` – `24 px` (favicons, system tray, title bar) |
| `vocalize-horizontal.svg` | Horizontal lockup with outlined `Inter SemiBold` wordmark (light backgrounds) |
| `vocalize-horizontal-dark.svg` | Horizontal lockup with `#F2F3F5` outlined wordmark (dark backgrounds) |
| `vocalize-stacked.svg` | Stacked vertical lockup (hero headers, release cards, social thumbnails) |
| `kit/` | Monochrome (`black`, `white`, `#246BDB`), favicons (`favicon.ico`, PNG set, `site.webmanifest`), and 1200 px lockup PNGs |

All lockup wordmarks are converted to vector `<path>` outlines from the bundled `Inter-SemiBold.ttf` (OFL-1.1) — zero font dependencies.

## Colour Palette (Synced with `src/ui/kit.rs`)

| Token | HEX | RGB | Role |
| --- | --- | --- | --- |
| Chrome Dark | `#1A1C21` | `26, 28, 33` | Tile lower stop, dark app chrome |
| Page Dark | `#24262C` | `36, 38, 44` | Tile upper stop, dark page surface |
| Hairline | `#40444E` | `64, 68, 78` | Tile specular rim border |
| Accent Wash | `#2F4F86` | `47, 79, 134` | Deep blue pillar base |
| Accent Fill | `#246BDB` | `36, 107, 219` | Primary brand blue (flat mono master) |
| Accent Light | `#8CBAFF` | `140, 186, 255` | Luminous pillar highlight |
| Ink Light | `#F2F3F5` | `242, 243, 245` | Peak specular highlight & dark-mode wordmark |
| Ink Dark | `#1C1E24` | `28, 30, 36` | Light-mode wordmark |

## Clear Space & Minimum Sizes

- **Clear space**: Keep a minimum padding equal to the width of one wave pillar (`1u` ≈ 12% of icon width) around all sides of the icon or lockup.
- **Minimum size**:
  - `vocalize.svg` (4-bar app icon): `≥ 24 px`
  - `vocalize-symbol-small.svg` (3-bar optical cut): `16 px` – `24 px`
  - `vocalize-horizontal.svg`: `≥ 120 px` wide

## Do Not

- Do not rotate, mirror, or straighten the 15° pillar slant.
- Do not add drop shadows, outer glows, or extra colours outside the `kit.rs` palette.
- Do not re-typeset the wordmark in another font or stretch the lockup non-proportionally.
- Do not place the light-mode wordmark (`#1C1E24`) on dark surfaces; use `vocalize-horizontal-dark.svg`.
