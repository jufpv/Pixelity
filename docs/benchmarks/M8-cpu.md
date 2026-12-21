# M8 — performances CPU : effets, retouche et actions automatiques 12 MP

- **Date** : 2026-12-16 (rapport audité après fusion dans `main`, base `bc51d9a` ; chiffres non relancés lors de l'audit documentaire)
- **Machine** : Apple M4, 10 cœurs, macOS 27.0.1 (26A434), `rustc 1.100.1`
- **Base mesurée** : arbre de travail M8 du 2026-12-16 après finalisation du
  moteur d'effets (tampon linéaire prémultiplié `f32`, formules EFF-01-11, API
  tuilée avec halo, bokeh par lignes balayées et huile en sommes glissantes).
  D'autres fichiers (`retouch.rs`, `auto_retouch.rs`, adaptateurs) étaient
  modifiés concurremment pendant la campagne ; les mesures d'effets ci-dessous
  ont été refaites isolément avec `--only effet/`.
- **Profil** : `--release` (`lto = "thin"`, `codegen-units = 1`, `strip = "debuginfo"`)
- **Outil** : `core/pixelity-core/examples/m8_bench.rs`
  - `cargo run -p pixelity-core --release --example m8_bench -- --only effet/ --passes 5`
- **Budgets** : `docs/PERFORMANCE.md` et ADR-0033 — opérations M8 **≤ 2 s sur 12 MP**
  (appareil cible tablette Android ; mesure hôte ci-dessous, sans FFI/Flutter).
- **Portée** : moteur pur `pixelity-core` en CPU séquentiel, sans GPU. Les chiffres
  Android réels restent à relever (voir §5).

> **Mise à jour M9** : la campagne consolidée `docs/benchmarks/M9-performance.md`
> et `core/pixelity-bench/m9/baseline.json` fait foi. Toutes les opérations M8
> (31/31 effets, 11/11 retouche, 8/8 auto, 3/3 réglages spatiaux) sont sous 2 s
> sur hôte Apple M4, avec 0 dépassement enforced. Les chiffres historiques de
> ce document datent de la campagne M8 et sont conservés pour traçabilité ;
> `retouche/repair` y apparaissait à 3 591 ms avant optimisation M9 (1 016,86 ms).

## 1. Mire et protocole

### Mire synthétique 12 MP

- **4000 × 3000 px** (12,00 MP), entièrement opaque, construite hors mesure en
  **18 à 27 ms** selon l'exécution.
- Fond uni `(36, 82, 140)` autour d'une ellipse centrale texturée (dégradé RVB,
  damier 32 px, rayures et hachage déterministe), pour solliciter à la fois les
  filtres lourds et le remplissage de fond de `background_mask`.
- Grille de **192 tuiles** 256², **48,0 Mio** (`50 331 648` octets) avant
  traitement. `background_mask` conserve l'avant-plan central : **91 tuiles**
  (**22,8 Mio**) en sortie.

### Protocole

- **1 échauffement** ignoré puis **3 passes mesurées** par algorithme pour la
  campagne complète, et **5 passes mesurées** pour la campagne dédiée aux
  effets (`--only effet/`).
- Le temps chronométré couvre l'appel public complet, **conversion
  `TileGrid` ↔ tampon linéaire prémultiplié incluse** pour les effets et les
  actions automatiques ; validation et libération de la sortie hors chronomètre.
- Budget appliqué à la **médiane** ; marge = `(2000 − médiane) / 2000`.
- Sortie code **1** si une médiane dépasse 2000 ms ou si une vérification
  échoue ; code **2** pour des arguments invalides.
- Vérifications par cas (hors mesure) : dimensions de sortie, grille non vide,
  pixels non transparents ; pour les effets, au moins 2 échantillons sur 5
  modifiés ; pour les traits, rectangle sale non vide, touches > 0 et pixels
  effectivement modifiés dans le rectangle sale ; pour `background_mask`,
  bord retiré et centre conservé.

### Scénarios d'effets mesurés

