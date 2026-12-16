# M8 — performances CPU : effets, retouche et actions automatiques 12 MP

- **Date** : 2026-12-16
- **Machine** : Apple M4, 10 cœurs, macOS 27.0.1 (26A434), `rustc 1.100.1`
- **Base mesurée** : commit de tête `0b5f6da`, instantané de l'arbre de travail
  M8 du 2026-12-16 vers 01:12–01:13 (d'autres modifications concurrentes de
  `auto_retouch.rs`, `retouch.rs` et `effects.rs` ont été observées après la
  campagne ; relancer `m8_bench` après stabilisation de l'arbre)
- **Profil** : `--release` (`lto = "thin"`, `codegen-units = 1`, `strip = "debuginfo"`)
- **Outil** : `core/imagin-core/examples/m8_bench.rs`
  - `cargo run -p imagin-core --release --example m8_bench`
- **Budgets** : `docs/PLAN.md` §6 et ADR-0033 — opérations M8 **≤ 2 s sur 12 MP**
  (appareil cible tablette Android ; mesure hôte ci-dessous, sans FFI/Flutter).
- **Portée** : moteur pur `imagin-core` en CPU séquentiel, sans GPU. Les chiffres
  Android réels restent à relever (voir §5).

## 1. Mire et protocole

### Mire synthétique 12 MP

- **4000 × 3000 px** (12,00 MP), entièrement opaque, construite hors mesure en
  **22 à 36 ms** selon l'exécution.
- Fond uni `(36, 82, 140)` autour d'une ellipse centrale texturée (dégradé RVB,
  damier 32 px, rayures et hachage déterministe), pour solliciter à la fois les
  filtres lourds et le remplissage de fond de `background_mask`.
- Grille de **192 tuiles** 256², **48,0 Mio** (`50 331 648` octets) avant
  traitement. `background_mask` conserve l'avant-plan central : **91 tuiles**
  (**22,8 Mio**) en sortie.

### Protocole

- **1 échauffement** ignoré puis **3 passes mesurées** par algorithme.
- Le temps chronométré couvre l'appel public complet, **conversion
  `TileGrid` ↔ tampons internes incluse** pour les effets et les actions
  automatiques ; validation et libération de la sortie hors chronomètre.
- Budget appliqué à la **médiane** ; marge = `(2000 − médiane) / 2000`.
- Sortie code **1** si une médiane dépasse 2000 ms ou si une vérification
  échoue ; code **2** pour des arguments invalides.
- Vérifications par cas (hors mesure) : dimensions de sortie, grille non vide,
  pixels non transparents ; pour les effets, au moins 2 échantillons sur 5
  modifiés ; pour les traits, rectangle sale non vide, touches > 0 et pixels
  effectivement modifiés dans le rectangle sale ; pour `background_mask`,
  bord retiré et centre conservé.

### Scénarios par algorithme

