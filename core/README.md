# core/ — cœur Rust

Workspace Cargo contenant le domaine et ses adaptateurs (architecture hexagonale).
Créé en M1, peuplé de M2 à M9 ; voir `docs/ARCHITECTURE.md` pour le détail des responsabilités.

```
core/
├── Cargo.toml          # workspace, lints, profil de build
├── deny.toml           # cargo-deny : licences, avis, sources, doublons
├── rust-toolchain.toml
├── rustfmt.toml
├── pixelity-core/        # domaine pur : document, calques, tuiles, couleur/profils, réglages, histogramme, composition, historique, sélections, pinceau, recadrage
├── pixelity-app/         # cas d'usage, ports (dont DocumentJournal), SessionArchive, SessionState, SessionActor
├── pixelity-render-cpu/  # composition CPU déterministe, cache, viewport, goldens (24), benchmarks
├── pixelity-render-gpu/  # viewport temps réel wgpu, surface Android zéro-copie (M9)
├── pixelity-io/          # codecs réels PNG/JPEG/WebP/TIFF + HEIC, EXIF/orientation/ICC, .imgn 1.0, WAL (M6)
├── pixelity-color/       # profils ICC (lcms2), conversions RGBA8, validation ΔE00 (M5)
├── pixelity-ml/          # ONNX (feature-gated, M8+)
├── pixelity-ffi/         # pont Flutter (seul crate exposé à Dart), contrat 0.7.0
├── pixelity-bench/       # mesures de latence du cœur
└── pixelity-render-cpu/tests/golden/  # corpus et images attendues (M3 + M4 + 8 M5 = 24)
```

## Rôle des crates