| Cas | Paramètres / scénario |
|---|---|
| `effet/gaussian` | Défauts catalogue : rayon **12 px**, qualité `Normale` → `σ = 6`, noyau gaussien séparable tronqué à `⌈3σ⌉ = 18` (19 poids précalculés, bords clamp, tampon linéaire prémultiplié) |
| `effet/bokeh` | Défauts catalogue : rayon **14 px**, **6 lamelles**, rotation 0° → noyau polygonal uniforme anti-aliasé (2 sous-lignes verticales, couverture horizontale fractionnaire), convolution par lignes balayées et préfixes de lignes par source |
| `effet/twirl` | Défauts catalogue : angle **180°**, rayon **45 px** (mapping inverse `ρ = ‖q−c‖/R`, `t = 1 − smoothstep(0,1,ρ)`) |
| `effet/oil` | Défauts catalogue : rayon **5 px**, netteté **0,4** → Kuwahara 4 quadrants par sommes glissantes horizontales et verticales (coût O(1) par pixel et par quadrant, indépendant du rayon) |
| `retouche/clone` | Trait horizontal de **2 000 px** (x = 20 % → 70 %, y = 50 %), 251 échantillons pointeur, pression 1 ; taille **50 px**, dureté **0,5**, espacement 0,08, lissage 0,2 |
| `retouche/repair` | Même trait ; taille **48 px**, espacement 0,08 |
| `retouche/smudge` | Même trait ; taille **50 px**, force **0,5**, `finger = true` |
| `retouche/warp` | Même trait ; taille **150 px**, force **0,5**, mode **Pousser** |
| `auto/denoise_grid` | `denoise_grid(width, height, strength = 0,5)` |
| `auto/deband_grid` | `deband_grid(width, height, strength = 0,5)` |
| `auto/background_mask` | `background_mask(width, height, tolerance = 0,1)` |
| `auto/upscale_nearest` | `upscale_grid(width, height, facteur 2, Nearest)` → **8000 × 6000** (48 MP), 768 tuiles |
| `auto/upscale_bilinear` | `upscale_grid(width, height, facteur 2, Bilinear)` → **8000 × 6000** (48 MP), 768 tuiles |

Les temps de retouche incluent la préparation du trait et le clone COW de la
grille cible ; le comptage des pixels modifiés est hors chronomètre. Les traits
mesurés comptent **401 / 418 / 401 / 135 touches** pour clone / repair / smudge /
warp lors de la campagne du 2026-12-16 (les fichiers de retouche étaient en
cours de modification par une autre session).

## 2. Résultats

### Effets — campagne dédiée (1 échauffement + 5 passes)

| Cas | min (ms) | **médiane (ms)** | p95 (ms) | max (ms) | Marge | Budget 2 000 ms |
|---|---:|---:|---:|---:|---:|---|
| `effet/gaussian` | 347,93 | **375,77** | 381,51 | 381,51 | 81,2 % | OK |
| `effet/bokeh` | 956,02 | **959,53** | 963,14 | 963,14 | 52,0 % | OK |
| `effet/twirl` | 104,41 | **104,66** | 104,70 | 104,70 | 94,8 % | OK |
| `effet/oil` | 323,15 | **324,28** | 325,30 | 325,30 | 83,8 % | OK |

Les quatre effets mesurés tiennent le budget médian de 2 000 ms, avec une marge
minimale de **52,0 %** pour `bokeh`.

### Campagne complète (1 échauffement + 3 passes, autres fichiers en cours de modification)

| Cas | min (ms) | **médiane (ms)** | p95 (ms) | max (ms) | Marge | Budget 2 000 ms |
|---|---:|---:|---:|---:|---:|---|
| `retouche/clone` | 25,73 | **26,84** | 27,33 | 27,33 | 98,7 % | OK |
| `retouche/repair` (historique M8 ; 1 016,86 ms en M9) | 3 590,38 | **3 591,12** | 3 597,83 | 3 597,83 | **−79,6 %** | **DÉPASSEMENT historique** |
| `retouche/smudge` | 18,52 | **19,10** | 19,13 | 19,13 | 99,0 % | OK |
| `retouche/warp` | 59,43 | **59,44** | 59,50 | 59,50 | 97,0 % | OK |
| `auto/denoise_grid` | 432,69 | **437,34** | 443,07 | 443,07 | 78,1 % | OK |
| `auto/deband_grid` | 204,68 | **204,93** | 205,14 | 205,14 | 89,8 % | OK |
| `auto/background_mask` | 470,62 | **472,32** | 473,93 | 473,93 | 76,4 % | OK |
| `auto/upscale_nearest` | 126,17 | **127,59** | 131,11 | 131,11 | 93,6 % | OK |
| `auto/upscale_bilinear` | 901,10 | **902,32** | 902,71 | 902,71 | 54,9 % | OK |

