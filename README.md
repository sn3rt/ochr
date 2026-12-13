# ochr

An image-to-palette generator written in Rust, built to feed downstream theme generators with a structured JSON color system and a compact color-table PNG.

## Features

- **Perceptual Oklab/Oklch pipeline**: Deterministic K-Means++ extraction in Oklab with salience scoring so subtle vivid accents are preserved alongside dominant tones.
- **Full theme-ready color system**:
  - **9 × 12-step tonal ramps** (`25` → `950`): `neutral`, `neutral_variant`, `primary`, `secondary`, `tertiary`, `error`, `warning`, `success`, `info`, gamut-mapped cleanly into sRGB.
  - **Dark & light mode schemes** (`--mode dark|light|both`): layered surfaces, foregrounds, borders, accent interactive states (`base`, `hover`, `active`, `container`, `on_base`, `on_container`), semantic roles, and hue-harmonized **ANSI-16** terminal colors.
  - **Contrast guarantees & metadata**: WCAG 2.1 contrast ratios/grades and APCA `Lc` values computed and verified for foregrounds, accents, and ANSI colors.
  - **Rich color values**: Every token includes `hex`, `rgb`, `hsl`, and `oklch`.
- **Minimal Table PNG preview**: Compact tonal ramp strips plus both dark (on dark background) and light (on light background) scheme rows with `#rrggbb` hex codes — always showing both polarities regardless of `--mode`.

## Development Environment (Nix + direnv)

```bash
direnv allow
```

Or enter the dev shell manually:

```bash
nix develop
```

## Usage

```bash
cargo run -- path/to/image.png
```

Common options:

```bash
ochr wallpaper.jpg \
  --output palette.json \
  --png palette.png \
  --mode both \
  --harmonize 0.35 \
  --chroma-boost 1.0 \
  --contrast standard \
  --cell-size 64
```

Run `ochr --help` for the full CLI reference.

### Lua output

`--lua palette.lua` also writes the palette as a Lua module, for configs that
are Lua themselves:

```lua
local P = require("palette")
P.s.surfaces.background   -- "#14181d": every color is its hex string
P.ramps.primary[500]      -- ramp stops are numeric keys
P.mode                    -- "dark" or "light": the scheme `P.s` is
P.meta.source_path        -- the image's absolute path, e.g. for a wallpaper
```

`P.s` is the only scheme generated or, with `--mode both`, the one the image
suggests; both stay under `P.schemes`. Contrast metadata and the `rgb`/`hsl`/
`oklch` forms are left out (they are in the JSON). `meta.source_path` is in the
JSON too (schema 1.1.0).
