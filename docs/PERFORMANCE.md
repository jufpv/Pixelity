# Pixelity — Performance : état, plan de travail et mesure sur appareil

- **Date** : 2026-12-16
- **Base** : `main`, performance livrée dans `0.8.71+122` (intégration des 6 lots + composition directe surface)
- **Références** : [`docs/GPU.md`](GPU.md), [`docs/M9-GPU.md`](M9-GPU.md),
  [`docs/ANDROID.md`](ANDROID.md), [`docs/adr/0034-rendu-gpu-wgpu-et-zero-copie-android.md`](adr/0034-rendu-gpu-wgpu-et-zero-copie-android.md)
- **Rapports de mesures existants** :
  [`docs/benchmarks/M2-latence.md`](benchmarks/M2-latence.md),
  [`M3-composition.md`](benchmarks/M3-composition.md),
  [`M4-outils.md`](benchmarks/M4-outils.md),
  [`M5-couleur.md`](benchmarks/M5-couleur.md),
  [`M6-io.md`](benchmarks/M6-io.md),
  [`M8-cpu.md`](benchmarks/M8-cpu.md),
  [`M9-performance.md`](benchmarks/M9-performance.md),
  [`M9-gpu-drag.md`](benchmarks/M9-gpu-drag.md),
  [`M9-android.md`](benchmarks/M9-android.md)

> **Convention de lecture** : les chiffres « hôte » proviennent de campagnes Apple M4
> (`--release`, fixtures synthétiques) déjà consignées dans le dépôt. Ils constituent une
> **borne optimiste** et ne valident jamais les budgets Android. Les mesures **Fold 8**
> restent à exécuter : ce document fournit les commandes et signale explicitement les
> lacunes de l'outillage actuel.

---

## 1. Résumé exécutif

Le pipeline interactif actuel est déjà structuré pour éviter les régressions les plus
coûteuses :

1. **Rendu** : le CPU Rust reste la vérité hors affichage (document, export, archive,
   goldens). Sur **Android**, l'affichage est **strictement GPU + zéro-copie** : si le
   GPU/Vulkan ou la surface zéro-copie manque, l'application affiche un écran bloquant
   explicite au démarrage ou dans le canevas, sans jamais basculer en readback/CPU.
   Le repli CPU/readback n'est conservé que pour l'hôte (tests, macOS, `MockSession`).
2. **Transport** : le pont FFI ne renvoie une frame complète que pour établir une base
   (ou si le changement couvre ≥ 50 % de la frame) ; sinon il transmet un **patch** dont
   la taille est exactement `largeur × hauteur × 4` de la dirty-rect cumulée. Ce chemin
   ne sert plus qu'à l'hôte/aux tests : sur Android, la frame est présentée directement
   dans la surface native (`present_viewport`).
3. **Drag Disposition** : les frames de travail sont plafonnées à **512 px de côté et
   262 144 px** (au plus **1 Mio** en RGBA8), puis la pleine résolution est restaurée au
   relâchement sur le transport readback hôte. Les calques sous le calque déplacé et,
   lorsqu'ils sont tous en mode Normal, les calques au-dessus sont mis en cache pour la
   durée du geste.
4. **Frame pacing** : `FfiSession` sépare les notifications de frame, de transformation
   live et d'écran ; le canevas n'entraîne plus de reconstruction de `EditorScreen`
   pendant un déplacement. En zéro-copie, le pipeline Dart `latest-wins` double tampon
   n'empile qu'une présentation en vol et ne réveille Flutter que par
   `surface.present()`.

Les lots **surface Android zéro-copie**, **canevas résident tuilé/mipmappé**, **compositeur
incrémental par chunks**, **cadencement de frame (latest-wins)** et **transport de repli
prémultiplié sans copie** sont intégrés et couverts par des tests hôtes. Le drag et les
éditions composent désormais directement dans la surface native (sans readback) avec les
checkpoints de préfixe/suffixe ; le canevas résident met à jour uniquement les chunks
sales (512 px) et les régions correspondantes des mips. Restent la validation matérielle
Fold 8 et l'instrumentation input-to-photon ; voir §4.

---

## 2. Architecture actuelle du chemin interactif

### 2.1 Cœur Rust et renderers

```
Flutter (CanvasPane, FfiSession)
        │ commandes typées
        ├─ Android strict : presentViewport + surface native zéro-copie
        └─ hôte/tests : requestViewport (FrameDto readback)
        ▼
SessionHandle (pixelity-ffi) ── file de commandes / acteur de session
        │ snapshot immuable + dirty-rects (SessionState::take_dirty)
        ▼
FallbackRenderer (pixelity-ffi)
        ├─ GPU : GpuRenderer (wgpu/Vulkan/Metal) — viewport + surface directe
        └─ CPU : CpuRenderer (pixelity-render-cpu) — vérité document/export ; repli hôte uniquement
```

- **Sélection runtime** : `PIXELITY_RENDERER=auto|cpu|gpu` (ou `PIXELITY_DISABLE_GPU`) ;
  la préférence est résolue à la création de session. `Default = ["gpu"]` dans
  `pixelity-ffi` ; un build CPU seul reste possible par `--no-default-features`.
- **Mode strict Android** : `createAppSession` vérifie backend GPU actif, feature GPU,
  absence de fallback, surface externe, flag zéro-copy et plugin Kotlin natif
  (`evaluateStrictGpuReadiness`). Tout échec produit `StartupFailureSession` + écran
  bloquant. Dans `FallbackRenderer` (`cfg(target_os = "android")`), `render_viewport`,
  `present_viewport`, `attach_viewport_surface` et `resize_viewport_surface` renvoient
  des erreurs typées (`gpu_required`, `gpu_present_failed`, `surface_attach_failed`, …)
  au lieu de basculer sur le CPU. Un build CPU forcé (`pixelity_renderer=cpu`) est donc
  refusé explicitement au démarrage.
- **Hôte/desktop** : le repli CPU historique reste actif pour les tests, les goldens et
  le développement macOS.
- **Périmètre GPU** : calques raster, masques, transformations affines, groupes isolés,
  texte/vecteur/styles/effets prépassés, modes de fusion, LUT de réglages ponctuels.
  Les profils non sRGB, certains réglages spatiaux et le masque racine forcent encore un
  repli CPU par frame/contexte ; le CPU reste la référence d'export et de parité.
- **Caches GPU** (`GpuRenderer`) :
  - cache de préparation CPU des assets par calque (`AssetKey`) ;
  - cache de textures de tuiles source ;
  - **cache de fond** (`drag_cache`) : calques sous le calque déplacé composés une fois
    dans une cible intermédiaire, réutilisée comme backdrop pendant le geste ;
  - **cache de suffixe** (`suffix_cache`) : calques au-dessus du calque déplacé, s'ils
    sont tous en mode Normal (ou groupes isolés Normal), composés une fois puis fusionnés
    en une seule passe par frame ;
  - compteurs de diagnostic exposés aux tests : `drag_cache_builds()`,
    `suffix_cache_builds()`, `used_drag_cache()`.

### 2.2 Dirty-rect et transport FFI

- `SessionState` accumule les dirty-rects depuis la dernière frame : rectangle du trait,
  union des boîtes englobantes ancienne/nouvelle d'un calque déplacé (+ marge 1 px),
  frame complète pour les opérations globales (réglage, document, etc.).
