# M5 — couleur et réglages : mesures

- **Date** : 2026-12-14
- **Machine** : Apple M4, 10 cœurs (4 performance + 6 efficacité), macOS 27.0.1
- **Profil** : `--release` (`lto = "thin"`, `codegen-units = 1`, `strip = "debuginfo"`)
- **Outil** :
  - `cargo run -p pixelity-render-cpu --release --example adjustment_bench`
- **Budgets** : `docs/PERFORMANCE.md` — slider de réglage en preview écran
  **≥ 30 fps** (≤ 33,33 ms par tick) et application d'un réglage pleine
  résolution 12 MP **≤ 300 ms**.

## 1. Tick de slider en preview écran (1600 × 900)

### Scénario

- document **4000 × 3000 px** (12 MP) avec un calque raster synthétique plein
  (dégradé RVB + damier et rayures, opaque) ;
- deux calques de réglage actifs au-dessus du raster : `exposure` et `curves`,
  résolus via `AdjustmentOp::resolve` depuis un `ControlStore` puis transmis à
  `DocModel::from_layers_with_render` (profil sRGB, révision du document) ;
- viewport de preview écran **1600 × 900** à l'échelle **1:1**, fenêtre centrée
  dans le document (`x = 1200`, `y = 1050`), soit **28 tuiles 256²** visibles ;
  ce choix représente une fenêtre d'écran de tablette en paysage, pas un
  aperçu « ajuster à la fenêtre » qui composerait tout le document ;
- à chaque tick, les valeurs des sliders évoluent (`exposure` de 0,25 à 0,82 ;
  force de courbe en S de 0,25 à 0,535), la révision du document est
  incrémentée et tout le canevas est marqué sale — comme
  `SessionState::touch` — ce qui vide le cache de tuiles par changement de
  révision ; la durée mesurée couvre la reconstruction du `DocModel` et
  `CpuRenderer::render_viewport` ;
- **1 warmup** puis **20 ticks mesurés** ; vérification à chaque tick que la
  frame n'est pas vide et diffère de la référence sans réglages :
  **1 440 000 / 1 440 000 pixels modifiés** (frame entière).

### Résultats (3 exécutions)

| Exécution | min (ms) | médiane (ms) | p95 (ms) | max (ms) |
|---|---|---|---|---|
| 1 | 25,95 | 26,91 | 32,17 | 33,01 |
| 2 | 25,79 | 26,84 | 27,95 | 28,35 |
| 3 | 25,77 | 27,22 | 29,32 | 30,68 |
| **Médiane / retenu** | **25,79** | **26,91** | **29,32** | **30,68** |

| Statistique | Valeur | Budget 30 fps | Marge |
|---|---|---|---|
| minimum | 25,79 ms | 33,33 ms | 23 % |
| **médiane** | **26,91 ms** | **33,33 ms** | **19 %** |
| p95 | 29,32 ms | 33,33 ms | 12 % |
| maximum observé | 30,68 ms | 33,33 ms | 8 % |

Le garde-fou CI utilise un budget de **100 ms** en preview (marge ×3 sur
runners 2 vCPU) :
`cargo run -p pixelity-render-cpu --release --example adjustment_bench -- --preview-budget-ms 100 --full-budget-ms 900`.

### Lecture

- Le tick médian tient le budget 30 fps avec ≈ 19 % de marge ; les trois
  exécutions restent sous 33,33 ms en médiane (26,84–27,22 ms). Le p95 et le
  maximum sont plus sensibles aux perturbations d'ordonnancement (un pic à
  33,01 ms sur 60 ticks mesurés au total).
- **Correction ciblée nécessaire** : avant le commit `504f41e`, `apply_curves`
  reconstruisait un `CurveSampler` (et ses allocations) **pour chaque pixel**.
  Une mesure initiale sur échantillon réduit (2 ticks, 1 passe) donnait
  ≈ 157 ms en preview et ≈ 1 060 ms en pleine résolution, très au-delà des
  budgets. `AdjustmentOp::apply_buffer` préconstruit maintenant l'échantillonneur
  une seule fois par tampon ; les sorties sont inchangées (tests `pixelity-core`
  et `pixelity-color` verts) et le coût observé retombe à ≈ 27 ms / ≈ 209 ms.
- À titre indicatif, une mesure diagnostic avec courbes neutralisées (même
  scénario, 5 ticks / 3 passes) donnait ≈ 10,5 ms en preview et ≈ 63 ms en
  pleine résolution : le surcoût des réglages vient principalement de la courbe
  tonale par pixel, le compositeur raster seul restant largement sous le budget.
- **Limite honnête** : la mesure couvre le moteur CPU hôte et le rendu de
  viewport. La preview « ajuster à la fenêtre » d'un document 12 MP composerait
  les 192 tuiles visibles (et non 28) et n'est pas couverte par ce budget ; un
  zoom arrière par rééchantillonnage/mipmaps reste à instrumenter. La latence
  **input-to-photon** (geste slider → Flutter → FFI → frame affichée) sur
  tablette Android réelle reste à mesurer (Perfetto / `dumpsys gfxinfo`). Le
  cache de tuiles est invalidé à chaque tick par la révision, donc chaque tick
  recompose réellement les tuiles visibles.

