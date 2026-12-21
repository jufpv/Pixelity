# M9 — performance et budgets : campagne hôte consolidée

- **Date de campagne** : 2026-12-16
- **Base** : `main`, commit `9ea9826` (arbre de travail du jour ; d'autres
  sessions M9 modifiaient concurremment des fichiers du cœur pendant la
  campagne ; aucun fichier source existant n'a été modifié pour ce rapport)
- **Machine** : Apple M4, 10 cœurs, `arm64`, macOS 27.0.1 (Darwin 27.0.0),
  `rustc 1.100.1`, Python 3.14.7
- **Profil** : `--release` (`lto = "thin"`, `codegen-units = 1`,
  `strip = "debuginfo"`)
- **Outil** :
  - `core/pixelity-bench/m9/` (crate autonome `pixelity-m9-bench`, binaire
    `m9_bench`) — campagne en processus et modes `--write-fixture`,
    `--cold-probe`, `memory24` ;
  - `tools/m9_bench.py` — orchestrateur de la campagne complète (build release,
    pic RSS isolé `memory24`, cold-ish en processus neuf, JSON unique) ;
  - `tools/m9_gate.py` — porte de seuils : **échec si budget dépassé ou
    régression > 10 %** par rapport à `core/pixelity-bench/m9/baseline.json` ;
  - référence JSON : `core/pixelity-bench/m9/baseline.json`.
- **Portée** : moteur hôte CPU uniquement (`pixelity-core`, `pixelity-render-cpu`,
  `pixelity-io`), sans tablette Android réelle, sans pont FFI/Flutter, sans GPU
  `wgpu` et sans chemin zéro-copie. Les budgets `docs/PLAN.md` §6 sont fixés
  pour une tablette Android 2023+ : les chiffres ci-dessous sont une **borne
  optimiste hôte**.

## 1. Protocole

- **Configuration par défaut** : 1 échauffement ignoré puis **3 passes**
  mesurées par cas ; médiane appliquée aux budgets séquentiels ; **p95**
  appliqué aux budgets par frame/échantillon (`panzoom/*`, `brush/*`).
  - Preview slider : 1 tick d'échauffement + **20 ticks** mesurés.
  - Pan/zoom : **60 frames** mesurées par scénario, viewport **1600 × 900**
    à l'échelle 1:1, cache chaud de **192 tuiles** (48 Mio, 0 recomposition
    pendant les frames).
  - Trait pinceau : **240 échantillons** (239 mises à jour chronométrées) à
    120 Hz, pinceau 40 px, **2376 touches**.
  - Mémoire : processus isolé, `/usr/bin/time -l` (macOS), pic RSS en MiB
    (1,5 Go = 1 536 MiB).
  - Cold-ish : fixture JPEG q0.9 4000 × 3000 générée hors mesure, puis **3
    lancements** en processus neuf ; temps mural mesuré par
    `time.perf_counter()` autour du spawn.
