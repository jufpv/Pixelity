# M6 — E/S et persistance : mesures

- **Date** : 2026-12-14
- **Machine** : Apple M4, 10 cœurs (4 performance + 6 efficacité), macOS 27.0.1
- **Profil** : `--release` (`lto = "thin"`, `codegen-units = 1`, `strip = "debuginfo"`)
- **Outil** :
  - `cargo run -p pixelity-io --release --example io_bench`
- **Budgets** : `docs/PLAN.md` §6 — ouverture 12 MP JPEG (affichage
  complet) **≤ 1,5 s** et export JPEG qualité 90, 12 MP **≤ 800 ms**.
- **Portée de la mesure** : moteur hôte (crate `pixelity-io`), sans tablette
  Android réelle ni latence FFI/Flutter. Les chiffres Android restent à relever
  (voir §5).

## 1. Ouverture 12 MP (4000 × 3000)

### Scénario

- image synthétique **4000 × 3000 px** générée à l'exécution une seule fois
  hors mesure : dégradé RVB, damier, rayures, deux aplats dans les coins et
  bande inférieure à alpha variable ;
- encodage de préparation hors mesure, en mémoire : **JPEG qualité 0,9**
  (`2 951 749` octets) et **PNG** (`3 818 417` octets) via
  `pixelity_io::encode_image` ; l'image RGBA source (48 Mo) est libérée avant la
  mesure ;
- décodage mesuré par `pixelity_io::decode_image` sur les octets JPEG :
  **1 warmup** puis **3 passes** mesurées ; vérification à chaque passe des
  dimensions `4000 × 3000`, de la taille du tampon RGBA et de la présence de
  pixels non transparents et non nuls (`12 000 000` pixels non transparents) ;
- le décodage **PNG** est mesuré selon le même protocole (1 warmup,
  3 passes) à titre d'information ;
- la reconstruction des tuiles (`TileGrid::from_fn` 4000 × 3000, **192 tuiles**
  de 256²) est mesurée :
  - **seule** sur des pixels déjà décodés (1 warmup, 3 passes) ;
  - **combinée au décodage JPEG** (1 warmup, 3 passes), pour refléter le coût
    d'import réel (décodage + remplissage de la grille de tuiles) ;
- le budget `--decode-budget-ms` (défaut **1500 ms**) s'applique à la médiane
  du **décodage JPEG seul** ; le décodage + tuiles est comparé au même budget
  à titre d'information.

### Résultats (3 exécutions)

| Exécution | min (ms) | médiane (ms) | p95 (ms) | max (ms) |
|---|---|---|---|---|
| 1 — décodage JPEG | 28,94 | 29,03 | 29,10 | 29,10 |
| 2 — décodage JPEG | 28,97 | 29,12 | 29,25 | 29,25 |
| 3 — décodage JPEG | 29,12 | 29,58 | 33,71 | 33,71 |
| **Médiane / retenu** | **28,97** | **29,12** | **29,25** | **29,25** |

| Statistique | Valeur | Budget | Marge |
|---|---|---|---|
| minimum | 28,97 ms | 1500 ms | 98,1 % |
| **médiane** | **29,12 ms** | **1500 ms** | **98,1 %** |
| p95 | 29,25 ms | 1500 ms | 98,1 % |
| maximum observé | 29,25 ms | 1500 ms | 98,1 % |

Mesures complémentaires, mêmes 3 exécutions :

| Exécution | PNG min / méd. / p95 / max (ms) | Tuiles seules min / méd. / p95 / max (ms) | JPEG + tuiles min / méd. / p95 / max (ms) |
|---|---|---|---|
| 1 | 16,39 / 16,53 / 16,54 / 16,54 | 11,92 / 11,92 / 12,36 / 12,36 | 41,03 / 41,07 / 41,16 / 41,16 |
| 2 | 16,27 / 16,34 / 16,49 / 16,49 | 11,94 / 12,11 / 12,28 / 12,28 | 41,10 / 41,23 / 41,35 / 41,35 |
| 3 | 16,21 / 16,36 / 16,37 / 16,37 | 12,06 / 12,30 / 12,40 / 12,40 | 41,14 / 41,26 / 41,41 / 41,41 |
| **Médiane / retenu** | **16,27 / 16,36 / 16,49 / 16,49** | **11,94 / 12,11 / 12,36 / 12,36** | **41,10 / 41,23 / 41,35 / 41,35** |

