<div align="center">

<img src="website/play/icon-512.png" width="128" height="128" alt="Pixelity icon">

# Pixelity

**Layered image editor, complete and non-destructive — on Android, coming soon to macOS.**

Non-destructive layers, 30+ effects, advanced retouching and real-time GPU rendering
in an interface built for touch and stylus. **100% local, no account, no cloud.**

<a href="https://play.google.com/store/apps/details?id=fr.dynatech.pixelity">
  <img src="https://play.google.com/intl/en_us/badges/static/images/badges/en_badge_web_generic.png" alt="Get it on Google Play" height="68">
</a>

<sub>Android 7.0+ · French / English / Spanish · macOS coming soon</sub>

<br><br>

<img src="website/play/feature-graphic-1024x500.png" alt="Pixelity — layered image editor" width="760">

</div>

---

## Preview

<p align="center">
  <img src="website/play/screenshots/01-home.png" width="19%" alt="Home: new documents, recents and templates">
  <img src="website/play/screenshots/02-editor.png" width="19%" alt="Editor: full-bleed canvas, layers and floating panels">
  <img src="website/play/screenshots/03-adjustments.png" width="19%" alt="Adjustments: exposure, levels, curves, color and histogram">
  <img src="website/play/screenshots/04-effects.png" width="19%" alt="Effects: 31 non-destructive effects organized by category">
  <img src="website/play/screenshots/05-color.png" width="19%" alt="Color: color wheel, harmonies and swatches">
</p>

## What you can do with Pixelity

- **Non-destructive layers** — raster and vector layers, groups, bitmap and vector
  masks, clipping, layer styles (strokes, shadows, glows, bevel) and **27 blend modes**.
- **Color under control** — linear working space, ICC profiles (sRGB, Display P3,
  Adobe RGB), **18 non-destructive adjustments**, levels, curves, adjustment layers,
  before/after and histogram.
- **Vector & text** — 10 shapes, pen and freehand pen, node editing, boolean
  operations, rich text, text on path and **20 bundled OFL fonts**.
- **Effects & retouching** — **31 stackable, non-destructive effects** (blurs, distortions,
  stylization…), PatchMatch repair, clone stamp, smudge, ×1.5 to ×4 super-resolution,
  background removal, automatic enhancement and auto crop/straighten.
- **Real-time rendering** — [`wgpu`](docs/GPU.md) GPU engine enabled by default,
  zero-copy surface on Android and automatic CPU fallback on host. The canvas follows
  finger and stylus (pressure and tilt).
- **Formats & interoperability** — import JPEG, PNG, WebP, TIFF, HEIC, SVG and PSD;
  export PNG, JPEG, lossless WebP, TIFF, SVG and PSD; lossless native `.pixelity` format
  with autosave and crash recovery.
- **Privacy** — no data collected, no account, no trackers, no ads. Your images never
  leave your device. See the [privacy policy](website/privacy.html).

## Support Pixelity

Pixelity is an independent project. If you enjoy the app and find it useful, the best way
to support its development is to **buy it on Google Play**: every purchase helps fund
upcoming releases, the macOS port and new features.

<p align="center">
  <a href="https://play.google.com/store/apps/details?id=fr.dynatech.pixelity"><strong>Buy Pixelity on Google Play →</strong></a>
</p>

---

## Development

Business core in **Rust** (hexagonal architecture), interface in **Flutter**, typed
`flutter_rust_bridge` v2 bridge (FFI contract 0.7.0).

### Milestone status

| Milestone | Status |
|---|---|
| M1 — Complete interface (Flutter, local session) | ✅ |
| M2 — Rust skeleton + FFI bridge | ✅ |
| M3 — Document domain, tiles, compositing, undo | ✅ |
| M4 — Core tools (selection, brush, crop) | ✅ |
| M5 — Color and adjustments | ✅ |
| M6 — I/O and persistence | ✅ |
| M7 — Vector and text | ✅ |
| M8 — Effects, retouching and automation | ✅ |
| M9 — GPU rendering, performance, accessibility and polish | 🟡 in progress |
| M10 — macOS port | ⬜ |
| M11 — Local AI integration (optional) | 🔵 later |

Current focus: finalizing Android measurements, strict GPU/CPU parity, accessibility and
the macOS port. **PSD compatibility** is partially delivered (PSD import/export with
conversion report); see [`psd_compatibility.md`](psd_compatibility.md) and
[`docs/adr/0036`](docs/adr/0036-format-natif-pixelity-et-convertisseur-psd.md).