- À chaque `requestViewport`, `SessionHandle::prepare_viewport_frame` :
  - conserve la dernière **frame complète de référence** par clé de viewport
    (`x, y, width, height, out_width, out_height`) et le type de pixels
    (`premultiplied`) ;
  - fusionne la dirty-rect du renderer avec la zone cumulée depuis la base ;
  - si la région est **non vide et de surface < 50 % de la frame**, renvoie
    `FrameDto.region` et `pixels` **déjà croppés** ; sinon renvoie une frame complète et
    remplace la base ;
  - invalide le cache à tout changement de document ou de viewport.
- **Prémultiplication GPU** : `request_viewport` prémultiplie le tampon **en place côté
  Rust** pour le backend GPU (`premultiplied = true`) ; Dart décode directement le tampon
  sans `premultiplyRgba` ni copie plein cadre. Le chemin CPU conserve le format historique
  RGBA8 sRGB droit.
- **Cache de frames Dart** : `FfiSession` ne garde qu'**une seule requête de viewport en
  vol** et coalesce les suivantes sur la plus récente (latest-wins). Les mises à jour de
  transformation pendant un geste sont également coalescées (aucune rafale de commandes
  FFI à 120 Hz).

### 2.3 Canevas Flutter (`canvas_view.dart`)

| Paramètre | Valeur | Rôle |
|---|---:|---|
| Anti-rebond pan/zoom | 90 ms | Évite les demandes pendant un geste de vue |
| Anti-rebond contenu / trait / réglage | 16 ms (0 ms pendant un drag Disposition) | Réactivité des gestes |
| Frame complète max | 2048 px de côté, overscan 100 % | Pan/zoom anticipé borné |
| Frame de trait/retouche | 1024 px de côté, 320 000 px | Streaming pinceau borné |
| **Frame de drag Disposition** | **512 px de côté, 262 144 px (≤ 1 Mio RGBA8)** | **Fluidité du déplacement** |
| Diagnostic | `PIXELITY_RENDERER=... backend=... adapter=... zero_copy=...` | Vérification logcat/Préférences |

- Pendant un drag Disposition : pas d'overscan, anti-rebond nul, frame de travail bornée,
  puis demande pleine résolution au relâchement.
- Les patches sont décodés en petites `ui.Image` superposées à l'image de base
  (`_framePatchImage` / `_framePatchPixelRect`) : aucun décodage plein cadre par échantillon.
- **Séparation des notifications** :
  `PixelitySession.canvasFrameListenable` (frames), `liveStateListenable` (transformations
  intermédiaires) et le notifier d'écran (`addListener`) sont distincts dans `FfiSession` ;
  `CanvasPane` s'abonne aux canaux ciblés et `EditorScreen` isole le canevas dans un
  `RepaintBoundary`. Pendant un drag, les événements `Content` vont au canal live : zéro
  reconstruction d'écran tant que le geste n'est pas terminé.

### 2.4 Chemin zéro-copie Android (branché)

- Kotlin : `ZeroCopyTexturePlugin` (`TextureRegistry.SurfaceProducer`,
  `createSurface`/`resize`/`present`/`releaseSurface`, canal
  `fr.dynatech.pixelity/zero_copy`), toujours activé en mode strict (l'extra
  `pixelity_zero_copy=false` est ignoré et journalisé) ; `System.loadLibrary("pixelity_ffi")`
  est chargé dans le plugin pour résoudre les méthodes JNI ; `capabilities` expose
  `nativeLibraryLoaded` ; un échec de création retourne `null` et alimente l'écran
  bloquant strict ;
- Dart : `CanvasPane` crée la surface native, l'attache au renderer GPU, affiche
  `Texture(textureId)` quand une frame est présentée, et en mode strict (`requiresDirectViewport`)
  n'appelle jamais `requestViewport`/`decodeImageFromPixels` : en cas d'échec de surface
  ou de présentation, il affiche `_DirectViewportError` (« Rendu GPU zéro-copie
  indisponible ») et tente une seule recréation. Le `surfaceId == 0` (premier ID
  Flutter) est accepté ;
- Rust : JNI/NDK confiné à `core/pixelity-ffi/src/android_surface.rs` (ADR-0035),
  `wgpu::Surface` dans `pixelity-render-gpu/src/surface.rs`, formats sRGB, `Fifo`/`AutoVsync`,
  `desired_maximum_frame_latency = 2` ;