| Crate | Rôle | M6 |
|---|---|---|
| `pixelity-core` | Modèle pur : `Document`, calques, tuiles 256², `BlendMode` (27), composition, `DocHistory`, `ControlStore`, `Preview`, métriques, primitives raster, `selection`, `paint`, `crop`, transformations affines, `color::ColorProfile` (5 profils purs), `adjustments` + `adjustment_descriptors` (18 opérateurs), `histogram`. Aucune E/S, aucune horloge, aucun GPU. | inchangé depuis M5 |
| `pixelity-app` | `SessionState` (état privé), `SessionCommand` (intentions), `SessionActor` (thread propriétaire + renderer), `SessionSnapshot` / `SessionEvent`, `SessionError`, ports (traits), `SessionArchive`, démonstration. | `SessionArchive`, port `DocumentJournal`, `OpenArchive`, journal avant acquittement (best effort), `to_archive()`/`render_document()` |
| `pixelity-render-cpu` | Composition parallèle (`rayon`), cache LRU versionné, viewport, goldens (24), benchmarks composition 12 MP + trait pinceau + réglages. | inchangé ; 24 goldens M3/M4/M5 verts, corpus M5 |
| `pixelity-render-gpu` | Viewport temps réel `wgpu` : calques, masques, groupes, 27 modes de fusion, réglages ponctuels, effets/texte/vecteur/styles, surface Android zéro-copie, diagnostics. | implémenté (feature `gpu` active par défaut dans `pixelity-ffi`) |
| `pixelity-io` | Codecs réels PNG/JPEG/WebP/TIFF via `image = 0.25.8`, HEIC en lecture via `heif-oxide`, EXIF/orientation/DPI/ICC (`kamadak-exif`), conteneur `.imgn` 1.0 (ZIP/DEFLATE déterministe, tuiles brutes `.imgnr`, atomique), WAL `WalJournal`. | livré ; 26 tests d'intégration (17 codec, 5 imgn, 4 wal), `io_bench` |
| `pixelity-color` | Profils ICC, conversions `lcms2`, validation ΔE00 ; port `ColorEngine` (`LcmsColorEngine`). LUT 3D non livrée (reste différée). | inchangé (7 tests d'intégration, ΔE00 moyen ≤ 0,005 vs `lcms2`) |
| `pixelity-ml` | Inférence ONNX optionnelle (M11). | squelette compilant |
| `pixelity-ffi` | Seul crate à parler à Dart : `SessionHandle` opaque, méthodes typées, stream d'événements, frames de viewport, DTO plats, `PixelityError` (**contrat 0.7.0**). | M6 : export réel, `.imgn`, import, WAL ; M7 : vecteur/texte/styles ; M9 : sélection GPU, diagnostic renderer, `presentViewport`, surface zéro-copie Android (`android_surface.rs`, exception `unsafe` ADR-0035) |
| `pixelity-bench` | Mesure p50/p95/p99 de l'aller-retour commande → instantané. | inchangé ; performances mesurées par `compose_bench.rs`, `stroke_bench.rs`, `adjustment_bench.rs` et `io_bench.rs` |

Règles :

- `pixelity-core` ne dépend ni de l'OS, ni du GPU, ni du disque, ni de l'horloge.
- Les adaptateurs implémentent les traits définis dans `pixelity-app`.
- `pixelity-ffi` est le seul point d'entrée pour l'interface et ne contient aucune règle métier.
- `pixelity-render-gpu` reste sûr ; seul `pixelity-ffi/src/android_surface.rs` (Android) porte l'exception `unsafe` bornée de l'ADR-0035.

## Flux d'une commande

```
Dart (FfiSession)
  ├─ file de Future(s)                       ordre observable malgré le pool FRB
  └─ fonction FFI typée (SessionHandle)
       └─ SessionActor :: dispatch(SessionCommand)
            ├─ canal FIFO (mpsc)                ordre garanti
            ├─ thread « pixelity-session »        possède SessionState
            │    └─ apply() : mutation + generation += 1
            ├─ cache d'instantané (Arc<Mutex>)   snapshot() : mutex bref
            └─ SessionEvent { generation, kind, snapshot }
                 └─ Stream Dart → FfiSession → ChangeNotifier → écrans
```

Le coalescing est fait par l'acteur : toutes les commandes déjà en attente forment un lot, un
seul événement est émis avec l'instantané final. Voir
[`docs/adr/0016-acteur-de-session.md`](../docs/adr/0016-acteur-de-session.md).

## Commandes

À partir de `core/` :

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo deny check
cargo run -p pixelity-bench --bin latency -- 1000 3 # p50/p95/p99, 3 séries, échec si p95 ≥ 16 ms
cargo run -p pixelity-render-cpu --release --example compose_bench -- --budget-ms 120
cargo run -p pixelity-render-cpu --release --example stroke_bench -- --budget-ms 8.33
cargo run -p pixelity-render-cpu --release --example adjustment_bench -- --preview-budget-ms 33.33 --full-budget-ms 300
cargo run -p pixelity-io --release --example io_bench -- --decode-budget-ms 1500 --export-budget-ms 800
cargo test -p pixelity-io
cargo test -p pixelity-color --test color
```

Les mesures M5 (preview slider 30 fps, réglage 12 MP, ΔE00) sont consignées dans
[`docs/benchmarks/M5-couleur.md`](../docs/benchmarks/M5-couleur.md) ; celles de M6
(ouverture 12 MP 29,12 ms, export JPEG 12 MP 186,08 ms, aller-retour `.imgn`
190,96 ms / 27,17 ms) dans [`docs/benchmarks/M6-io.md`](../docs/benchmarks/M6-io.md).

Build de la bibliothèque hôte pour le pont Flutter :

```bash
cargo build -p pixelity-ffi
# macOS  : target/debug/libpixelity_ffi.dylib
# Linux  : target/debug/libpixelity_ffi.so
```

Build Android (diagnostic, hors cargokit), depuis la racine du dépôt :

```bash
./tools/build_rust_android.sh              # arm64-v8a + x86_64, debug
./tools/build_rust_android.sh --release    # release
```

La porte complète (Rust + Flutter + test FFI) est `./tools/check.sh`.