- **Ouverture complète décodage + tuiles** : médiane retenue **41,23 ms**
  pour 1500 ms, soit **97,3 % de marge** (information, même budget).
- **Décodage PNG** : médiane **16,36 ms** (information, sans budget).
- **Tuiles seules** : médiane **12,11 ms** pour 192 tuiles.

### Lecture

- Le décodage JPEG 12 MP tient le budget avec une marge très large
  (**98,1 %**). Le décodage PNG synthétique est encore plus rapide que le
  JPEG ici, car l'image est un dégradé/motif très compressible et le PNG
  utilise un flux zlib simple.
- La conversion `decode_image` → `TileGrid::from_fn` ajoute ≈ 12 ms ; le
  scénario « ouverture » incluant la reconstruction des tuiles reste à
  **41,23 ms** médians, très sous 1,5 s.
- Le coût de préparation (hors mesure) est de ≈ 30 ms pour générer l'image,
  ≈ 90 ms pour encoder le JPEG et ≈ 31 ms pour le PNG : il ne doit pas être
  confondu avec le décodage mesuré.
- **Réserve de représentativité** : le JPEG synthétique pèse 2,95 Mo pour
  12 MP ; une photo réelle de même résolution (3 à 6 Mo, davantage de
  hautes fréquences et de chroma) peut être plus lente à décoder. La marge
  de ×50 laisse de la place, mais une campagne sur photos réelles reste à
  faire.

## 2. Export JPEG 12 MP (4000 × 3000)

### Scénario

- document **4000 × 3000 px** avec un calque raster plein opaque (même motif
  synthétique sans alpha), construit hors mesure
  (`TileGrid::from_fn` + `ContentMap` + `DocModel::from_layers`, 1 calque) ;
- à chaque passe : **composition** de la frame complète via
  `pixelity_core::compose_document` (référence export, séquentielle), puis
  **encodage** via `pixelity_io::encode_image` en **JPEG qualité 0,9**
  (`EncodeOptions { format: Jpeg, quality: 0.9, .. }`) ;
- la durée mesurée est **composition + encodage** ; composition et encodage
  sont aussi chronométrés séparément pour l'analyse ;
- **3 passes** ; à chaque passe vérification des dimensions de la frame
  (48 Mo), de sa non-vacuité, de la signature JPEG (`detect_format`) et
  d'une taille d'encodage > 0 (`2 944 616` octets) ;
- les formats **PNG**, **TIFF** et **WebP sans perte** sont encodés une fois
  chacun à titre d'information (encodage seul, sans budget) ;
- le budget `--export-budget-ms` (défaut **800 ms**) s'applique à la médiane
  du total composition + encodage JPEG.

### Résultats (3 exécutions)

| Exécution | min (ms) | médiane (ms) | p95 (ms) | max (ms) |
|---|---|---|---|---|
| 1 — export total | 186,06 | 186,08 | 186,61 | 186,61 |
| 2 — export total | 185,92 | 186,21 | 186,46 | 186,46 |
| 3 — export total | 186,02 | 186,03 | 186,39 | 186,39 |
| **Médiane / retenu** | **186,02** | **186,08** | **186,46** | **186,46** |

| Statistique | Valeur | Budget | Marge |
|---|---|---|---|
| minimum | 186,02 ms | 800 ms | 76,7 % |
| **médiane** | **186,08 ms** | **800 ms** | **76,7 %** |
| p95 | 186,46 ms | 800 ms | 76,7 % |
| maximum observé | 186,46 ms | 800 ms | 76,7 % |

Décomposition (mêmes 3 exécutions) :

| Exécution | composition min / méd. / p95 / max (ms) | encodage JPEG min / méd. / p95 / max (ms) |
|---|---|---|
| 1 | 98,91 / 99,04 / 99,22 / 99,22 | 87,01 / 87,17 / 87,39 / 87,39 |
| 2 | 98,99 / 99,03 / 99,30 / 99,30 | 86,93 / 87,16 / 87,18 / 87,18 |
| 3 | 99,00 / 99,03 / 99,38 / 99,38 | 86,98 / 87,01 / 87,03 / 87,03 |
| **Médiane / retenu** | **98,99 / 99,03 / 99,30 / 99,30** | **86,98 / 87,16 / 87,18 / 87,18** |