| Cas | Paramètres / scénario |
|---|---|
| `effet/gaussian` | Défauts catalogue : rayon **12 px**, qualité `Normale` → **2 passes** de flou boîte séparable |
| `effet/bokeh` | Défauts catalogue : rayon **14 px**, **6 lamelles**, rotation 0° (échantillonnage de 81 points de grille, filtrés par l'hexagone) |
| `effet/twirl` | Défauts catalogue : angle **180°**, rayon **45 %** |
| `effet/oil` | Défauts catalogue : rayon **5 px**, netteté **0,4** (4 quadrants, 144 échantillons/pixel) |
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
mesurés comptent **501 / 522 / 501 / 168 touches** pour clone / repair / smudge
/ warp.

## 2. Résultats — campagne complète (1 échauffement + 3 passes)

| Cas | min (ms) | **médiane (ms)** | p95 (ms) | max (ms) | Marge | Budget 2 000 ms |
|---|---:|---:|---:|---:|---:|---|
| `effet/gaussian` | 270,54 | **276,59** | 279,58 | 279,58 | 86,2 % | OK |
| `effet/bokeh` | 2 027,04 | **2 029,07** | 2 029,60 | 2 029,60 | **−1,5 %** | **DÉPASSEMENT** |
| `effet/twirl` | 229,12 | **229,22** | 229,38 | 229,38 | 88,5 % | OK |
| `effet/oil` | 1 691,82 | **1 695,73** | 1 720,05 | 1 720,05 | 15,2 % | OK |
| `retouche/clone` | 26,29 | **26,62** | 27,07 | 27,07 | 98,7 % | OK |
| `retouche/repair` | 27,14 | **27,44** | 27,76 | 27,76 | 98,6 % | OK |
| `retouche/smudge` | 91,14 | **91,27** | 91,36 | 91,36 | 95,4 % | OK |
| `retouche/warp` | 211,70 | **211,77** | 213,15 | 213,15 | 89,4 % | OK |
| `auto/denoise_grid` | 436,13 | **437,00** | 440,09 | 440,09 | 78,1 % | OK |
| `auto/deband_grid` | 205,85 | **206,68** | 206,82 | 206,82 | 89,7 % | OK |
| `auto/background_mask` | 140,30 | **142,33** | 142,53 | 142,53 | 92,9 % | OK |
| `auto/upscale_nearest` | 126,88 | **128,63** | 129,18 | 129,18 | 93,6 % | OK |
| `auto/upscale_bilinear` | 904,50 | **905,97** | 906,02 | 906,02 | 54,7 % | OK |

### Stabilité de `effet/bokeh` (point de vigilance)

`effet/bokeh` est **systématiquement au-dessus** du budget sur cette machine
malgré une première mesure isolée à 1 989 ms :

| Exécution isolée (1 échauffement + 3 passes) | Médiane (ms) | Marge | Statut |
|---|---:|---:|---|
| 1 | 2 062,17 | −3,1 % | DÉPASSEMENT |
| 2 | 2 030,26 | −1,5 % | DÉPASSEMENT |
| 3 | 2 028,98 | −1,4 % | DÉPASSEMENT |
| Campagne complète | 2 029,07 | −1,5 % | DÉPASSEMENT |

### Lecture des temps

- **12 cas sur 13 tiennent le budget sur hôte**, avec des marges confortables
  pour `gaussian` (86 %), `twirl` (89 %), les quatre outils de retouche
  (89–99 %), `denoise_grid` (78 %), `deband_grid` (90 %), `background_mask`
  (93 %) et les deux agrandissements ×2 (94 % / 55 %).
- **`effet/bokeh` dépasse le budget** (≈ 2,03 s médians, −1,5 %) sur les trois
  exécutions de confirmation. En l'état il **ne respecte pas** le budget
  ≤ 2 s / 12 MP sur hôte, et une tablette Android 2023 sera plus lente : une
  optimisation est nécessaire (réduction/adaptation de l'échantillonnage,
  parallélisation déterministe ou évaluation par tuiles).
- **`effet/oil` passe de justesse** (≈ 1,70 s, 15 % de marge) avec le rayon par
  défaut 5. Le coût est en `O(r²)` par pixel (144 échantillons/pixel à r = 5,
  1 764 à r = 20) : les grands rayons dépasseront largement 2 s.
- **Retouche** : un trait horizontal de 2 000 px sur 12 MP est très rapide
  (27–212 ms) car seules les tuiles de l'empreinte sont touchées ; `smudge`
  paie la copie/échantillonnage de la sortie précédente et `warp` la taille
  150 px avec échantillonnage bilinéaire.
- **Actions automatiques** : `denoise_grid` (bilateral 3×3 sur 12 M pixels) est
  le plus coûteux des automatiques à 437 ms ; `upscale_bilinear` ×2 produit
  48 MP en 906 ms, contre 129 ms en plus proche voisin (pas de conversion
  linéaire).

## 3. Mémoire (pic RSS)

Mesures isolées avec `/usr/bin/time -l` (1 passe, sans échauffement) pour
attribuer le pic à chaque algorithme ; la mire source (48 Mio) et le
processus hôte sont inclus dans le RSS.

| Cas | Pic RSS (octets) | Pic RSS (Mio) | Pic RSS (Mo) |
|---|---:|---:|---:|
| `effet/gaussian` | 869 187 584 | 828,9 | 869,2 |
| `effet/bokeh` | 485 163 008 | 462,7 | 485,2 |
| `effet/oil` | 485 130 240 | 462,6 | 485,1 |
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

### Lecture mémoire

- **Effets** : les noyaux travaillent en tampons pleine image `RGBA f32`
  (**192 000 000 octets** pour 12 MP, soit 183,1 Mio par tampon) et les
  conversions `TileGrid → Buffer → TileGrid` ajoutent la grille source et la
  grille de sortie. `gaussian` cumule plusieurs tampons intermédiaires de flou
  boîte (pic ≈ **829 Mio** RSS) ; `bokeh` et `oil` ≈ **463 Mio**.
- **Débanding** : `box_blur_rgb` alloue aussi des tampons denses `f32`
  (pondérés alpha + horizontal + sortie) et atteint ≈ **692 Mio**.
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
  PLAN/ADR sont fixés pour une tablette Android 2023+ ; les chiffres ci-dessus
  sont une borne optimiste. `effet/bokeh` échoue déjà sur hôte ; `effet/oil`
  n'a que 15 % de marge.
- **Mire synthétique** : image opaque unique et déterministe. Une photo réelle
  4032 × 3024 (12,19 MP) ajouterait ≈ 1,6 % de pixels ; la structure de tuiles
  pleines est proche du pire cas, mais les cas à alpha transparent, masques
  de sélection ou contenus très bruités ne sont pas couverts.
- **Paramètres par défaut uniquement** : les grands rayons (gaussian 200 px,
  oil 20, bokeh 100, warp 500 px) et les facteurs ×1,5/×3/×4 ne sont pas
  mesurés. `oil` explose en `O(r²)` ; `bokeh` a déjà un coût fixe élevé ;
  `upscale_grid` n'implémente pour l'instant que `Nearest`/`Bilinear` (pas de
  Lanczos-3 dans ce module) et ×2 seulement a été mesuré.
- **Retouche** : scénario = un trait horizontal de 2 000 px de long sur une
  seule zone ; les traits plus longs, les modes de warp `Tourner` (trigonométrie
  par pixel) et les réparations de grandes zones ne sont pas mesurés. Les
  temps couvrent l'API publique `RetouchStroke` actuelle (16 candidats de
  réparation par touche), pas une implémentation PatchMatch complète.