- présentation : canevas résident mipmappé pour pan/zoom sans dirty-rect, avec chemin
  rapide « caméra seule » (signature structurelle du document + réutilisation des
  ressources d'affichage persistantes) ; composition directe dans la surface avec
  checkpoints incrémentaux pour drag/éditions/documents hors budget ; une présentation
  latest-wins en vol côté Dart ;
- **ancre de pan/zoom** : la destination Flutter de la texture directe reste calculée
  depuis la géométrie du **dernier viewport réellement présenté** (`_directFrameGeometry`)
  et la transformation d'affichage courante ; la texture n'est plus étirée dans la
  nouvelle zone visible avant l'arrivée de la frame suivante. Le damier Flutter est
  désactivé en mode direct (le shader GPU le compose déjà) ;
- **aperçu vivant des gestes** : `PaintStroke` et `RetouchStroke` dessinent une touche
  provisoire exacte à la position lissée courante dès chaque échantillon pointeur, sans
  modifier l'accumulation ni le résultat final. À fort zoom (où le déplacement pointeur
  est inférieur à l'espacement des touches), chaque mouvement déclenche donc une frame
  directe (~115–120 fps) au lieu d'attendre la touche suivante (~25 fps à 200 %) ;
- **mode strict** : aucune surface attachée/erreur GPU/JNI → erreur typée côté Rust et
  blocage explicite côté Dart ; le repli `request_viewport` + `FrameDto` n'existe plus
  sur Android (conservé hôte/tests).

### 2.5 Limites connues du pipeline actuel

- Le **repli readback** (`request_viewport` + copie GPU complète) n'est plus utilisé
  sur Android ; il subsiste sur l'hôte et dans les tests.
- Le canevas résident met à jour les chunks sales et leurs mips (`encode_mip_update`,
  marge bilinéaire d'un texel par niveau) ; un dirty couvrant tout le canevas ou un
  changement de dimensions/vue/profil reconstruit encore entièrement. Le chemin rapide
  caméra seule évite préparation d'assets et plan canonique lorsque seule la vue change.
- Les dirty-rects restent fusionnées en une boîte englobante avant découpage en chunks ;
  undo/redo global et certains réglages invalident tout le canevas.
- Les outils `Warp` et `Repair` n'ont pas d'aperçu vivant : leur résultat n'est appliqué
  qu'à la fin du geste (comportement documenté).
- Mesures Fold 8 réelles et résultats détaillés : voir
  [`docs/benchmarks/FOLD8.md`](benchmarks/FOLD8.md). La stabilité 8 h n'a pas encore été
  exécutée dans ce dépôt.

---

## 2.6 Validation matérielle Fold 8 (2026-12-16, `0.8.76+127`)

APK release arm64 `dist/pixelity-0.8.76+127-arm64-v8a-release.apk` (SHA-256
`2c641490c9e7460dcf959df4f09c31b2b14c32bdac25c99bb69888e6e07b6f5a`), Fold 8
`SM-F971B`, Android 17, Adreno 840 / Vulkan, 120 Hz. Détail complet et
protocole : [`docs/benchmarks/FOLD8.md`](benchmarks/FOLD8.md).

- Renderer : `backend=gpu fallback=false zero_copy=true`, 0 erreur
  JNI/zéro-copie ; le plugin natif est réellement chargé (`surfaceId=0` accepté).
- **Trait pinceau** (2 s, 3 passes) : 106,6 / 115,1 / 114,1 fps ; 89–98 % des
  intervalles `present2present` ≤ 9 ms (buckets 8 ms), 0 frame perdue. À 200 %
  et 400 %, 115 fps et 112 fps après ajout de l'aperçu vivant exact (contre
  ~25 fps à 200 % avant correctif).
- **Pan** (outil Main, 2 s, 3 passes, dont 200 %) : 114,0–114,3 fps ; 99,6 %
  des intervalles ≤ 9 ms, 0 frame perdue ; pas de déformation de la texture
  directe pendant le déplacement (ancre au dernier viewport présenté).
- **Sauts de zoom** 50/100/200 % : 38–39 frames, 92 % des intervalles ≤ 9 ms
  (le reste après stabilisation), aucune erreur.
- **Mode strict** : `--es pixelity_renderer cpu` → écran bloquant
  « Démarrage impossible » (`backend=cpu ...`), aucun repli CPU/readback.
- **Mémoire** : PSS 1407,5 MiB, RSS 1490,6 MiB.
- **Retouche** : clonage sur contenu à l'échelle ajustée 104,2 fps ; à 200 %
  73,4 fps (Warp/Repair restent appliqués en fin de geste).
- **Correctif 0.8.77+128 — déplacement de calque (Disposition)** : lorsqu'un
  drag forçaît la composition directe (`Legacy`) après un saut dont la
  dirty-rect couvrait tous les chunks, le canevas résident restait à l'ancien
  état ; un pas suivant avec dirty partielle le mettait à jour depuis cette
  base périmée (fragments de calque et damier incohérents). Le canevas résident
  est désormais invalidé dès qu'une frame Legacy est composée sans le mettre à
  jour, et la composition directe affiche le même damier que la passe
  d'affichage du canevas résident. Couvert par
  `core/pixelity-render-gpu/tests/drag_layer_regression.rs` et le test shader
  `composition_display_affiche_le_damier_et_les_pixels_1_1`.
- **Correctif 0.8.78+129 — erreur « support direct absent » après import/création** :
  une erreur de présentation/attache GPU en mode strict détruisait le renderer
  GPU (`mark_fallback`) et faisait ensuite croire à l'absence de support direct.
  En mode strict, le renderer GPU reste désormais actif pour permettre une
  nouvelle tentative ; une panne de construction du canevas résident bascule sur
  la composition directe sans condamner la session (et l'ancien canevas est
  libéré avant d'en allouer un nouveau). Le damier des documents vides utilise
  une passe dédiée sans liaison de texture factice. Couvert par les tests
  `composition_display_bgra_surface_et_document_vide` et
  `imported_photo_4032x3024_renders_ready_display`.
- Limites connues GPU inchangées (profils non sRGB, masque racine, réglages
  spatiaux, inversion alpha) : en mode strict elles remontent une erreur
  typée/écran bloquant avec bouton Réessayer, sans repli CPU ; le canevas
  retente automatiquement après un changement de document. La stabilité 8 h
  reste à exécuter.

---

## 3. Mesures hôte déjà disponibles dans le dépôt

Toutes les valeurs ci-dessous sont des mesures **hôte Apple M4**, sauf mention contraire.
Elles ne sont pas des mesures Fold 8.

### 3.1 Budgets de performance — campagne consolidée M9

Source : [`docs/benchmarks/M9-performance.md`](benchmarks/M9-performance.md) et
`core/pixelity-bench/m9/baseline.json` (profil release, fixtures synthétiques 12 MP).

| Scénario | Statistique | Valeur hôte | Budget | Marge | Statut hôte |
|---|---:|---:|---:|---:|---|
| Ouverture 12 MP JPEG (affichage complet) | médiane | **58,21 ms** | 1 500 ms | 96,1 % | ✅ |
| Pan 12 MP cache chaud | p95 | **0,509 ms** | 8 ms (Rust) | 93,6 % | ✅ |
| Zoom 12 MP cache chaud | p95 | **0,625 ms** | 8 ms (Rust) | 92,2 % | ✅ |
| Composition 8 calques 12 MP | médiane | **89,14 ms** | 120 ms | 25,7 % | ✅ |
| Slider de réglage preview 1600 × 900 | médiane | **27,01 ms** | 33,33 ms (≥ 30 fps) | 19,0 % | ✅ |
| Réglage pleine résolution 12 MP | médiane | **217,54 ms** | 300 ms | 27,5 % | ✅ |
| Trait pinceau 2048² (par échantillon) | p95 | **0,246 ms** | 8,33 ms (120 Hz) | 97,1 % | ✅ |
| Export JPEG q0,9 12 MP | médiane | **185,08 ms** | 800 ms | 76,9 % | ✅ |
| Mémoire 24 MP / 8 calques (pic RSS isolé) | pic | **898,17 Mio** | 1 536 Mio | 41,5 % | ✅ |
| Cold-ish hôte (processus Rust neuf, ouverture + frame) | médiane | **75,18 ms** | 1 200 ms | 93,7 % | ✅ |

Détails complémentaires de la même campagne : décodage JPEG seul 28,44 ms, reconstruction
des 192 tuiles 11,34 ms, encodage JPEG seul 85,51 ms, composition séquentielle de
référence 96,96 ms, cold-ish intérieur ≈ 69,8 ms. La marge du slider preview reste la
plus fine (19 %) et devra être réévaluée avec le bruit d'un appareil Android.

### 3.2 Autres jalons (mesures hôte)

| Domaine | Mesure | Valeur | Budget / référence | Source |
|---|---|---:|---|---|
| M2 — commande cœur | p95 / médiane p95 | 12 µs / 12 µs | < 16 000 µs | `M2-latence.md` |
| M2 — aller-retour FFI | p95 / médiane p95 | 0,171 ms / 0,181 ms | < 16 ms | `M2-latence.md` |
| M3 — composition 8 calques | médiane | 95,96 ms (M4 : 89,22 ms) | ≤ 120 ms | `M3-composition.md`, `M4-outils.md` |
| M3 — frame cache chaud | référence | ≈ 3 ms | information | `M3-composition.md` |
| M3 — dirty-rect 256² | tuiles recomposées | 1 / 4 (viewport 512²) | information | `M3-composition.md` |
| M4 — trait pinceau 120 Hz | p95 par échantillon | 0,248 ms | ≤ 8,33 ms (120 Hz) | `M4-outils.md` |
| M5 — slider preview | médiane | 26,91 ms (p95 29,32) | ≤ 33,33 ms (30 fps) | `M5-couleur.md` |
| M5 — réglage pleine résolution 12 MP | médiane | 208,99 ms | ≤ 300 ms | `M5-couleur.md` |
| M6 — décodage JPEG 12 MP | médiane | 29,12 ms | ≤ 1 500 ms | `M6-io.md` |
| M6 — décodage + 192 tuiles | médiane | 41,23 ms | information | `M6-io.md` |
| M6 — export JPEG q0,9 12 MP | médiane | 186,08 ms | ≤ 800 ms | `M6-io.md` |

### 3.3 M8 restant — opérations hôte toutes sous budget

La campagne consolidée M9 inclut les opérations M8 restantes (budget ≤ 2 000 ms sur 12 MP) :

- 31/31 effets sous 2 s (les plus coûteux : `bokeh` 968,05 ms, `motion` 852,45 ms,
  `zoom` 713,15 ms) ;
- 11/11 cas de retouche sous 2 s (les plus coûteux : `repair_object` 1 329,61 ms,
  `repair_heal` 1 176,94 ms, `repair` 1 016,86 ms ; `sharpen` 89,85 ms et
  `soften` 76,42 ms) ;
- 8/8 actions automatiques sous 2 s (la plus coûteuse : `super_resolution_x2` 553,78 ms,
  puis `background_mask` 392,71 ms et `denoise_grid` 369,57 ms) ;
- 3/3 opérateurs de réglage spatiaux M8 sous 2 s (`denoise_quality` 1 355,44 ms,
  `super_resolution_spatial` 1 191,47 ms, `deband` 708,52 ms).

`tools/m9_gate.py --scope all` constate **0 dépassement enforced** sur les 63 métriques
budgétées ; la porte `--scope m9` reste verte.

### 3.4 Fluidité des déplacements de calques — GPU vs CPU

Source : [`docs/benchmarks/M9-gpu-drag.md`](benchmarks/M9-gpu-drag.md) et
`core/pixelity-bench/gpu_drag/results-host.json` (60 frames mesurées + 4 échauffements,
document 12 MP, calque raster avec masque, dirty plein document, readback inclus dans le
temps GPU).

| Viewport | Calque déplacé | GPU p95 | CPU p95 | Gain p95 |
|---|---|---:|---:|---:|
| 1600 × 900 | 1024 × 1024 | 1,474 ms | 50,234 ms | ×34,1 |
| 1600 × 900 | 2048 × 2048 | 1,156 ms | 58,575 ms | ×50,7 |
| 1600 × 900 | 4000 × 3000 | 1,093 ms | 77,481 ms | ×70,9 |
| 1200 × 800 | 1024 × 1024 | 1,239 ms | 54,354 ms | ×43,9 |
| 1200 × 800 | 2048 × 2048 | 1,312 ms | 55,294 ms | ×42,2 |
| 1200 × 800 | 4000 × 3000 | 1,126 ms | 62,282 ms | ×55,3 |

- GPU p95 **1,09–1,47 ms** (678–915 fps équivalents) contre CPU p95 **50,2–77,5 ms**
  (13–20 fps équivalents) ; cible 60 fps (16,67 ms) largement tenue sur hôte.
- Frame froide GPU (upload initial des textures + allocations) : **17,27–37,36 ms**,
  upload **56 388 608–144 000 000 o** (53,8–137,3 Mio) ; readback par frame
  **5,49 Mio** en 1600 × 900 (`5 760 000` o) et **3,66 Mio** en 1200 × 800
  (`3 840 000` o, aligné `3 891 200` o).
- Proxy de readback isolé (copie + map/poll + déballage, hors rendu) :
  1600 × 900 p50 0,515 ms / p95 1,084 ms ; 1200 × 800 p50 0,410 ms / p95 0,470 ms.
  Le readback et le transfert restent donc une part significative du coût par frame,
  ce qui motive le chemin zéro-copie et le transport par patch/tuiles.
- Mesure préliminaire du transport FFI optimisé (`docs/M9-GPU.md` §5 bis, harnais
  `flutter test`, viewport 512 × 512, 20 déplacements) : **≈ 2,5 ms par aller-retour
  commande + frame GPU** ; la prémultiplication Dart d'un tampon 1024 × 1024 coûtait
  ≈ 2,5–3 ms par frame et n'est plus exécutée sur le chemin GPU.

### 3.5 Garde-fous hôte ajoutés par ce lot

Tests exécutés sur l'hôte de développement (Apple M4) :

| Garde-fou | Fichier | Mesure observée |
|---|---|---|
| Frame de drag ≤ 512 px / 262 144 px puis pleine résolution | `ui/test/performance_regression_test.dart` | travail `512 × 384` = 196 608 px = **786 432 o** ; restauré `2048 × 1270` |
| Patch après petit trait de pinceau | `ui/test/performance_regression_test.dart` | frame 256² : base `262 144 o`, patch **528 o** (région 22 × 6, **0,20 %**), prémultiplié GPU |
| Patch après déplacement de calque vectoriel | `ui/test/performance_regression_test.dart` | base `262 144 o`, patch **10 800 o** (région 54 × 50, **4,12 %**), dirty-rect locale |
| Séparation notifications frame/live/UI | `ui/test/performance_regression_test.dart` | avant fin de drag : UI = 0, frame = 1, live = 3 ; après fin : UI = 1 |
| Caches GPU fond + suffixe | `core/pixelity-render-gpu/tests/perf_drag_cache_counters.rs` | 6 frames de drag : `drag_builds = 1`, `suffix_builds = 1` ; second geste : 2 / 2 après invalidation |
| Cache GPU headless existant | `core/pixelity-render-gpu/tests/headless_gpu.rs` | `cache_sous_calque_deplace_reste_en_parite_et_reduit_les_passes` (parité + compteurs) |
| Widget canevas existant | `ui/test/canvas_frame_test.dart` | plafond 512 px/262 144 px, anti-rebond, patch superposé, prémultiplié |
| FFI existant | `ui/test/ffi_session_test.dart` | frame pacing, patch cumulé, coalescing, transport GPU/CPU |

Ces tests sont des **gardes de régression structurelle** (tailles, ratios, compteurs,
notifications) et non des benchmarks de temps Android.

---

## 4. Plan de performance restant (workstreams)

Chaque workstream a un objectif mesurable, l'état actuel, les actions attendues et des
critères d'acceptation. Les seuils « proposés » complètent les budgets de performance sans
les remplacer.

### 4.1 Surface Android zéro-copie

- **Objectif** : supprimer le readback CPU + copie FFI + décodage Flutter par frame sur
  Android, en présentant directement la texture GPU dans Flutter (`Texture(textureId)`).
- **État** : branché de bout en bout (Kotlin/Dart/Rust, ADR-0035, composition directe
  drag/édition et canevas résident) ; reste la validation matérielle et un test de repli
  terrain.
- **À faire** :
  1. Valider sur appareil la voie API sûre `TextureRegistry.SurfaceProducer` → `Surface`
     → `wgpu::Surface` (ou décider d'un ADR explicite si une exception `unsafe`/JNI est
     indispensable — ne pas la contourner silencieusement) ;
  2. protocole FFI surface (probablement contrat 0.8.0) : `attach_gpu_surface`,
     `resize_gpu_surface`, `detach_gpu_surface`, événements de génération de surface ;
  3. rendre/presenter dans la surface au rythme du worker viewport, sans readback ;
  4. repli automatique vers `FrameDto` si surface absente/détruite/erreur (`DeviceLost`,
     `Outdated`, `Lost`), sans crash ni fuite ;
  5. tests cycle de vie : création, resize/rotation, arrière-plan, destruction, retour au
     premier plan ; validation parité CPU/GPU par captures.
- **Critères d'acceptation** :
  - `logcat` : `PIXELITY_RENDERER=... backend=gpu ... zero_copy=true` (ou diagnostic
    explicite de repli) ;
  - aucun transfert `FrameDto.pixels` par frame en mode zéro-copie (ni readback CPU
    plein cadre) ;
  - drag de calque : p95 frame ≤ 16,67 ms (60 Hz) sur Fold 8, input-to-photon ≤ 50 ms
    (cible produit) ;
  - 0 crash/fuite sur cycles rotation/arrière-plan et soak 8 h ; repli ≤ 1 frame ;
  - aucun `unsafe` ajouté sans ADR dédié.

### 4.2 Canevas résident tuilé et mipmaps

- **Objectif** : conserver les tuiles composées et les niveaux de zoom résidents
  (GPU/CPU) entre les frames, plutôt que recomposer/rééchantillonner une frame complète à
  chaque interaction.
- **État** : cache CPU LRU 256 Mio, cache textures GPU, caches fond/suffixe de drag,
  frame viewport complète renvoyée au canevas ; pas de pyramide de mipmaps viewport ni
  résidence explicite par tuile côté GPU.
- **À faire** :
  1. définir le contrat d'échantillonnage viewport partagé CPU/GPU avec mipmaps
     (niveaux de zoom réduits, bords d'atlas avec bordure 1 px, filtrage linéaire) ;
  2. conserver les tuiles composées visibles dans un cache résident borné (budget
     explicite, LRU/éviction avant allocation, comptabilité mémoire) ;
  3. n'uploader que les tuiles sales (dirty-rect → tuiles) et réutiliser les tuiles
     inchangées pendant pan/zoom/drag ;
  4. mutualiser les cibles intermédiaires (pool borné) et mesurer la pression mémoire sur
     le scénario 24 MP / 8 calques.
- **Critères d'acceptation** :
  - pan/zoom 12 MP : 60 fps, ≤ 8 ms côté Rust (budget de performance), 0 recomposition de tuile pour
    une frame de pan/zoom en cache chaud ;
  - zoom arrière : aucune scintillation/aliasing nouveau hors parité validée, coût par
    frame borné par les tuiles visibles du niveau courant ;
  - mémoire document 24 MP / 8 calques ≤ 1,5 Go (PSS Android) ; budget cache GPU par
    défaut 256 Mio respecté ;
  - ouverture 12 MP ≤ 1,5 s, export/édition inchangés (CPU vérité).

### 4.3 Compositeur incrémental

- **Objectif** : généraliser l'invalidation par dirty-rect/tuiles et le scoping régional
  des passes pour ne plus recomposer tout le viewport à chaque geste.
- **État** : dirty-rects calculées pour traits et transformations de calque, transport
  patch FFI < 50 % de la frame, caches fond/suffixe pour un calque déplacé ; le rendu
  d'une frame reste complet côté renderer (scissor/région non exploités pour toutes les
  passes).
- **À faire** :
  1. utiliser la dirty-rect (ou l'ensemble de tuiles sales) pour limiter les passes
     GPU/CPU au viewport utile, avec scissor et invalidation ciblée des caches ;
  2. étendre les caches de pile (fond/suffixe) aux gestes courants (pan/zoom, sliders,
     multi-calques) sans réutiliser un cache incohérent (comparaison de nœuds/ordre) ;
  3. éviter les boîtes englobantes trop larges : accumulation par tuiles, clipping au
     viewport, arrondis cohérents CPU/GPU ;
  4. garantir la parité pixel/ΔE00 avec le chemin CPU sur chaque optimisation.
- **Critères d'acceptation** :
  - drag Disposition : frame de travail ≤ 512 px / 262 144 px / ≤ 1 Mio ; patch typique
    < 50 % de la frame (mesuré 4,12 % sur le cas vectoriel de référence) ;
  - compteurs GPU : une seule construction `drag_cache` et `suffix_cache` par geste, puis
    0 reconstruction sur les frames suivantes ; invalidation propre à la fin du geste ;
  - aucune régression > 10 % sur les métriques suivies par `tools/m9_gate.py` ;
  - parité CPU/GPU headless conservée (tests ΔE00/SSIM existants).

### 4.4 Frame pacing et ordonnancement

- **Objectif** : produire une frame par vsync au plus, sans accumulation en retard, en
  séparant les canaux d'événements et en alignant présentation et vsync.
- **État** : latest-wins + une seule requête en vol côté Dart, coalescing des
  transformations, anti-rebond 0 ms en drag / 16 ms en contenu / 90 ms en pan-zoom,
  notifications frame/live/UI séparées, `RepaintBoundary` sur le canevas.
- **À faire** :
  1. côté Android/zéro-copie : politique de présentation alignée vsync (`Fifo`/surface),
     abandon des révisions obsolètes, au plus 1–2 frames en vol ;
  2. côté Flutter : déclencher les demandes au prochain vsync plutôt qu'à chaque
     événement pointeur, mesurer le temps de traitement UI + raster ;
  3. ajouter des marqueurs de trace (début/fin de geste, `requestViewport`, frame reçue,
     frame présentée) pour relier entrée → photon dans Perfetto ;
  4. définir et suivre les métriques : p50/p95/p99 frame time, janky %, missed vsync,
     drop de la frame finale au relâchement.
- **Critères d'acceptation** :
  - pendant un drag : 0 notification UI (canal live seul) ; frame de travail ≤ 512 px ;
    frame complète restaurée au relâchement ;
  - cible 60 Hz : p95 frame time ≤ 16,67 ms ; cible 120 Hz pour l'entrée : budget
    échantillon ≤ 8,33 ms ; **input-to-photon ≤ 50 ms** (aligné sur le pinceau) ;
  - slider preview ≥ 30 fps (≤ 33,33 ms/tick) ;
  - janky frames et missed vsync mesurés sur Fold 8 via `dumpsys gfxinfo`/Perfetto, sans
    dégradation > 10 % entre campagnes.

### 4.5 Transport de repli

- **Objectif** : garantir un chemin de repli fiable et prévisible quand GPU/zéro-copie
  n'est pas disponible, sans jamais bloquer l'édition ni gonfler le transfert.
- **État** : `FallbackRenderer` CPU automatique, `FrameDto` complet ou patch < 50 %,
  prémultiplication GPU en place, patch déjà décodé côté Dart, cache de base invalidé
  sur nouveau document/viewport, diagnostics `RendererDiagnostics`.
- **À faire** :
  1. conserver la compatibilité du contrat `FrameDto` (formats droit/prémultiplié,
     `region`, `revision`, `generation`) et des tests existants ;
  2. vérifier sur appareil les bascules `auto` / `cpu` / `gpu` et le repli runtime après
     erreur GPU, avec le même document et la même révision ;
  3. mesurer les coûts du repli (miroir `premultiplyRgba` CPU, transfert complet, mémoire)
     et borner les frames par les plafonds canevas (2048 / 1024 / 512) ;
  4. couvrir les tests de parité fonctionnelle (frame reçue, patch cohérent, pas de
     reconstruction plein tampon) et les scénarios de document nouveau/rotation.
- **Critères d'acceptation** :
  - repli CPU fonctionnel avec `fallback_active=true` et `fallback_reason` stable ;
  - frame complète ≤ plafond canevas, patch `pixels.length = region.w × region.h × 4` ;
  - aucune exception/crash ni fuite d'image Flutter ; 0 crash/ANR en soak ;
  - parité visuelle CPU/GPU et transport identique pour un viewport inchangé.

### 4.6 Validation transversale

- Portes hôte : `./tools/check.sh` (fmt, clippy, tests Rust/Flutter, analyze, FFI),
  `./tools/check.sh --bench` (budgets composition/pinceau/réglages/E/S),
  `python3 tools/m9_bench.py` + `python3 tools/m9_gate.py --scope m9` (budgets de performance et
  régression > 10 %), `python3 tools/gpu_drag_gate.py` (drag GPU).
- Portes nouvelles : `cargo test -p pixelity-render-gpu --test perf_drag_cache_counters`,
  `flutter test test/performance_regression_test.dart`.
- Portes Android (à exécuter sur Fold 8) : `tools/android_metrics.sh --gate`,
  `tools/android_soak.sh` (8 h), campagne manuelle drag/perfetto, validation APK arm64.
- Parité et stabilité : tests headless CPU/GPU, soak 8 h, 12 parcours canoniques.

---

## 5. Mesurer sur Fold 8 / Android

### 5.1 Prérequis et installation

```bash
# Depuis la racine du dépôt
export ANDROID_HOME="${ANDROID_HOME:-/opt/homebrew/share/android-commandlinetools}"
export ADB_BIN="${ADB_BIN:-$ANDROID_HOME/platform-tools/adb}"
"$ADB_BIN" devices -l

# APK release arm64 (à construire une fois ; voir tools/build_apk.sh)
./tools/build_apk.sh --split-per-abi
ls -lh dist/*arm64-v8a*release.apk

# Installer sur le Fold 8 (sérial = colonne 1 de `adb devices`)
"$ADB_BIN" -s <serial> install -r dist/pixelity-<version>-arm64-v8a-release.apk
```

Vérifier l'ABI et l'état de l'écran :

```bash
"$ADB_BIN" -s <serial> shell getprop ro.product.cpu.abi       # arm64-v8a
"$ADB_BIN" -s <serial> shell wm size
"$ADB_BIN" -s <serial> shell wm density
"$ADB_BIN" -s <serial> shell settings get system peak_refresh_rate
"$ADB_BIN" -s <serial> shell settings get system min_refresh_rate
```

Recommandations de campagne : mode avion ou Wi-Fi stable, luminosité fixe, batterie
suffisante, appareil froid avant chaque série, 3 passes par scénario, éviter les
campagnes concurrentes sur le même appareil, consigner modèle/API/ABI/refresh rate dans
le rapport.

### 5.2 Vérifier le renderer actif (`PIXELITY_RENDERER`, logcat)

`MainActivity` lit l'extra d'intention `pixelity_renderer` et l'écrit dans la variable
d'environnement `PIXELITY_RENDERER` avant `createSession` :

```bash
"$ADB_BIN" -s <serial> logcat -c
"$ADB_BIN" -s <serial> shell am force-stop fr.dynatech.pixelity

# auto (défaut), puis comparer avec cpu et gpu
"$ADB_BIN" -s <serial> shell am start -W -n fr.dynatech.pixelity/.MainActivity \
  --es pixelity_renderer auto
"$ADB_BIN" -s <serial> logcat -d -v threadtime | grep -E \
  "PIXELITY_RENDERER|Cœur Rust actif|Pont Rust indisponible"

# Forcer CPU ou GPU sans reconstruire
"$ADB_BIN" -s <serial> shell am start -W -n fr.dynatech.pixelity/.MainActivity \
  --es pixelity_renderer cpu
"$ADB_BIN" -s <serial> shell am start -W -n fr.dynatech.pixelity/.MainActivity \
  --es pixelity_renderer gpu
```

Ligne attendue au démarrage (exemple) :

```text
PIXELITY_RENDERER=auto backend=gpu gpu_feature=true gpu_attempted=true fallback=false
reason=- adapter=<…> device=<vulkan|metal|…> zero_copy=false (…)
```

Le même résumé est visible dans **Préférences → À propos → Rendu** et dans
`logcat`. Si `backend=cpu` avec `preference=gpu`/`auto` sur l'hôte, lire `fallback_reason`
pour distinguer feature désactivée, adaptateur absent et erreur runtime. Sur Android,
`backend=cpu` (par exemple `pixelity_renderer=cpu`) est refusé par l'écran bloquant strict.
Le zéro-copie est obligatoire : l'extra `--ez pixelity_zero_copy false` est ignoré et
journalisé.

### 5.3 Script existant `tools/android_metrics.sh`

Le script mesure le cold start, les statistiques `dumpsys gfxinfo` (lancement + un
glissement fixe), la mémoire PSS/RSS, la taille de l'APK et une trace Perfetto optionnelle.

```bash
# Mesure complète avec APK release
./tools/android_metrics.sh \
  --serial <serial> \
  --package fr.dynatech.pixelity \
  --apk dist/pixelity-<version>-arm64-v8a-release.apk \
  --runs 5 \
  --perfetto-seconds 10 \
  --out dist/android-metrics-fold8

# Porte indicative (cold start, taille APK, PSS)
./tools/android_metrics.sh \
  --serial <serial> \
  --apk dist/pixelity-<version>-arm64-v8a-release.apk \
  --gate \
  --out dist/android-metrics-fold8-gate
```

Sorties : `metrics.json`, `summary.txt`, `cold_start_run_<i>.txt`, `gfxinfo.txt`,
`gfxinfo_framestats.txt`, `perfetto_config.pbtxt`, `perfetto.trace`, `perfetto.log`,
`meminfo.txt`. Options utiles : `--perfetto-seconds 0` pour désactiver Perfetto,
`--runs <n>`.

**Ce que le script couvre** :

- cold start réel (`force-stop` puis `am start -W`, `TotalTime`, médiane/min/max) ;
- frames UI d'un lancement + glissement générique (`input swipe 400 900 400 600 300`),
  percentiles gfxinfo et compteurs jank/missed vsync/slow UI/slow draw ;
- PSS/RSS du processus au premier plan (accueil/éditeur léger) ;
- taille APK (budget ≤ 45 Mo) ;
- trace Perfetto de 5 s par défaut (config `linux.ftrace` sched_switch/cpu_frequency/
  binder_transaction + `android.surfaceflinger.frametimeline`).

**Lacunes à connaissance pour le drag de calque et l'input-to-photon** :

- le script ne pilote **pas** un document 12 MP ni un calque Disposition : le glissement
  `input swipe` ne teste ni le plafond 512 px, ni les patchs, ni les caches GPU ;
- `gfxinfo` est remis à zéro au lancement puis lu après un seul swipe : pas de mesure
  par geste ni de distribution des frames **pendant un drag de calque** ;
- le scénario **24 MP / 8 calques** n'est pas ouvert par le script (la mémoire mesurée est
  celle de l'accueil/éditeur léger) ;
- `--gate` ne vérifie que cold start, APK et PSS — pas les fps, pas le budget pinceau,
  pas la stabilité 8 h ;
- la config Perfetto ne contient pas de source d'événements d'entrée dédiée ni de
  marqueurs applicatifs : elle permet de lire la `frametimeline` SurfaceFlinger
  (scheduled/actual present, jank) et l'ordonnancement CPU/binder, **pas** de calculer
  automatiquement la latence input-to-photon ;
- aucun drapeau `--es pixelity_renderer` n'est ajouté par le script : pour comparer GPU/CPU,
  lancer l'application avec l'extra puis exécuter les mesures (ou ajouter un wrapper).

### 5.4 Mesurer un drag de calque avec `dumpsys gfxinfo`

Procédure manuelle reproductible (ou automatisée par instrumentation UI) :

```bash
PKG=fr.dynatech.pixelity
"$ADB_BIN" -s <serial> shell dumpsys gfxinfo "$PKG" reset

# 1) Ouvrir un document de test (idéalement ≥ 12 MP, plusieurs calques ;
#    2) Outil Disposition, réaliser 3–5 drags de calque de 2 s chacun.
# Puis relever :

"$ADB_BIN" -s <serial> shell dumpsys gfxinfo "$PKG" > dist/gfxinfo-drag.txt
"$ADB_BIN" -s <serial> shell dumpsys gfxinfo "$PKG" framestats > dist/gfxinfo-drag-framestats.txt

grep -E "Total frames rendered|Janky frames|50th percentile|90th percentile|95th percentile|99th percentile|Number Missed Vsync|Number Slow UI thread|Number Slow issue draw commands" dist/gfxinfo-drag.txt
```

Interpréter : `Total frames rendered`, `Janky frames`, percentiles UI/render thread,
`Number Missed Vsync` (cadence), `Number Slow UI thread` (travail Dart/UI),
`Number Slow issue draw commands` (soumission GPU/Flutter). `framestats` fournit les
horodatages par frame pour recalculer des distributions ; ces chiffres ne contiennent
pas le délai du doigt jusqu'à la présentation (input-to-photon).

Pour un geste scripté simple (ne remplace pas un drag de calque) :

```bash
"$ADB_BIN" -s <serial> shell input swipe 500 900 700 600 600
```

### 5.5 Trace Perfetto (frame timeline, ordonnancement, drag réel)

Via le script (trace de 10 s + swipe automatique) :

```bash
./tools/android_metrics.sh --serial <serial> --runs 1 --perfetto-seconds 10 \
  --out dist/android-perfetto-fold8
# → dist/android-perfetto-fold8/perfetto.trace
```

Trace manuelle pendant qu'un opérateur effectue les drags (config produite par le script
ou équivalent) :

```bash
CONFIG=dist/android-perfetto-fold8/perfetto_config.pbtxt
"$ADB_BIN" -s <serial> shell perfetto -c - --txt \
  -o /data/misc/perfetto-traces/pixelity_drag.perfetto-trace < "$CONFIG"
# effectuer les gestes ici, puis :
"$ADB_BIN" -s <serial> pull /data/misc/perfetto-traces/pixelity_drag.perfetto-trace \
  dist/pixelity_drag.perfetto-trace
```

Ouvrir la trace dans <https://ui.perfetto.dev> (ou `trace_processor_shell`) et analyser :

- **`android.surfaceflinger.frametimeline`** : frames planifiées vs présentées,
  jank type, durée de composition ; c'est la référence pour les frame times réels ;
- **`sched/sched_switch`** : temps de thread UI Flutter, thread acteur Rust/worker
  viewport, thread render ;
- **`binder/binder_transaction`** : coût des allers-retours FFI/plateforme ;
- **`power/cpu_frequency`** : throttling/thermal éventuel.

**Comment mesurer l'input-to-photon du drag avec l'outillage actuel** : les scripts ne
le font pas bout-en-bout. Procédure approximative possible : enregistrer une trace
Perfetto pendant un drag manuel et corréler l'horodatage du premier événement tactile
(visible avec `adb shell getevent -lt` sur l'écran tactile, ou après ajout d'une source
d'entrée à la trace) avec l'`actual_present` de la première frame contenant le
déplacement dans la `frametimeline`. Pour une mesure automatisée fiable, il manque :
(1) marqueurs applicatifs (début/fin de geste, `requestViewport`, frame reçue) ;
(2) source d'événements d'entrée dans la config Perfetto ; (3) pilote d'un drag de
calque réel (le swipe `input` n'est pas un drag d'outil Disposition).

### 5.6 Soak et stabilité

```bash
# Campagne complète (critère 0 crash / 0 ANR sur 8 h)
./tools/android_soak.sh --serial <serial> --duration 8h \
  --out dist/android-soak-fold8

# Mode court CI (non probant pour le critère 8 h)
./tools/android_soak.sh --serial <serial> --short --out dist/android-soak-fold8-ci
```

Produit `soak-summary.json`, `summary.txt`, `soak.log`, `monkey.log`,
`logcat-crash.txt`, `logcat-events.txt`, `logcat.txt`. Options : `--throttle`,
`--chunk-seconds`, `--seed`, `--no-rotation`. Lacune : `monkey` génère des interactions
aléatoires ; il ne rejoue pas un scénario de drag/perfetto dédié et ne mesure pas les
frames — il valide stabilité/crash/ANR.

### 5.7 Campagne recommandée sur Fold 8 (ordre proposé)

1. Installer l'APK release arm64, vérifier `PIXELITY_RENDERER` en `auto`, `cpu`, `gpu`.
2. `tools/android_metrics.sh --gate` (cold start, APK, PSS, trace initiale).
3. Fixture 12 MP : ouverture, pan/zoom, 3 drags de calque (gfxinfo + Perfetto), trait
   pinceau, slider preview, réglage pleine résolution, export JPEG.
4. Fixture 24 MP / 8 calques : `dumpsys meminfo` (PSS) après ouverture et après drags ;
   vérifier ≤ 1,5 Go.
5. Comparer GPU vs CPU sur les mêmes gestes (extra `pixelity_renderer`), archiver les
   traces et JSON par scénario.
6. Lancer le soak 8 h sur l'APK release, puis régénérer `docs/M9.md`/`PARITY.md` avec les
   mesures réelles.

---

## Budgets de performance

Appareil cible : tablette Android 2023+, API 31+.

| Scénario | Cible |
|---|---:|
| Ouverture 12 MP JPEG (affichage complet) | ≤ 1,5 s |
| Pan/zoom document 12 MP | 60 fps, ≤ 8 ms côté Rust |
| Trait de pinceau 2048² | 60 fps, input-to-photon ≤ 50 ms |
| Slider de réglage (preview écran) | ≥ 30 fps |
| Application d'un réglage pleine résolution 12 MP | ≤ 300 ms |
| Composition 8 calques 12 MP | ≤ 120 ms |
| Export JPEG qualité 90, 12 MP | ≤ 800 ms |
| Mémoire, document 24 MP / 8 calques | ≤ 1,5 Go |
| Taille APK (arm64 seul) | ≤ 45 Mo |
| Cold start | ≤ 1,2 s |

---

## 6. Cibles d'acceptation et garde-fous

### 6.1 Stabilité cible

| Élément | Cible |
|---|---:|
| Stabilité M9 | 0 crash / 0 ANR sur 8 h |

### 6.2 Budgets et garde-fous du pipeline interactif (hôte + appareil)

| Élément | Cible / garde | Vérification |
|---|---|---|
| Frame de travail drag Disposition | côté ≤ 512 px, ≥ 1 px, surface ≤ 262 144 px (≤ 1 Mio RGBA8) | `performance_regression_test.dart`, `canvas_frame_test.dart` |
| Restauration après drag | frame pleine résolution (> 1024 px de côté, > surface de travail) | idem |
| Anti-rebond | pan/zoom 90 ms ; contenu/geste 16 ms ; drag Disposition 0 ms | `canvas_frame_test.dart` |
| Transport patch | `region` non nul seulement si surface < 50 % de la frame ; `pixels.length = region.w × region.h × 4` ; base complète conservée | `ffi_session_test.dart`, `performance_regression_test.dart`, tests Rust `engine.rs` |
| Cache GPU fond/suffixe | 1 construction par geste, 0 reconstruction sur les frames suivantes ; invalidé à `set_moving_layer(None)` / nouveau geste | `perf_drag_cache_counters.rs`, `headless_gpu.rs` |
| Frame pacing | 0 notification UI pendant un drag ; frame et live séparés ; frame finale + UI après `endLayerTransform` | `performance_regression_test.dart`, `ffi_session_test.dart` |
| Prémultiplication GPU | `premultiplied=true` côté GPU, décodage Dart direct sans allocation plein cadre | `ffi_session_test.dart`, `canvas_frame_test.dart` |
| Drag GPU hôte | p95 ≤ 16,67 ms (60 fps), gain vs CPU ≥ 1× | `tools/gpu_drag_gate.py` |
| Régressions hôte | échec si dépassement budget ou régression > 10 % vs baseline | `tools/m9_gate.py` |
| Frame time Android (proposé) | p95 ≤ 16,67 ms à 60 Hz ; budget échantillon entrée ≤ 8,33 ms à 120 Hz | `dumpsys gfxinfo`, Perfetto |
| Input-to-photon (proposé / pinceau) | ≤ 50 ms | Perfetto + marqueurs (à instrumenter) |
| Jank (proposé) | janky frames et missed vsync en baisse/non régression > 10 % entre campagnes | `dumpsys gfxinfo`, Perfetto |
| Mémoire caches | cache GPU par défaut 256 Mio ; mémoire document ≤ 1,5 Go | code + `dumpsys meminfo` |
| Stabilité | 0 crash / 0 ANR sur 8 h | `tools/android_soak.sh` |

---

## 7. Commandes hôte de validation

```bash
# Garde-fous GPU (drag cache fond + suffixe)
cd core
cargo fmt -p pixelity-render-gpu -- --check
cargo clippy -p pixelity-render-gpu --test perf_drag_cache_counters -- -D warnings
cargo test -p pixelity-render-gpu --test perf_drag_cache_counters -- --nocapture
# Test headless existant (parité + compteurs)
cargo test -p pixelity-render-gpu --test headless_gpu \
  cache_sous_calque_deplace_reste_en_parite_et_reduit_les_passes -- --nocapture

# Bibliothèque hôte FFI puis garde-fous Flutter
cargo build -p pixelity-ffi

cd ../ui
flutter analyze
# Nouveaux garde-fous (widget 512 px + patchs + frame pacing)
PIXELITY_FFI_LIB="$PWD/../core/target/debug/libpixelity_ffi.dylib" \
  flutter test test/performance_regression_test.dart -r expanded
# Suites existantes associées
flutter test test/canvas_frame_test.dart test/ffi_session_test.dart test/m9_gpu_test.dart
# Suite complète
flutter test

# Campagnes hôte et portes
cd ..
python3 tools/m9_bench.py --output core/pixelity-bench/m9/target/m9-results.json
python3 tools/m9_gate.py --scope m9 \
  --baseline core/pixelity-bench/m9/baseline.json \
  --current core/pixelity-bench/m9/target/m9-results.json
cargo build --manifest-path core/pixelity-bench/gpu_drag/Cargo.toml --release --bin gpu_drag_bench
./core/pixelity-bench/gpu_drag/target/release/gpu_drag_bench \
  --json core/pixelity-bench/gpu_drag/results-host.json
python3 tools/gpu_drag_gate.py --current core/pixelity-bench/gpu_drag/results-host.json
./tools/check.sh --bench
```

Sur Linux/macOS, remplacer `libpixelity_ffi.dylib` par `libpixelity_ffi.so` si nécessaire ;
sans bibliothèque FFI, les tests FFI de `performance_regression_test.dart` sont marqués
`skipped` avec le motif explicite (seul le test widget s'exécute).

---

## 8. Références

- [`docs/ARCHITECTURE.md`](ARCHITECTURE.md) — contrat FFI, rendu, transport
- [`docs/GPU.md`](GPU.md), [`docs/M9-GPU.md`](M9-GPU.md), [`docs/adr/0034-rendu-gpu-wgpu-et-zero-copie-android.md`](adr/0034-rendu-gpu-wgpu-et-zero-copie-android.md)
- [`docs/benchmarks/M2-latence.md`](benchmarks/M2-latence.md),
  [`M3-composition.md`](benchmarks/M3-composition.md),
  [`M4-outils.md`](benchmarks/M4-outils.md),
  [`M5-couleur.md`](benchmarks/M5-couleur.md),
  [`M6-io.md`](benchmarks/M6-io.md),
  [`M8-cpu.md`](benchmarks/M8-cpu.md),
  [`M9-performance.md`](benchmarks/M9-performance.md),
  [`M9-gpu-drag.md`](benchmarks/M9-gpu-drag.md),
  [`M9-android.md`](benchmarks/M9-android.md)
- [`docs/ANDROID.md`](ANDROID.md), [`tools/README.md`](../tools/README.md)
- Code : `core/pixelity-render-gpu/src/renderer.rs`,
  `core/pixelity-ffi/src/api/engine.rs`, `core/pixelity-app/src/session.rs`,
  `core/pixelity-app/src/actor.rs`, `ui/lib/data/ffi_session.dart`,
  `ui/lib/features/editor/canvas_view.dart`,
  `ui/android/app/src/main/kotlin/fr/dynatech/pixelity/{MainActivity,ZeroCopyTexturePlugin}.kt`
- Outils : `tools/android_metrics.sh`, `tools/android_soak.sh`,
  `tools/android_integration.sh`, `tools/android_ci.sh`, `tools/m9_bench.py`,
  `tools/m9_gate.py`, `tools/gpu_drag_gate.py`
- Tests de garde : `ui/test/performance_regression_test.dart`,
  `core/pixelity-render-gpu/tests/perf_drag_cache_counters.rs`,
  `core/pixelity-render-gpu/tests/headless_gpu.rs`,
  `ui/test/canvas_frame_test.dart`, `ui/test/ffi_session_test.dart`