- **Mires synthétiques déterministes** :
  - 12 MP **4000 × 3000** pour ouverture, composition, pan/zoom, réglages,
    export et M8 ;
  - ouverture/export : motif dégradé + damier + rayures + aplats/alpha
    (`2 951 749` octets JPEG q0.9 dans la fixture d'ouverture) ;
  - pan/zoom : document 12 MP texturé à 1 calque (les frames diffèrent
    réellement ; 60/60 frames distinctes en pan, 32/60 en zoom) ;
  - composition : 8 calques raster pleins 4000 × 3000 (3 modes de fusion
    Produit/Superposition/Incrustation, 5 Normal, opacités 0,85/1,0) ;
  - mémoire : 24 MP **6000 × 4000**, 8 calques raster pleins (3 072 tuiles,
    **768,0 MiB** de sources), frame ajustée 1600 × 1200.
- **Vérifications d'intégrité** : dimensions, tailles de tampons, pixels
  opaques/non vides, signature JPEG, changement effectif des pixels après
  réglage/retouche, rectangles sales et comptage des touches.

## 2. Budgets M9 du PLAN §6 — résultats

Mesures retenues de `core/pixelity-bench/m9/baseline.json` (campagne complète du
2026-12-16) :

| Scénario | Statistique | Valeur | Budget | Marge | Statut |
|---|---:|---:|---:|---:|---|
| Ouverture 12 MP JPEG **complète** (`opening/display_full`) | médiane | **58,21 ms** | 1 500 ms | 96,1 % | ✅ |
| — décodage JPEG seul (info) | médiane | 28,44 ms | — | — | info |
| — reconstruction des 192 tuiles (info) | médiane | 11,34 ms | — | — | info |
| Pan 12 MP, cache chaud (`panzoom/pan`) | p95 | **0,509 ms** (méd. 0,465, max 0,528) | 8 ms | 93,6 % | ✅ |
| Zoom 12 MP, cache chaud (`panzoom/zoom`) | p95 | **0,625 ms** (méd. 0,532, max 0,698) | 8 ms | 92,2 % | ✅ |
| Composition 8 calques 12 MP (`composition/eight_layers_full`) | médiane | **89,14 ms** (min 88,72, max 92,17) | 120 ms | 25,7 % | ✅ |
| Slider preview écran 1600 × 900 (`preview/slider_tick`) | médiane | **27,01 ms** (p95 28,35, max 29,13) | 33,33 ms | 19,0 % | ✅ |
| Application réglage pleine résolution 12 MP (`adjustment/full_res_12mp`) | médiane | **217,54 ms** (min 214,70, max 217,98) | 300 ms | 27,5 % | ✅ |
| Trait pinceau 2048² (`brush/stroke_update`) | p95 | **0,246 ms** (p50 0,151, p99 0,314) | 8,33 ms | 97,1 % | ✅ |
| Export JPEG q0.9 12 MP (`export/jpeg_12mp_q90`) | médiane | **185,08 ms** (min 184,90, max 185,09) | 800 ms | 76,9 % | ✅ |
| — composition séquentielle de référence (info) | médiane | 96,96 ms | — | — | info |
| — encodage JPEG seul (info) | médiane | 85,51 ms | — | — | info |
| Mémoire document 24 MP / 8 calques (`memory24/peak_rss`) | pic RSS | **898,17 MiB** | 1 536 MiB | 41,5 % | ✅ |
| Cold-ish hôte (`cold/start_wall`) | médiane | **75,18 ms** (min 75,16, max 75,36) | 1 200 ms | 93,7 % | ✅ |

### Lecture des budgets M9

- **Ouverture/tuiles** : ouverture complète = décodage JPEG + reconstruction
  des 192 tuiles + construction du document + première frame `1600 × 1200` fit
  (dernière passe : 28,78 ms + 11,84 ms + 17,56 ms). La marge reste très large
  sous 1,5 s ; l'image synthétique est toutefois très compressible
  (2,95 Mo pour 12 MP).
- **Pan/zoom** : le cache chaud de 192 tuiles composées tient dans le budget LRU
  par défaut (256 Mio) ; les 60 frames ne recomposent aucune tuile et
  rééchantillonnent seules les tuiles en cache. Même à 1:1 sur 1600 × 900, le
  p95 reste à moins de 8 % du budget de 8 ms.
- **Composition** : 8 calques 12 MP en 89,1 ms médians (21,8 % de marge sous
  120 ms), cohérent avec les mesures M3/M4 ; 192 tuiles composées par passe
  après `reset` du cache.
- **Slider preview** : 27,0 ms médians pour 33,33 ms (30 fps), cache invalidé
  par révision à chaque tick (1 440 000 pixels modifiés) ; marge 19 %.
- **Réglage pleine résolution** : exposition 0,75 EV + courbes force 0,5 sur
  12 MP, cache réinitialisé, 12 000 000 pixels modifiés, 217,5 ms médians
  (27,5 % de marge sous 300 ms).
- **Trait pinceau** : p95 0,246 ms par échantillon (pire cas 0,314 ms) pour un
  budget 120 Hz de 8,33 ms ; le budget 60 fps de 16,67 ms est également tenu
  avec une marge > 98 %. La chaîne **input-to-photon ≤ 50 ms** n'est pas
  mesurable sur hôte (voir §5).
- **Export JPEG** : composition séquentielle + encodage q0.9 en 185,1 ms
  médians (marge 76,9 %), dont ≈ 97 ms de composition et ≈ 85,5 ms
  d'encodage ; `2 944 616` octets produits et signature JPEG vérifiée.
- **Mémoire pic** : le processus isolé `memory24` atteint **898,17 MiB** de pic
  RSS pour 8 calques pleins 24 MP (768 MiB de tuiles sources) + frame ajustée
  1600 × 1200 et cache de 384 tuiles composées (96 Mio) ; marge 41,5 % sous
  1 536 MiB.
- **Cold-ish** : 75,2 ms médians pour un processus Rust neuf qui lit la fixture
  JPEG 12 MP, la décode, reconstruit les tuiles et rend la première frame
  1600 × 1200 (intérieur mesuré ≈ 69,8 ms dont 0,27 ms de lecture, 69,1 ms
  d'ouverture + frame). Proxy hôte uniquement, voir §5.

**Taille APK (arm64 ≤ 45 Mo)** : non couverte par cette campagne hôte (pas de
build Android ni de mesure d'APK ici) ; elle reste à vérifier par la CI Android.

## 3. Opérations M8 restantes (instantané consolidé)

Budget appliqué : critère DoD M8 **≤ 2 000 ms sur 12 MP** (mire 4000 × 3000,
`pixelity-core`, CPU séquentiel), 1 échauffement + 3 passes, médiane. Les 31
effets du catalogue, 11 cas de retouche, 8 actions automatiques et 3 opérateurs
de réglage spatiaux sont mesurés.

### 3.1 Effets — 31/31 sous 2 s

| Effet | Médiane (ms) | Marge | Effet | Médiane (ms) | Marge |
|---|---:|---:|---|---:|---:|
| `gaussian` | 347,50 | 82,6 % | `vintage` | 136,80 | 93,2 % |
| `motion` | 852,45 | 57,4 % | `crossProcess` | 581,94 | 70,9 % |
| `radial` | 703,69 | 64,8 % | `bleach` | 488,80 | 75,6 % |
| `zoom` | 713,15 | 64,3 % | `sepia` | 121,54 | 93,9 % |
| `bokeh` | **968,05** | **51,6 %** | `tile` | 139,35 | 93,0 % |
| `lens` | 529,30 | 73,5 % | `kaleidoscope` | 241,52 | 87,9 % |
| `bump` | 153,31 | 92,3 % | `offset` | 128,20 | 93,6 % |
| `pinch` | 160,47 | 92,0 % | `posterize` | 436,49 | 78,2 % |
| `twirl` | 105,30 | 94,7 % | `comic` | 488,99 | 75,6 % |
| `glass` | 235,20 | 88,2 % | `oil` | 324,70 | 83,8 % |
| `ripple` | 157,49 | 92,1 % | `crystallize` | 371,49 | 81,4 % |
| `displace` | 100,30 | 95,0 % | `halftoneDots` | 334,67 | 83,3 % |
| `unsharp` | 202,46 | 89,9 % | `halftoneLines` | 291,46 | 85,4 % |
| `edges` | 144,27 | 92,8 % | `clouds` | 328,86 | 83,6 % |
| | | | `noise` | 149,64 | 92,5 % |
| | | | `vignette` | 143,60 | 92,8 % |
| | | | `glow` | 535,68 | 73,2 % |

Le plus coûteux est `bokeh` (968,0 ms, marge 51,6 %), suivi de `motion`
(852,5 ms) ; les quatre effets déjà suivis en M8 (`gaussian` 347,5, `bokeh`
968,0, `twirl` 105,3, `oil` 324,7) sont cohérents avec `docs/benchmarks/M8-cpu.md`.
`ripple` et `displace` ne modifient aucun des 5 points d'échantillonnage mais
produisent bien des grilles pleines non vides ; `displace` reste l'identité
documentée sans carte.

### 3.2 Retouche — 9/11 sous 2 s, `sharpen`/`soften` hors budget

Scénario : trait horizontal de 2 000 px (251 échantillons pointeur) sur la mire
12 MP ; **9 outils** et 3 modes de réparation.

| Cas | Touches | Médiane (ms) | Budget 2 000 ms | Marge | Statut |
|---|---:|---:|---:|---:|---|
| `clone` | 401 | 26,64 | 2 000 | 98,7 % | ✅ |
| `repair` (mode Réparation) | 418 | **1 016,86** | 2 000 | 49,2 % | ✅ |
| `repair_object` (mode Objet) | 418 | 1 329,61 | 2 000 | 33,5 % | ✅ |
| `repair_heal` (mode Correcteur) | 418 | 1 176,94 | 2 000 | 41,2 % | ✅ |
| `smudge` | 401 | 18,99 | 2 000 | 99,1 % | ✅ |
| `warp` (Pousser, 150 px) | 135 | 60,34 | 2 000 | 97,0 % | ✅ |
| `dodge` | 401 | 19,02 | 2 000 | 99,0 % | ✅ |
| `burn` | 401 | 18,62 | 2 000 | 99,1 % | ✅ |
| `sharpen` | 401 | **4 386,84** | 2 000 | **−119,3 %** | ❌ |
| `soften` | 401 | **4 205,18** | 2 000 | **−110,3 %** | ❌ |
| `saturate` | 401 | 15,53 | 2 000 | 99,2 % | ✅ |

- **Réparation** : la régression historique de `docs/benchmarks/M8-cpu.md`
  (3 591 ms) **ne se reproduit plus** avec le source courant. Un binaire
  `m8_bench` reconstruit (`cargo run -p pixelity-core --release --example
  m8_bench -- --passes 1 --warmup 0 --only retouche/repair`) mesure
  1 026,12 ms ; la campagne M9 mesure 1 016,86 ms (Réparation), 1 329,61 ms
  (Objet) et 1 176,94 ms (Correcteur), toutes sous 2 s. L'ancien chiffre
  provenait vraisemblablement d'un binaire release obsolète ou de l'état
  concurrent de `retouch.rs` lors de la campagne M8.
- **Nouveaux dépassements** : `sharpen` et `soften` dépassent 2 s avec un long
  trait de 2 000 px (≈ 4,2–4,4 s), à cause du flou/local gaussien recalculé
  pour chaque pixel du rectangle sale à la fin du geste. Les 5 brosses
  précédemment non mesurées sont désormais couvertes : `dodge`, `burn`,
  `saturate` passent largement ; `sharpen` et `soften` restent à optimiser.
- Les rectangles sales et les pixels modifiés sont vérifiés pour chaque cas
  (ex. `repair` : 97 299 / 98 208 pixels modifiés dans 2046 × 48).

### 3.3 Actions automatiques — 7/8 sous 2 s

| Cas | Médiane (ms) | Marge | Statut | Détail |
|---|---:|---:|---|---|
| `analyze_auto_enhance` | 5,79 | 99,7 % | ✅ | 187 500 échantillons, exposition 0,78 EV |
| `detect_straighten_angle` | 113,61 | 94,3 % | ✅ | angle 0,000° sur mire |
| `auto_crop_bounds` | 102,57 | 94,9 % | ✅ | bornes 2799 × 2100 |
| `plan_auto_crop` | 101,58 | 94,9 % | ✅ | plan angle 0°, 2799 × 2100 |
| `background_mask` | 475,77 | 76,2 % | ✅ | 91 tuiles (22,8 Mio) |
| `denoise_grid` (legacy) | 453,66 | 77,3 % | ✅ | 192 tuiles |
| `deband_grid` (legacy) | 209,52 | 89,5 % | ✅ | 192 tuiles |
| `super_resolution_x2` (Lanczos-3 + débruitage) | **3 552,08** | **−77,6 %** | ❌ | sortie 8000 × 6000 (48 MP), 768 tuiles |

La super-résolution ×2 dépasse le budget de 2 s (3,55 s) et produit une grille
de 48 MP (192 Mio de tuiles de sortie) ; c'était un point non mesuré identifié
dans `docs/M8.md` §4.4. `super_resolution_grid_default` est ici le moteur
classique complet, pas le réglage M5 en place.

### 3.4 Opérateurs de réglage spatiaux M8 réécrits — 3/3 sous 2 s

Tampon linéaire prémultiplié 4000 × 3000 (183 Mio), `apply_buffer` seul copie
du tampon hors mesure :

| Cas | Médiane (ms) | Marge | Statut |
|---|---:|---:|---|
| `m8/adjust/denoise_quality` (moteur Qualité) | 1 355,44 | 32,2 % | ✅ |
| `m8/adjust/deband` | 708,52 | 64,6 % | ✅ |
| `m8/adjust/super_resolution_spatial` | 1 191,47 | 40,4 % | ✅ |

Ces opérateurs M5 réécrits (bilatéral 5×5, débanding global, prétraitement
super-résolution) tiennent le budget 12 MP, complétant l'ancien benchmark M8 qui
ne mesurait que les utilitaires legacy `denoise_grid`/`deband_grid`.

## 4. Porte de seuils et vérification

`tools/m9_gate.py` compare un JSON courant à
`core/pixelity-bench/m9/baseline.json` :

- échec si une métrique `enforced` avec budget dépasse son budget ;
- échec si une métrique dépasse la référence de plus de **10 %**
  (`valeur > référence × 1,10`) ;
- échec si une métrique de référence de la portée sélectionnée manque.

État vérifié le 2026-12-16 :

- `python3 tools/m9_gate.py --scope m9 ...` → **code 0**, 15 métriques M9
  vérifiées, 0 échec ;
- `python3 tools/m9_gate.py --scope all ...` → **code 1**, 68 métriques
  vérifiées, **3 échecs de budget uniquement** :
  `m8/retouch/sharpen` (4 386,8 ms), `m8/retouch/soften` (4 205,2 ms),
  `m8/auto/super_resolution_x2` (3 552,1 ms) ;
- test de régression : une copie du JSON avec `panzoom/pan` multiplié par 1,11
  déclenche bien `régression > 10 %` (code 1) ;
- une seconde campagne complète fraîche a été comparée à la référence : écarts
  M9 dans `[−0,8 %, +1,9 %]`, aucun échec de régression, mêmes 3 échecs de
  budget M8 (les mesures sont stables sur cette machine).

## 5. Limites et interprétation

- **Aucune mesure Android réelle** : pas de Perfetto, `dumpsys gfxinfo`, SAF,
  `ShareSheet`, pression thermique/mémoire, ni de CPU de tablette 2023. Les
  budgets PLAN §6 sont fixés pour Android ; les chiffres hôte (Apple M4) sont
  une borne optimiste et ne valident pas la porte appareil.
- **Pas de FFI/Flutter, pas de GPU** : `pixelity-render-gpu` reste un squelette ;
  le backend `wgpu`/Vulkan et le chemin zéro-copie ne sont pas mesurés ici.
  L'input-to-photon ≤ 50 ms du pinceau et le rendu des frames Flutter ne sont
  pas couverts (seul le coût Rust par échantillon l'est).
- **Cold-ish ≠ cold start Android** : la mesure 75 ms ne couvre qu'un processus
  Rust neuf qui ouvre un JPEG 12 MP et rend une frame ; le démarrage réel de
  l'application Android (moteur Flutter, chargement des bibliothèques/plugins,
  restauration de session) reste à instrumenter. Le cache disque OS est chaud
  (fixture fraîchement écrite), d'où le qualificatif « cold-ish ».
- **Mires synthétiques** : image très compressible (2,95 Mo JPEG), pas de photos
  réelles 12 MP, pas de corpus de 20 documents. Les valeurs `pan/zoom` portent
  sur un document texturé à 1 calque avec cache chaud ; la composition 8
  calques est mesurée séparément sur calques pleins. La mémoire 24 MP mesure le
  pic RSS du processus hôte (allocateur macOS), pas la RSS/allocateur Android,
  et la frame ajustée 1600 × 1200 (pas une frame 24 MP pleine résolution ni un
  export 24 MP).
- **Paramètres par défaut uniquement** : effets et réglages au catalogue, pas de
  rayons extrêmes, piles longues ni super-résolution ×3/×4 ; la
  super-résolution ×2 dépasse déjà 2 s.
- **Retouche** : `repair` est mesuré avec un trait de 2 000 px (418 touches) et
  passe sous 2 s ; `sharpen`/`soften` échouent sur ce même scénario. Les modes
  `Objet`/`Correcteur` passent. Les mesures M8 restent mono-thread, sans halo
  tuilé branché dans le renderer.
- **Référence dépendante de l'hôte** : `baseline.json` est étiqueté avec
  l'hôte (Darwin/arm64/Apple M4) ; sur une autre machine, régénérer la
  référence ou interpréter les deltas avec prudence (`m9_gate.py` avertit en
  cas de changement d'hôte).
- **APK** : budget taille APK ≤ 45 Mo non mesuré par cette campagne.

## 6. Commandes de reproduction

```bash
# Campagne complète (build release + tous les scénarios + RSS mémoire + cold-ish)
cd /chemin/vers/Pixelity
python3 tools/m9_bench.py --output core/pixelity-bench/m9/target/m9-results.json

# Porte M9 (budgets PLAN §6 et régressions > 10 %) — passe sur les métriques M9
python3 tools/m9_gate.py --scope m9 \
  --baseline core/pixelity-bench/m9/baseline.json \
  --current core/pixelity-bench/m9/target/m9-results.json

# Porte complète (M9 + M8 restantes) : sort en code 1 sur les 3 budgets M8 connus
python3 tools/m9_gate.py --scope all \
  --baseline core/pixelity-bench/m9/baseline.json \
  --current core/pixelity-bench/m9/target/m9-results.json

# Rafraîchir la référence (même hôte uniquement)
cp core/pixelity-bench/m9/target/m9-results.json core/pixelity-bench/m9/baseline.json

# Build et exécution directe du binaire autonome
cargo build --manifest-path core/pixelity-bench/m9/Cargo.toml --release --bin m9_bench
./core/pixelity-bench/m9/target/release/m9_bench --help
./core/pixelity-bench/m9/target/release/m9_bench --only opening/
./core/pixelity-bench/m9/target/release/m9_bench --only panzoom/ --frames 60
./core/pixelity-bench/m9/target/release/m9_bench --only m8/retouch/repair --passes 5
./core/pixelity-bench/m9/target/release/m9_bench --only memory24 --json /tmp/m9-mem.json
/usr/bin/time -l ./core/pixelity-bench/m9/target/release/m9_bench --only memory24

# Cold-ish manuel (fixture + sonde en processus neuf)
./core/pixelity-bench/m9/target/release/m9_bench --write-fixture /tmp/m9-12mp.jpg
./core/pixelity-bench/m9/target/release/m9_bench --cold-probe /tmp/m9-12mp.jpg

# Qualité ciblée du nouveau crate
cargo fmt --manifest-path core/pixelity-bench/m9/Cargo.toml -- --check
cargo clippy --manifest-path core/pixelity-bench/m9/Cargo.toml --all-targets -- -D warnings
python3 -m py_compile tools/m9_bench.py tools/m9_gate.py
```

## 7. Références

- `docs/PLAN.md` §6 (budgets), §7.3 (comparaison de performance)
- `docs/benchmarks/M8-cpu.md`, `docs/benchmarks/M5-couleur.md`,
  `docs/benchmarks/M6-io.md`
- `docs/adr/0033-retouche-classique-m8-et-effets.md`
- `core/pixelity-bench/m9/src/main.rs`, `core/pixelity-bench/m9/baseline.json`
- `tools/m9_bench.py`, `tools/m9_gate.py`