- **Mémoire** : les noyaux d'effets et `deband_grid` allouent des tampons
  pleine image `f32` non tuilés ; le pic proche de 900 Mio pour `gaussian`
  est un risque réel sur tablette Android (limites mémoire par application).
  Aucun budget mémoire chiffré n'est défini dans PLAN §6.
- **Parallélisme** : aucun cas n'utilise `rayon`/threads ; les temps actuels
  sont mono-thread. Une parallélisation déterministe par tuiles/lignes est la
  piste évidente pour `bokeh`, `oil`, `denoise_grid` et `gaussian`.
- **Porte CI** : conformément à la mission (aucun fichier existant modifié),
  `tools/check.sh` n'a pas été touché ; `m8_bench` peut être ajouté plus tard
  à la porte `--bench`, en gardant en tête que `effet/bokeh` sort actuellement
  en code 1.

## 5. Commandes de reproduction

```bash
cd core
cargo run -p imagin-core --release --example m8_bench
cargo run -p imagin-core --release --example m8_bench -- --passes 5
cargo run -p imagin-core --release --example m8_bench -- --only gaussian
cargo clippy -p imagin-core --example m8_bench -- -D warnings

# Pic RSS d'un cas isolé (macOS)
/usr/bin/time -l ./target/release/examples/m8_bench --passes 1 --warmup 0 --only effet/bokeh
```

## Prochaines étapes

- Optimiser `effet/bokeh` (échantillonnage adaptatif/borne de coût, évaluation
  par tuiles avec halo, parallélisme déterministe) pour repasser sous 2 s avec
  marge sur hôte, puis mesurer sur tablette Android réelle.
- Optimiser `effet/oil` et les tampons pleine image des effets/débanding
  (traitement par bandes ou tuiles, réduction des conversions
  `TileGrid ↔ Buffer`) pour sécuriser temps et mémoire.
- Compléter la campagne : rayons extrêmes, facteurs ×1,5/×3/×4, warp `Tourner`,
  photos réelles 12 MP, et instrumentation Android (Perfetto/`dumpsys`).

## Références

- `docs/PLAN.md` §6 (budgets), §7.3 (comparaison de performance)
- `docs/adr/0033-retouche-classique-m8-et-effets.md`
- `docs/benchmarks/M5-couleur.md`, `docs/benchmarks/M6-io.md`
- `core/imagin-core/examples/m8_bench.rs`
- `core/imagin-core/src/{effects.rs,retouch.rs,auto_retouch.rs}`