## 2. Application d'un réglage pleine résolution 12 MP

### Scénario

- même document **4000 × 3000 px** avec le raster synthétique et les réglages
  `exposure` (0,75 EV) et `curves` (courbe en S, force 0,5) ;
- composition complète via `CpuRenderer::render_document`, cache réinitialisé
  (`reset`) avant chaque passe, durée mesurée autour de `render_document` ;
- **3 passes** ; chaque passe vérifie que la frame n'est pas vide et que les
  **12 000 000 pixels** diffèrent de la référence sans réglages.

### Résultats (3 exécutions)

| Exécution | passe 1 (ms) | passe 2 (ms) | passe 3 (ms) | min (ms) | médiane (ms) | max (ms) |
|---|---|---|---|---|---|---|
| 1 | 209,92 | 208,56 | 211,76 | 208,56 | 209,92 | 211,76 |
| 2 | 206,31 | 204,82 | 209,37 | 204,82 | 206,31 | 209,37 |
| 3 | 208,99 | 211,20 | 203,38 | 203,38 | 208,99 | 211,20 |
| **Médiane / retenu** | — | — | — | **204,82** | **208,99** | **211,20** |

| Statistique | Valeur | Budget | Marge |
|---|---|---|---|
| minimum | 204,82 ms | 300 ms | 32 % |
| **médiane** | **208,99 ms** | **300 ms** | **30 %** |
| p95 | 211,20 ms | 300 ms | 30 % |
| maximum observé | 211,20 ms | 300 ms | 30 % |

Le garde-fou CI utilise un budget de **900 ms** (marge ×3) :
`cargo run -p pixelity-render-cpu --release --example adjustment_bench -- --preview-budget-ms 100 --full-budget-ms 900`.

## 3. Validation couleur (ΔE00)

Les tests `core/pixelity-color/tests/color.rs` comparent l'implémentation pure
des profils à Little CMS sur le corpus synthétique (roue chromatique, cube RVB,
dégradés). Exécution du 2026-12-14 :

| Cas | ΔE00 moyen | ΔE00 p95 | ΔE00 max |
|---|---|---|---|
| sRGB (pure vs lcms2) | 0,000 | 0,000 | 0,000 |
| DisplayP3 (pure vs lcms2) | 0,005 | 0,000 | 0,619 |
| AdobeRgb (pure vs lcms2) | 0,003 | 0,000 | 0,564 |
| ProPhotoRgb (pure vs lcms2) | 0,004 | 0,000 | 0,618 |
| sRGB → P3 → sRGB (aller-retour) | 0,058 | 0,298 | 0,630 |

Tous restent sous les seuils `docs/PERFORMANCE.md` (moyen ≤ 1,0, max ≤ 3,0). Les
goldens de rendu M5 sont produits sur la branche dédiée et ne sont pas
modifiés par ce travail.

## 4. Limites

- **Bords de tuile** : les opérateurs spatiaux (clarté/texture, netteté,
  débruitage, débanding) travaillent sur la tuile avec des bords clampés ; ils
  ne sont pas inclus dans ce scénario de réglages ponctuels et restent soumis à
  leurs limites de bord de tuile documentées dans `pixelity-core`.
- **Cache invalidé à chaque tick** : le scénario mesure le cas défavorable d'un
  slider global (tout le canevas sale, révision incrémentée) ; une édition
  localisée bénéficierait du dirty-rect.
- **Mesure hôte** : seuls le moteur CPU et le viewport sont mesurés ; la
  tablette Android réelle, l'input-to-photon et le pipeline Flutter restent à
  instrumenter.
- **Viewport** : le budget preview est tenu pour une fenêtre écran 1600 × 900 à
  1:1 (28 tuiles) ; le rendu « ajuster à la fenêtre » d'un document 12 MP
  couvre 192 tuiles et fera l'objet d'une optimisation (mipmaps/rééchantillon-
  nage) au jalon performance.

## 5. Commandes de reproduction

```bash
cd core
cargo run -p pixelity-render-cpu --release --example adjustment_bench
cargo run -p pixelity-render-cpu --release --example adjustment_bench -- --preview-budget-ms 33.33 --full-budget-ms 300
cargo test -p pixelity-color --test color -- --nocapture
cargo test -p pixelity-render-cpu
cd ..
./tools/check.sh --bench
```

## Prochaines étapes

- Instrumentation input-to-photon sur tablette Android réelle (Perfetto,
  `dumpsys gfxinfo`) pour le slider de réglage.
- Réduire le coût des opérations spatiales et évaluer une LUT de courbe pour
  la preview si la marge 30 fps devient insuffisante.
- Optimiser l'aperçu « ajuster à la fenêtre » (tuiles à l'échelle ou mipmaps)
  pour couvrir aussi le zoom arrière sans composer tout le document 12 MP.
- Compléter la campagne de goldens M5 et la comparaison ΔE00 sur photos réelles.

## Références

- `docs/PERFORMANCE.md`, seuils de parité (ΔE00)
- `docs/M4.md`, `docs/benchmarks/M4-outils.md`
- `core/pixelity-render-cpu/examples/adjustment_bench.rs`
- `core/pixelity-core/src/adjustments.rs` (commit `504f41e`)
- `core/pixelity-color/tests/color.rs`