### Architecture

| Crate / module | Role |
|---|---|
| `core/pixelity-core` | Pure domain: document, layers, tiles, color/profiles, adjustments, history, selections, brush, crop, vector, text, styles, effects |
| `core/pixelity-app` | Use cases, ports, session, archive and journal |
| `core/pixelity-render-cpu` | Deterministic CPU rendering, rasterization, OFL fonts, goldens, benchmarks |
| `core/pixelity-render-gpu` | Real-time `wgpu` rendering and Android zero-copy surface |
| `core/pixelity-io` | PNG/JPEG/WebP/TIFF/HEIC codecs, EXIF/ICC, `.pixelity`, PSD, SVG, WAL |
| `core/pixelity-color` | ICC profiles, `lcms2` conversions, ΔE00 validation |
| `core/pixelity-ffi` | Flutter bridge (only crate exposed to Dart), contract 0.7.0 |
| `ui/` | Flutter application (Android first, macOS coming) |
| `website/` | Static showcase site and Google Play assets |
| `docs/` | Architecture, milestone reports, specifications, ADRs, benchmarks |
| `tools/` | Tooling (parity, image comparison, Android measurements, APK builds) |

```
core/                Rust workspace (hexagonal core)
  pixelity-core/       Pure domain
  pixelity-app/        Use cases + ports
  pixelity-render-cpu/ Deterministic CPU rendering
  pixelity-render-gpu/ wgpu GPU rendering
  pixelity-io/         Codecs and persistence
  pixelity-color/      ICC color management
  pixelity-ffi/        Flutter bridge
  pixelity-bench/      Latency measurements
ui/                  Flutter application
  lib/                 core · features · ui
  lib/src/rust/        Dart bindings generated by flutter_rust_bridge
  rust_builder/        Gradle integration (cargokit) for the FFI crate
  android/             Android project (NDK, SAF + FileProvider, zero-copy surface)
docs/                Technical documentation
website/             Static showcase site
tools/               Tooling
```

### Documentation

Full index: [`docs/README.md`](docs/README.md).

- [`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md) — hexagonal architecture, crates, FFI, rendering, persistence
- [`docs/FEATURES.md`](docs/FEATURES.md) — prioritized feature inventory
- [`docs/PARITY.md`](docs/PARITY.md) — functional parity dashboard (generated)
- [`docs/GPU.md`](docs/GPU.md) — GPU backend and zero-copy transport specification
- [`docs/PERFORMANCE.md`](docs/PERFORMANCE.md) — budgets, host measurements and Android campaign
- [`docs/ANDROID.md`](docs/ANDROID.md) — Android build, signing and integration
- [`docs/M9.md`](docs/M9.md) — M9 milestone status (GPU, performance, polish)
- [`docs/adr/`](docs/adr/README.md) — architecture decisions
- [`docs/benchmarks/`](docs/benchmarks/) — measurement reports (M3, M4, M5, M6, M8, M9, Fold 8, PSD)
- [`docs/analysis/specs/`](docs/analysis/specs/) — detailed functional specifications
- [`tools/README.md`](tools/README.md) — parity and comparison tooling
- [`core/README.md`](core/README.md) — Rust core: crate roles and commands
- [`ui/README.md`](ui/README.md) — Flutter application
- [`website/README.md`](website/README.md) — showcase site and Play Store assets

### Building from source

Prerequisites: recent stable Rust, stable Flutter, Android SDK/NDK, `cargo-ndk`,
`flutter_rust_bridge_codegen`, an Android device or API 31+ emulator.

```bash
# Signed Android APKs (arm64, armv7, x86_64) in dist/
./tools/build_apk.sh --split-per-abi

# Play Store bundle (.aab)
./tools/build_apk.sh --appbundle
```

Signing, keystore, verification and installation: [`docs/ANDROID.md`](docs/ANDROID.md).
Without `ui/android/key.properties`, the build falls back to debug signing. APKs, bundle
and checksums are written to `dist/` (not tracked).

```bash
# Rust + Flutter + FFI checks
./tools/check.sh

# Tooling tests (Node.js)
node --test tools/gen_parity.test.mjs tools/compare/*.test.mjs
```

Screenshots are generated by the application's code
(`PIXELITY_SCREENSHOTS=1 flutter test --update-goldens test/screenshots_test.dart`).