Encodages complémentaires (1 passe par exécution, information, médiane des
3 exécutions, même motif) :

| Format | Temps médian (ms) | Taille (octets) | Remarque |
|---|---|---|---|
| PNG | 28,21 | 3 818 110 | lossless |
| TIFF | 2,99 | 48 000 598 | non compressé |
| WebP | 20,20 | 1 224 670 | **sans perte uniquement** (`image` 0.25.8) |

### Lecture

- L'export JPEG 12 MP complet (composition de référence + encodage qualité
  0,9) tient le budget de 800 ms avec **76,7 % de marge**. La composition
  séquentielle `compose_document` pèse ≈ 99 ms et l'encodage JPEG ≈ 87 ms ;
  les deux sont stables sur les trois exécutions (écart < 1 ms).
- Le scénario n'utilise volontairement pas `CpuRenderer` (parallèle par
  tuiles), car `pixelity-io` ne dépend pas de `pixelity-render-cpu` et la
  référence export est `compose_document` ; le budget est donc tenu même avec
  la composition séquentielle, sans optimisation du moteur.
- Le format WebP n'est encodé qu'en **sans perte** : la qualité 0,9 est
  ignorée par l'encodeur de `image` 0.25.8. L'encodage HEIC/HEIF n'est pas
  livré (erreur typée `unsupported_format`). Les métadonnées EXIF/ICC ne sont
  pas réinjectées à l'encodage (`keep_metadata` accepté mais sans effet), ce
  qui est une limite fonctionnelle de M6, pas un gain mesuré.

## 3. Aller-retour `.imgn` 12 MP sans perte

### Scénario

- `SessionArchive` 4000 × 3000 px avec un document et un calque raster plein
  (motif synthétique varié, alpha variable), grille de **192 tuiles**
  (**50 331 648** octets de tuiles), sélection absente ;
- `write_archive` puis `read_archive` mesurés dans la même passe ; **1 passe
  par exécution** (option `--archive-passes`, défaut 1), sans budget ;
- vérification **octet à octet de toutes les tuiles** (192 tuiles,
  **50 331 648 octets comparés**, soit 12 582 912 pixels), plus dimensions du
  document, nom, espace colorimétrique, calques et dimensions/nombre de tuiles
  de la grille relue ;
- mesure en mémoire uniquement (ni `write_archive_file`/`fsync`, ni `rename`
  atomique, ni coût SAF Android).

### Résultats (3 exécutions)

| Exécution | écriture (ms) | lecture (ms) | taille (octets) | taille (Mo) | égalité exacte |
|---|---|---|---|---|---|
| 1 | 191,01 | 27,27 | 3 024 453 | 2,88 | oui (192 tuiles) |
| 2 | 190,46 | 27,12 | 3 024 453 | 2,88 | oui (192 tuiles) |
| 3 | 190,96 | 27,17 | 3 024 453 | 2,88 | oui (192 tuiles) |
| **Médiane / retenu** | **190,96** | **27,17** | **3 024 453** | **2,88** | **oui** |

### Lecture

- L'aller-retour `.imgn` est **sans perte** : les 50 331 648 octets de tuiles
  relus sont identiques octet à octet aux tuiles d'origine, et le conteneur
  ZIP déterministe produit la même taille à chaque exécution.
- L'écriture (≈ 191 ms) est dominée par la compression DEFLATE des 192 tuiles
  et la construction du ZIP en mémoire ; la lecture (≈ 27 ms) décompresse et
  reconstruit la grille. Le motif synthétique se compresse fortement
  (50,3 Mo → 2,88 Mo) ; une photo réelle sera plus volumineuse et plus lente
  à compresser.
- Aucun budget n'est imposé pour `.imgn` (le DoD exige l'aller-retour sans
  perte) ; ces chiffres servent de référence et de garde-fou de régression.
