# core/ — cœur Rust

Workspace Cargo contenant le domaine et ses adaptateurs (architecture hexagonale).
Créé en M1 ; voir `docs/ARCHITECTURE.md` pour le détail des responsabilités.

```
core/
├── Cargo.toml          # workspace + profil de build
├── rust-toolchain.toml
├── imagin-core/        # domaine pur : document, calques, couleur, historique, outils
├── imagin-app/         # cas d'usage + ports (traits)
├── imagin-render-cpu/  # rendu de référence déterministe
├── imagin-render-gpu/  # rendu temps réel (wgpu)
├── imagin-io/          # codecs, conteneur .imgn, EXIF
├── imagin-color/       # ICC, LUT, ΔE00
├── imagin-ml/          # ONNX (feature-gated)
├── imagin-ffi/         # pont Flutter (seul crate exposé à Dart)
├── imagin-bench/       # benchmarks criterion
└── tests/golden/       # corpus et images attendues (assets produits par nous)
```

Règles :

- `imagin-core` ne dépend ni de l'OS, ni du GPU, ni du disque, ni de l'horloge.
- Les adaptateurs implémentent les traits définis dans `imagin-app`.
- `imagin-ffi` est le seul point d'entrée pour l'interface.
- Aucune dépendance vers `reference/`.

Commandes (à partir de M1) :

```bash
cd core
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo bench
```
