# core/ — cœur Rust

Workspace Cargo contenant le domaine et ses adaptateurs (architecture hexagonale).
Créé en M1, peuplé en M2 ; voir `docs/ARCHITECTURE.md` pour le détail des responsabilités.

```
core/
├── Cargo.toml          # workspace, lints, profil de build
├── deny.toml           # cargo-deny : licences, avis, sources, doublons
├── rust-toolchain.toml
├── rustfmt.toml
├── imagin-core/        # domaine pur : document, calques, couleur, historique, contrôles
├── imagin-app/         # cas d'usage, ports, SessionState, SessionActor
├── imagin-render-cpu/  # rendu de référence déterministe (M3+)
├── imagin-render-gpu/  # rendu temps réel (wgpu, M8+)
├── imagin-io/          # codecs, conteneur .imgn, EXIF (M6+)
├── imagin-color/       # ICC, LUT, ΔE00 (M5+)
├── imagin-ml/          # ONNX (feature-gated, M8+)
├── imagin-ffi/         # pont Flutter (seul crate exposé à Dart)
├── imagin-bench/       # mesures de latence du cœur
└── tests/golden/       # corpus et images attendues (assets produits par nous)
```

## Rôle des crates

| Crate | Rôle | M2 |
|---|---|---|
| `imagin-core` | Modèle pur : `Document`, `Layer`, `History`, `ControlStore`, `Preview`, export simulé. Aucune E/S, aucune horloge, aucun GPU. | état de démonstration et règles observables de M1 |
| `imagin-app` | `SessionState` (état privé), `SessionCommand` (intentions), `SessionActor` (thread propriétaire), `SessionSnapshot` / `SessionEvent`, `SessionError`, ports (traits). | cœur de la session |
| `imagin-render-cpu` | Rendu de référence déterministe, goldens, export (M3). | squelette compilant |
| `imagin-render-gpu` | Viewport temps réel `wgpu` (M8). | squelette compilant |
| `imagin-io` | Décodage/encodage, EXIF, conteneur `.imgn` (M6). | squelette compilant |
| `imagin-color` | Profils ICC, conversions, LUT 3D (M5). | squelette compilant |
| `imagin-ml` | Inférence ONNX optionnelle (M8). | squelette compilant |
| `imagin-ffi` | Seul crate à parler à Dart : `SessionHandle` opaque, méthodes typées, stream d'événements, DTO plats, `ImaginError`. | surface du pont |
| `imagin-bench` | Mesure p50/p95/p99 de l'aller-retour commande → instantané. | `cargo run -p imagin-bench --bin latency` |

Règles :

- `imagin-core` ne dépend ni de l'OS, ni du GPU, ni du disque, ni de l'horloge.
- Les adaptateurs implémentent les traits définis dans `imagin-app`.
- `imagin-ffi` est le seul point d'entrée pour l'interface et ne contient aucune règle métier.
- Aucune dépendance vers `reference/`.

## Flux d'une commande

```
Dart (FfiSession)
  ├─ file de Future(s)                       ordre observable malgré le pool FRB
  └─ fonction FFI typée (SessionHandle)
       └─ SessionActor :: dispatch(SessionCommand)
            ├─ canal FIFO (mpsc)                ordre garanti
            ├─ thread « imagin-session »        possède SessionState
            │    └─ apply() : mutation + generation += 1
            ├─ cache d'instantané (Arc<Mutex>)   lecture non bloquante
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
cargo run -p imagin-bench --bin latency -- 1000   # p50/p95/p99, échec si p95 ≥ 16 ms
```

Build de la bibliothèque hôte pour le pont Flutter :

```bash
cargo build -p imagin-ffi
# macOS  : target/debug/libimagin_ffi.dylib
# Linux  : target/debug/libimagin_ffi.so
```

Build Android (diagnostic, hors cargokit), depuis la racine du dépôt :

```bash
./tools/build_rust_android.sh              # arm64-v8a + x86_64, debug
./tools/build_rust_android.sh --release    # release
```

La porte complète (Rust + Flutter + test FFI) est `./tools/check.sh`.