- **Coût WAL** : `WalJournal::append` ré-encode l'archive complète via
  `write_archive` avant d'ajouter la trame et d'appeler `sync_data` ; sur
  12 MP, chaque trame d'autosave paie donc le coût d'écriture complet
  (≈ 191 ms hors disque et sync sur cette machine), ce qui motivera
  probablement un journal incrémental ou une cadence adaptée (M9).

## 4. Porte de performance

`tools/check.sh --bench` exécute désormais :

```bash
cargo run -p pixelity-io --release --example io_bench \
  -- --decode-budget-ms 1500 --export-budget-ms 800
```

Le programme sort en code **1** si la médiane du décodage JPEG dépasse
1500 ms ou si la médiane de l'export JPEG dépasse 800 ms ; code **2** pour
des arguments invalides ; code 0 sinon. Les vérifications d'intégrité
(dimensions, pixels non vides, signature JPEG, égalité `.imgn`) échouent
également en code 1. Les budgets nominaux sont utilisés tels quels dans la
porte (pas de marge CI ×3 à ce stade, vu les marges observées).

## 5. Limites

- **Mesure hôte, pas tablette Android** : les chiffres valent pour le moteur
  CPU hôte (`--release`, Apple M4). L'ouverture réelle sur tablette inclut
  le pont FFI, Flutter, le transfert/affichage de l'image et un CPU moins
  rapide ; l'export réel inclut l'écriture SAF/MediaStore, `fsync` et le
  partage. Ces étapes restent à instrumenter (Perfetto / `dumpsys gfxinfo`).
- **Image synthétique** : le motif est déterministe et très compressible
  (JPEG 2,95 Mo, `.imgn` 2,88 Mo). Photos réelles, bruit, texte et alpha
  dense donneront des tailles et des temps supérieurs ; prévoir une passe sur
  corpus réel.
- **Codecs** : WebP est encodé **sans perte uniquement** (qualité ignorée),
  HEIC n'est **pas encodé** (décodage seulement), et les métadonnées
  EXIF/ICC **ne sont pas réinjectées** à l'encodage. Le scénario export ne
  teste donc ni la préservation EXIF/ICC ni un JPEG progressif.
- **WAL** : non mesuré dans `io_bench` ; son coût archive complète est
  documenté au §3 et inclut en production l'écriture disque et `sync_data`.
- **`.imgn` en mémoire** : `write_archive`/`read_archive` ne mesurent pas
  `write_archive_file` (temporaire + `sync_all` + `rename`), ni les accès
  SAF ; une passe unique par exécution (variabilité non évaluée).
- **Budget décodage** : appliqué au décodage JPEG seul ; l'ouverture
  complète avec reconstruction des tuiles est mesurée et comparée au même
  budget à titre d'information (41,23 ms médians, 97,3 % de marge).

## 6. Commandes de reproduction

```bash
cd core
cargo run -p pixelity-io --release --example io_bench
cargo run -p pixelity-io --release --example io_bench -- --passes 5
cargo run -p pixelity-io --release --example io_bench -- --decode-budget-ms 1500 --export-budget-ms 800
cargo test -p pixelity-io
cargo clippy -p pixelity-io --all-targets -- -D warnings
cd ..
./tools/check.sh --bench
```

## Prochaines étapes

- Instrumenter ouverture et export sur tablette Android réelle (Perfetto,
  `dumpsys gfxinfo`, SAF/MediaStore), avec un corpus de photos réelles 12 MP.
- Mesurer et réduire le coût du WAL 12 MP (compression incrémentale par
  tuiles ou cadence d'autosave adaptative) et le coût de
  `write_archive_file` (fsync/rename).
- Réinjecter EXIF/ICC à l'export, évaluer un encodeur WebP avec perte et un
  encodeur HEIC optionnel si une dépendance compatible licence est retenue.
- Éventuellement paralléliser la compression `.imgn` par tuiles et éliminer
  la copie RGB intermédiaire de l'encodage JPEG pour les frames opaques.

## Références

- `docs/PLAN.md` §6 (budgets), §7.3 (comparaison de performance)
- `docs/benchmarks/M5-couleur.md`
- `core/pixelity-io/examples/io_bench.rs`
- `core/pixelity-io/src/{codec.rs,imgn.rs,wal.rs}`
- `core/pixelity-core/src/{render.rs,tile.rs,tree.rs}`
- `tools/check.sh`