> Note : `retouche/repair` dépassait déjà 2 s lors de cette campagne à cause de
> modifications concurrentes de `retouch.rs` (hors périmètre du moteur
> d'effets) ; les chiffres de retouche/auto ci-dessus sont conservés comme
> instantané daté et ne concernent pas `effects.rs`.

### Stabilité de `effet/bokeh` et gain après optimisation

Le dépassement historique de `bokeh` (≈ 2 029 ms médians avant optimisation)
est résorbé par le noyau polygonal par lignes balayées :

| Mesure | Médiane (ms) | Marge | Statut |
|---|---:|---:|---|
| Campagne complète 3 passes | 956,83 | 52,2 % | OK |
| Campagne effets 3 passes | 948,37 | 52,6 % | OK |
| Campagne effets 5 passes | 959,53 | 52,0 % | OK |
| Mesure isolée RSS 1 passe | 984,22 | 50,8 % | OK |

`effet/oil` passe de ≈ 1 696 ms à ≈ 324 ms (×5,2) grâce aux sommes glissantes
par quadrants ; son temps ne dépend plus quadratiquement du rayon.

### Lecture des temps

- **Effets** : les 4 cas ciblés tiennent le budget sur hôte avec de fortes
  marges — `gaussian` 81 %, `bokeh` 52 %, `twirl` 95 %, `oil` 84 %.
- **`gaussian`** : 341–376 ms avec le vrai noyau gaussien `Normale` (tronqué
  3σ) en linéaire prémultiplié ; `Brouillon` reste en 2 passes de boîte O(1) et
  `Haute` en tronqué 4σ.
- **`bokeh`** : ≈ 0,95 s pour 12 MP ; le coût est linéaire en nombre de lignes
  du polygone (2 sous-lignes par `dy`) avec des accès séquentiels aux préfixes
  de lignes, au lieu d'échantillonnages bilinéaires par décalage.
- **`twirl`** : ≈ 105 ms ; les pixels hors rayon sont copiés sans
  rééchantillonnage.
- **Retouche / actions automatiques** : instantané hors périmètre effets ; voir
  la note ci-dessus pour `retouche/repair`.

## 3. Mémoire (pic RSS)

Mesures isolées avec `/usr/bin/time -l` (1 passe, sans échauffement) pour
attribuer le pic à chaque algorithme ; la mire source (48 Mio) et le processus
hôte sont inclus dans le RSS.

| Cas | Pic RSS (octets) | Pic RSS (Mio) | Pic RSS (Mo) |
|---|---:|---:|---:|
| `effet/gaussian` | 677 298 176 | 645,9 | 677,3 |
| `effet/bokeh` | 485 326 848 | 462,8 | 485,3 |
| `effet/twirl` | 485 277 696 | 462,8 | 485,3 |
| `effet/oil` | 485 261 312 | 462,8 | 485,3 |
| `auto/deband_grid` | 725 155 840 | 691,6 | 725,2 |
| `auto/denoise_grid` | 197 083 136 | 187,9 | 197,1 |
| `auto/background_mask` | 136 118 272 | 129,8 | 136,1 |
| `auto/upscale_nearest` | 297 041 920 | 283,3 | 297,0 |
| `auto/upscale_bilinear` | 297 140 224 | 283,4 | 297,1 |
| `retouche/clone` | 56 885 248 | 54,3 | 56,9 |
| `retouche/repair` | 56 623 104 | 54,0 | 56,6 |
| `retouche/smudge` | 56 737 792 | 54,1 | 56,7 |
| `retouche/warp` | 62 095 360 | 59,2 | 62,1 |
| Campagne complète (processus) | 939 720 704 | 896,2 | 939,7 |

> Les lignes `auto/*` et `retouche/*` du tableau mémoire proviennent de la
> campagne antérieure (fichiers concernés modifiés concurremment) et restent
> indicatives ; les lignes d'effets ont été remesurées après finalisation.

### Lecture mémoire

- **Effets** : les noyaux travaillent toujours en tampons pleins `RGBA f32`
  linéaires prémultipliés (**192 000 000 octets** pour 12 MP, soit 183,1 Mio
  par tampon) pour le rendu plein buffer. `gaussian` cumule source + tampon
  horizontal + sortie, soit ≈ **646 Mio** RSS (contre ≈ 829 Mio avant, grâce à
  la suppression des conversions prémultiplié/droit intermédiaires) ;
  `bokeh`, `twirl` et `oil` restent ≈ **463 Mio**.
- **API tuilée** : `apply_effect_tile` / `apply_effect_tiled` n'allouent qu'un
  tampon source étendu de la tuile + halo (et les petits tampons de lignes pour
  `bokeh`/`oil`), ce qui borne la mémoire du rendu par tuiles ; les tests
  multi-tuiles comparent les 31 effets au plein buffer (≤ 1 niveau d'écart).
- **Débanding (utilitaire legacy `deband_grid`)** : `box_blur_rgb` alloue aussi des
  tampons denses `f32` (pondérés alpha + horizontal + sortie) et atteint
  ≈ **692 Mio** ; l'opérateur M5 réécrit n'est pas mesuré ici.
- **Détourage / débruitage** : copies denses `Rgba8` (48 Mo) + grille de
  sortie (48 Mio), soit ≈ 130–197 Mio.
- **Agrandissement ×2** : sortie 48 MP = 768 tuiles = **192 Mio** de tuiles,
  pic ≈ 297 Mo ; un facteur ×4 atteindrait 768 Mio de tuiles de sortie (hors
  mesure, garde-fou mémoire à prévoir côté adaptateur).
- **Retouche** : seul ≈ 57–62 Mo, cohérent avec une copie COW des tuiles
  touchées uniquement.

## 4. Limites et interprétation

- **Mesure hôte, pas tablette Android** : Apple M4 + macOS, CPU séquentiel
  sans FFI/Flutter, sans GPU et sans pression mémoire Android. Les budgets
  Les cibles ADR-0033 sont fixées pour une tablette Android 2023+ ; les chiffres ci-dessus
  sont une borne optimiste.
- **Mire synthétique** : image opaque unique et déterministe. Une photo réelle
  4032 × 3024 (12,19 MP) ajouterait ≈ 1,6 % de pixels ; la structure de tuiles
  pleines est proche du pire cas, mais les cas à alpha transparent, masques
  de sélection ou contenus très bruités ne sont pas couverts.
- **Paramètres par défaut uniquement** : les grands rayons (gaussian 200 px,
  oil 20, bokeh 100, warp 500 px) et les facteurs ×1,5/×3/×4 ne sont pas
  mesurés. `bokeh` reste linéaire en `2·rayon+1` lignes de noyau ; `oil` est
  O(1) par pixel par quadrant mais sa fenêtre mémoire de lignes est
  `O((2r+1)·largeur)`. `upscale_grid` dispose désormais des modes `Nearest`/`Bilinear`/`Lanczos`, mais
  seuls ×2 `Nearest`/`Bilinear` sont mesurés ici ; `super_resolution_grid`
  (Lanczos-3 + renforcement, garde-fous) et `upscale_lanczos` ne sont pas mesurés.
- **Retouche** : scénario = un trait horizontal de 2 000 px de long sur une
  seule zone ; la régression historique de `retouche/repair` (3 591 ms) a été
  résorbée en M9 (1 016,86 ms ; `sharpen` 89,85 ms ; `soften` 76,42 ms).
- **Mémoire** : le prépass d'effets est tuilé avec `effect_halo` dans le
  renderer depuis M9 pour les opérateurs locaux ; les remappages globaux
  restent en plein buffer.
- **Parallélisme** : aucun cas n'utilise `rayon`/threads ; les temps actuels
  sont mono-thread. Une parallélisation déterministe par tuiles/lignes reste
  une piste pour `bokeh`, `oil`, `denoise_grid` et `gaussian`.
- **Porte CI** : `tools/check.sh` n'a pas été modifié ; `m8_bench` peut être
  ajouté plus tard à la porte `--bench`.

## 5. Commandes de reproduction

```bash
cd core
cargo run -p pixelity-core --release --example m8_bench -- --only effet/ --passes 5
cargo run -p pixelity-core --release --example m8_bench
cargo run -p pixelity-core --release --example m8_bench -- --only bokeh
cargo clippy -p pixelity-core --example m8_bench -- -D warnings
cargo test -p pixelity-core --test m8_effects --test m8_catalog_parity

# Pic RSS d'un cas isolé (macOS)
/usr/bin/time -l ./target/release/examples/m8_bench --passes 1 --warmup 0 --only effet/bokeh
```

## Prochaines étapes

- Mesurer les effets sur tablette Android réelle (Perfetto/`dumpsys`) et
  compléter la campagne : rayons extrêmes, facteurs ×1,5/×3/×4, photos réelles
  12 MP.
- Brancher `apply_effect_tiled` dans le rendu par tuiles du viewport pour
  borner la mémoire et ne recalculer que les tuiles visibles ; traiter les
  remappings globaux (`tile`, `kaleidoscope`, `offset`, halo `None`) avec un
  tampon source complet ou une carte de correspondance.
- Suivre la régression `retouche/repair` dans le périmètre retouche et ajouter
  `m8_bench --only effet/` à la porte CI `--bench`.

## Références

- `docs/PERFORMANCE.md`
- `docs/adr/0033-retouche-classique-m8-et-effets.md`
- `docs/analysis/specs/M8/EFF-01-11-effets.md`
- `docs/benchmarks/M5-couleur.md`, `docs/benchmarks/M6-io.md`
- `core/pixelity-core/examples/m8_bench.rs`
- `core/pixelity-core/src/{effects.rs,retouch.rs,auto_retouch.rs}`
