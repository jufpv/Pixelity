# Spécification technique — backend GPU `wgpu` et zéro-copie Android

- **Statut** : implémenté en M9 et intégré sur `main` (feature Cargo `gpu` active par défaut,
  contrat FFI `0.7.0`, zéro-copie strict Android câblé et validé sur Fold 8).
- **Décision de rattachement** :
  [`ADR-0034`](adr/0034-rendu-gpu-wgpu-et-zero-copie-android.md) — option B retenue —
  et [`ADR-0035`](adr/0035-exception-unsafe-surface-android.md) (exception JNI/NDK confinée).
- **Rapports** : [`M9.md`](M9.md), [`M9-GPU.md`](M9-GPU.md),
  [`PERFORMANCE.md`](PERFORMANCE.md).
- **Invariant directeur** : CPU déterministe = vérité (`pixelity-core` /
  `pixelity-render-cpu`) ; GPU = **viewport interactif uniquement**. Export, `.imgn`,
  histogramme, vignettes et goldens ne passent jamais par le GPU.

Ce document décrit le contrat technique du crate `pixelity-render-gpu`, le pipeline de passes,
les formats de textures, la synchronisation et les caches, la sélection runtime/le repli CPU,
le transport zéro-copie Android et le protocole de validation de parité. Les noms de types et
méthodes décrivent l'implémentation livrée.

---

## 1. Frontières et vue d'ensemble

```
┌──────────────────────── Flutter / Dart ─────────────────────────┐
│ CanvasView : gestes pan/zoom/pinceau, demande ViewportRequest    │
│  ├─ mode CPU (existant) : FrameDto → premultiply → ui.Image      │
│  ├─ mode GPU zéro-copie : Texture(textureId) + événements d'état │
│  └─ MockSession (inchangé)                                       │
└───────────────▲──────────────────────────────┬───────────────────┘
                │ SessionEvent / mode viewport  │ commandes typées
┌───────────────┴─────────────── pixelity-ffi ────▼───────────────────┐
│ contrat 0.7.0 : requestViewport (hôte/tests), presentViewport,     │
│ attachViewportSurface / resizeViewportSurface / detachViewportSurface│
└───────────────▲──────────────────────────────┬───────────────────┘
                │ instantanés immuables        │ demande de frame
┌───────────────┴────── pixelity-app ─────────────▼───────────────────┐
│ SessionActor (propriétaire état) → worker viewport (GPU ou CPU)   │
│ Politique : auto / cpu, allowlist opérateurs, repli par frame     │
└───────▲──────────────────────────────┬────────────────────────────┘
        │ DocModel / TileGrid Arc      │ résultats
┌───────┴──────────────┐      ┌────────▼───────────────────────────┐
│ pixelity-core           │      │ pixelity-render-cpu (vérité, repli)  │
│ tuiles, blend, ops…   │      │ pixelity-render-gpu (wgpu, viewport) │
└───────────────────────┘      └────────┬───────────────────────────┘
                                        │ Surface Android (zéro-copie)
                              ┌─────────▼──────────┐
                              │ Kotlin TextureRegistry│
                              │ SurfaceProducer/ST   │
                              └────────────────────┘
```

Règles de dépendance inchangées (`docs/ARCHITECTURE.md` §1) :

- `pixelity-core` : aucune dépendance OS/GPU/FS/temps ; aucune modification de domaine pour
  le GPU.
- `pixelity-app` : porte les ports et la politique de rendu ; ne dépend pas de `wgpu`.
- `pixelity-render-gpu` : dépend de `pixelity-app`/`pixelity-core` (lecture types de rendu) et de
  `wgpu` + `bytemuck` ; **aucune** dépendance JNI/Android dans ce crate (isolé par un port de
  surface).
- `pixelity-ffi` : seul à parler à Dart ; reçoit les événements de surface de Kotlin via le
  pont et les transmet au port viewport sans règle métier. Le module
  `android_surface.rs` (compilé uniquement pour Android) porte l'unique exception `unsafe`
  du workspace, confinée à la conversion `Surface` → `ANativeWindow*` (ADR-0035).
- `ui/android` : Kotlin possède `TextureRegistry`, les surfaces et le cycle de vie Android ;
  il ne compose ni ne calcule de pixels.

---

## 2. Formats de données et couleur

### 2.1 Table des formats

| Objet | Format stockage / API | Espace | Remarques |
|---|---|---|---|
| Tuiles documentaires (`TileGrid`) | `Rgba8` sRGB **droit**, 256×256 (256 Kio) | sRGB 8 bits, profil `DocModel.profile` | inchangé, vérité CPU |
| Textures source GPU (tuiles/calques) | `Rgba16Float` | linéaire sRGB D65 **prémultiplié** | conversion CPU via `Rgba8::to_linear_premultiplied_in` puis téléversement ; cache par tuile/profil |
| Masques (calque, groupe, sélection) | `R8Unorm` | linéaire 0..1 | `r / 255` identique au CPU |
| Cibles de calques/groupes/effets/réglages | `Rgba16Float` | linéaire sRGB D65 prémultiplié | ping-pong, jamais 8 bits |
| Tables de profil / LUT | `Rgba16Float` ou `Rgba8Unorm` selon table | données CPU identiques | téléversées depuis `pixelity-color`/`pixelity-core` |
| Assets texte/vecteur/styles | texture issue des assets CPU `Rgba8`/couverture | convertie comme source | pas de re-rastérisation GPU en M9 |
| Surface de présentation | `Bgra8UnormSrgb` ou `Rgba8UnormSrgb` (selon adaptateur) | sRGB 8 bits prémultiplié/opaque | encodage final identique à `Rgba8::from_linear_premultiplied` |
| Cible de test hors écran | `Rgba8UnormSrgb` (ou équivalent) | sRGB 8 bits droit (comparaison) | readback asynchrone, hors production |

### 2.2 Règles de couleur

1. Toutes les opérations de composition, filtrage, fusion, réglage et effet s'exécutent en
   **linéaire sRGB D65 prémultiplié f16 minimum** (f32 autorisé dans les calculs par pixel).
2. Les textures de couleur sont **toujours prémultipliées**. Un échantillonnage bilinéaire
   sur une texture droite est interdit (halos sombres/clair sur les bords alpha).
3. Le blend matériel n'est utilisé que pour les formules exactement équivalentes à
   `pixelity_core::blend::composite` (typiquement source-over prémultiplié :
   `src_factor = One`, `dst_factor = OneMinusSrcAlpha`) ; les autres modes sont calculés en
   shader puis prémultipliés et mélangés.
4. La passe finale convertit linéaire prémultiplié → sRGB 8 bits avec la même OETF/tables
   que le cœur. Le chemin `Rgba8::from_linear_premultiplied` fait foi ; une différence
   d'arrondi matériel (sRGB surface) est admise uniquement si elle passe le seuil ΔE00 de
   parité.
5. Les profils Display P3/Adobe RGB sont convertis vers l'espace de travail linéaire sRGB
   D65 exactement comme le CPU (mêmes tables ; écrêtage hors gamut identique). Un profil
   non couvert par l'allowlist force le repli CPU de la frame.
6. Aucune gestion couleur implicite de Flutter/Dart : l'image présentée est déjà encodée
   sRGB, prémultipliée ; le canevas Flutter ne fait qu'afficher la texture.

### 2.3 Tuiles, atlas et échantillonnage

- Les tuiles 256² sont stockées en atlas GPU avec **bordure d'un pixel** contenant les pixels
  voisins (ou en texture d'étendue du calque si dimensions et mémoire compatibles avec
  `max_texture_size`). Un échantillonnage bilinéaire ne doit jamais franchir une frontière
  de tuile sans lire la bordure correcte.
- Les mises à jour de tuiles sales mettent à jour la tuile et sa bordure (voisins) dans la
  même soumission.
- Filtre : `ClampToEdge` aux bords du document/calque ; `Linear` pour les transformations non
  entières et le viewport ; `Nearest` uniquement sur le chemin exact 1:1/translation entière
  lorsqu'il reproduit le CPU.
- **Contrat viewport partagé** : l'échantillonnage du viewport (fenêtre document → pixels
  écran, échelle continue, mipmaps éventuels) est défini une seule fois et implémenté dans
  `pixelity-render-cpu` (référence) et `pixelity-render-gpu` à l'identique. Le chemin identité
  1:1 reste exact (aucun golden M3/M4/M5 modifié). Le contrat d'échantillonnage du viewport est partagé entre
  `CpuRenderer` et `GpuRenderer` ; les optimisations du canevas résident (tuiles sales,
  mipmaps, chemin caméra seule) restent alignées sur les tests de parité.

---

## 3. Pipeline de passes

### 3.1 Ordre logique (identique à `pixelity-core::render`)

Parcours **bas → haut**. Un groupe est **isolé** (cible dédiée) dès qu'il porte une opacité,
un masque ou un mode autre que `Normal`/`PassThrough` ; sinon ses enfants sont composés
directement sur le fond parent. Chaque calque applique : préparation source → effets →
transformation → masque → opacité → mode de fusion, dans l'ordre exact du compositeur CPU.

```
assets CPU (styles, texte, vecteurs) ─┐
tuiles source ── conversion linéaire ──┤
masques ───────────────────────────────┴─► cache de textures GPU
                                              │
pour chaque nœud (bas → haut) :
  [source]
    ├─(pile d'effets active)→ passes d'effets (ping-pong + halo, coordonnées document)
    ├─(transformation/view)→ échantillonnage bilinéaire linéaire prémultiplié
    ├─(masque)→ multiplication couverture
    ├─(opacité)→ multiplication
    └─(mode de fusion)→ blend W3C/PDF (shader ou matériel équivalent) sur la cible
  [groupe isolé] → cible intermédiaire puis application opacité/masque/mode au parent
  [calque de réglage] → copie du tampon inférieur de la portée + opérateur → mélange
  [groupe traversant] → composition directe des enfants sur le fond parent
passe finale : vue document (crop/redressement) + fenêtre viewport → encode sRGB → présentation
```

### 3.2 Passes détaillées

| # | Passe | Entrées | Sortie | Conditions / notes |
|---|---|---|---|---|
| P0 | Préparation assets & upload | tuiles `Arc<Tile>`, assets CPU, masques, tables | cache textures GPU | uniquement tuiles visibles/sales ; conversion CPU identique au cœur |
| P1 | Effets de calque (prépass) | contenu stylé du calque | grille/étendue préparée `Rgba16Float` | ordre de la pile `EffectInstance`, une cible ping-pong par passe ; halo = `effect_halo` (ou étendue calque pour remappages globaux `tile`/`kaleidoscope`/`offset`) ; identité exacte si pile vide/désactivée ; `displace` sans carte = identité ; opérateur hors allowlist → frame CPU |
| P2 | Transformation | sortie P0/P1, matrice `Affine` cumulée (vue document × transformations parents × calque) | cible calque/groupe | bilinéaire en linéaire prémultiplié ; chemin exact identité/translation entière ; inverser la matrice comme le CPU ; masques transformés de la même façon |
| P3 | Masque / opacité | couleur prémultipliée, texture `R8Unorm` | cible | `couleur *= couverture * opacité` ; alpha nul reste nul |
| P4 | Fusion | source, backdrop | cible parente | 27 modes `pixelity_core::blend::BlendMode` ; `PassThrough` réservé aux groupes ; groupes isolés selon règle §3.1 |
| P5 | Calque de réglage | tampon accumulé de la portée (`base`), opérateur résolu non neutre, masque | nouveau tampon | copie ping-pong ; facteur = opacité × couverture du masque ; `Normal`/`PassThrough` : `base + (ajusté − base) × facteur`, alpha d'origine conservé sauf opérateur qui modifie l'alpha ; autres modes : blend sur couleurs droites linéaires puis prémultiplication et mélange au même facteur ; pixels alpha=0 strictement transparents ; `preview_bypass` désactive le nœud ; opérateur hors allowlist → frame CPU |
| P6 | Groupes | sortie des enfants | cible groupe/parent | cible isolée si opacité/masque/mode ≠ Normal/PassThrough ; sinon composition directe (source-over associatif) |
| P7 | Vue viewport | composite document, `DocModel.view`, `ViewportRequestDto` | cible écran | fenêtre `x,y,width,height` document → `out_width×out_height` ; contrat d'échantillonnage partagé (§2.3) ; hors document = damier géré par Flutter (hors texture) |
| P8 | Encodage / présentation | cible écran linéaire | swapchain `*8UnormSrgb` ou cible de test | OETF/tables du cœur ; `present()` Fifo/vsync ; aucun readback CPU en production |

### 3.3 Effets et réglages — périmètre et dépendances

- Les opérateurs GPU sont activés **un par un** après test de parité. L'allowlist couvre a
  minima les 27 modes de fusion, les groupes/masques/transformations, les réglages
  ponctuels M5 et les effets/M8 compatibles avec une implémentation par fragment. Les
  opérateurs spatiaux (flous, clarté, netteté, débruitage, débanding, super-résolution,
  distorsions) nécessitent un halo correct.
- **Contrat halo CPU** : `core/pixelity-core/src/render.rs` branche `AdjustmentOp::tile_halo()`
  et `apply_buffer_at(origin)` ; le prépass d'effets est tuilé avec `effect_halo`. Les tests
  multi-tuiles (`m8_adjustment_halo.rs`, `m8_effects.rs`) valident cette référence CPU.
- Les effets à algorithme itératif/global (ex. `bokeh`, `oil`, remappages) peuvent rester
  hors allowlist M9 et provoquer un repli CPU ; le choix est piloté par les mesures et la
  parité, pas par une obligation de couverture GPU complète.
- Les opérations de **retouche** (pinceau, clone, réparation, warp…) restent CPU : elles
  mutent les tuiles du document. Le viewport GPU affiche les tuiles mises à jour après
  téléversement des tuiles sales ; aucune logique de retouche n'est dupliquée en shader.

---

## 4. Synchronisation, caches et mémoire

### 4.1 Worker et protocole de frame

- Un **worker viewport** possède le device/queue `wgpu` (ou le renderer CPU en repli) et
  tourne hors du thread de l'acteur. L'acteur de session reste seul propriétaire de l'état
  documentaire et publie un instantané immuable :
  `ViewportSnapshot { revision, generation, DocModel (partagé Arc), contrôle/allowlist }`.
- Canal **latest-wins** : au plus une requête en attente ; une nouvelle demande remplace la
  précédente (même politique que `canvas_view.dart` qui ne garde qu'une frame en vol et
  coalesce). Fréquence cible de présentation : 60 Hz (vsync), sans bloquer les commandes
  d'édition.
- Chaque rendu est étiqueté `revision` + `generation` ; un résultat dont la révision est
  inférieure à la dernière présentée est abandonné. Un changement de document invalide les
  caches et la frame précédente.
- **Aucun `device.poll(Wait)`** dans le chemin interactif ; `MapMode::Async`/callback ou
  readback différé réservé aux tests/benchmarks. Le cycle de vie (création device/surface)
  est sérialisé sur le worker.

### 4.2 Clés et caches

| Cache | Clé | Contenu | Invalidation | Budget |
|---|---|---|---|---|
| Tuiles source | `(NodeId, TileId, profil, révision/contenu Arc)` | tuile `Rgba16Float` linéaire prémultipliée (+ bordure atlas) | dirty-rect / changement de contenu / profil / fermeture | LRU, défaut global 256 Mio GPU |
| Assets calque | identique à `AssetKey` CPU : type (raster/vector/text), données, styles, pile d'effets, contrôles `effect:<id>` filtrés | texture d'étendue/atlas préparée (styles + texte/vecteurs) | changement de clé / révision | LRU, compris dans le budget |
| Masques | `(NodeId, TileId, révision)` | `R8Unorm` | dirty-rect / masque modifié | LRU |
| Intermédiaires de frame | taille viewport/cible, nœud | cibles ping-pong `Rgba16Float` | fin de frame, réutilisation par pool | pool borné (≤ 2–3 cibles par taille) |
| Tables/LUT | profil + version | textures 1D/3D | changement de profil | petit, non évincé hors fermeture |
| Cibles de présentation | swapchain | textures surface | resize/surface recréée | géré par `wgpu` |

- Budget GPU par défaut **256 Mio** (aligné sur le cache CPU `DEFAULT_CACHE_BUDGET`),
  configurable et suivi dans le budget mémoire global du document (≤ 1,5 Go pour 24 MP / 8
  calques). Éviction LRU **avant** allocation ; en cas d'échec d'allocation ou de pression,
  purge puis repli CPU de la frame.
- Les clés réutilisent les mêmes règles que `CpuRenderer` (`AssetKey`, contrôles d'effets
  filtrés par instance) pour qu'un contrôle d'outil sans rapport n'invalide pas les assets.
- Les ressources d'un document fermé, d'un undo/redo ou d'une révision ancienne sont
  libérées par clé ; les `Drop`/destructeurs de `wgpu` libèrent les textures sans `unsafe`
  dans notre code.

### 4.3 Téléversements et dirty-rect

- Les tuiles sont converties en linéaire prémultiplié côté CPU (tables du cœur), puis
  copiées via staging/`queue.write_texture`. Le coût de conversion est intégré au worker et
  mesuré ; les tuiles inchangées restent en cache.
- Seules les tuiles **visibles** dans le viewport courant (avec marge de filtre/halo) sont
  téléversées en priorité ; les tuiles hors écran ne sont pas chargées.
- En mode zéro-copie, le dirty-rect pilote l'invalidation des caches et le scissor des
  passes ; il ne produit pas de transfert partiel vers Dart (contrairement au repli CPU qui
  conserve `FrameDto.region`).
- Pendant un trait de pinceau : la session met à jour les tuiles du document (CPU), marque
  les tuiles sales, et le worker GPU ne re-téléverse que celles-ci à 60 Hz ; le surcoût
  d'upload est mesuré séparément du temps de rendu GPU.

### 4.4 Cycle de vie de la surface (Android)

```
Kotlin (ZeroCopyTexturePlugin)         Rust (FFI → worker GPU)
─────────────────────────────          ────────────────────────
SurfaceProducer + Surface ──► JNI      android_surface.rs : ANativeWindow*
nativeRegisterSurface ──────►          handle raw-window-handle sûr
attach_viewport_surface ────►          create/configure wgpu::Surface
resize / surfaceChanged ────►          resize_viewport_surface + reconfigure
presentViewport ────────────►          acquire/submit/present (Fifo/vsync)
surfaceDestroyed ───────────►          détache wgpu::Surface, ignore génération périmée
release / détachement moteur ─►        nativeUnregisterSurface, libère le producteur
```

- La taille de surface est en **pixels physiques** ; Dart/Flutter fournit la taille logique
  et le `devicePixelRatio` ; aucun étirement implicite de pixels.
- Les événements sont strictement ordonnés par surface et génération ; le worker ne conserve
  aucune référence de surface après destruction.
- `SurfaceLost`/`Outdated` : reconfiguration au prochain rendu, sans recréer le device ni
  perdre le document. Sur Android strict, une erreur GPU ou de surface est remontée en
  `PixelityError` typée et affichée par l'écran bloquant ; aucun repli CPU/readback
  silencieux.
- Le passage en arrière-plan/veille suit les callbacks `SurfaceProducer` ; le retour recrée
  la surface et la réattache avec la génération suivante.
- Aucune permission Android nouvelle n'est requise.

---

## 5. Sélection runtime et repli CPU

### 5.1 Politique et probe

Politique de session : `PIXELITY_RENDERER=auto|cpu|gpu` (défaut `auto`) et
`PIXELITY_DISABLE_GPU` sur hôte. `RendererConfig` combine la feature compilée (`gpu` active
par défaut), la plateforme et la préférence ; la sélection est résolue à la création de
session.

1. **Probe** : `GpuRenderer::new()` énumère les adaptateurs `wgpu` (Android : Vulkan
   prioritaire, puis GLES ; hôte : backend disponible), vérifie les capacités minimales
   (`Rgba16Float` rendable/filtrable, `max_texture_size`, format de surface et modes de
   présentation) et crée le device/queue.
2. **Sélection** : si le probe réussit, le worker GPU rend le viewport ; sinon, sur hôte, le
   chemin CPU (`requestViewport` → `FrameDto` → Dart) prend le relais avec un diagnostic
   `fallback_active=true`. Sur Android, le démarrage strict refuse la session et affiche un
   écran bloquant.
3. **Couverture** : les opérateurs non couverts sur GPU (profils non sRGB, réglages spatiaux,
   masque racine) forcent un repli CPU par frame sur hôte ; sur Android strict, ils remontent
   une erreur typée avec bouton Réessayer, sans repli readback.

### 5.2 Matrice de repli

| Situation | Hôte / desktop | Android strict |
|---|---|---|
| Pas d'adaptateur / features manquantes / probe en échec | CPU pour la session, diagnostic `fallback_reason` | écran bloquant « Démarrage impossible » |
| Feature `gpu` absente ou plateforme non supportée | CPU, diagnostic `gpu_feature_disabled` / `gpu_platform_unsupported` | refusé par `evaluateStrictGpuReadiness` |
| Surface non attachée / `surface_not_attached` | `ViewportPresentDto { presented:false }` → `requestViewport` | erreur typée / erreur de canevas `_DirectViewportError` |
| Opérateur ou profil non couvert | frame entière rendue par CPU | erreur typée, bouton Réessayer |
| `SurfaceLost` / `Outdated` / timeout d'acquisition | reconfigurer / réessayer | reconfiguration ou erreur de présentation |
| `OutOfMemory` GPU | purger caches, retenter une fois, sinon repli CPU | erreur typée, réessayer |
| `DeviceLost` | recréation tentée une fois, sinon repli CPU définitif | erreur typée, réessayer |
| Erreur de validation / pipeline | désactiver GPU pour la session, journaliser | erreur typée / écran bloquant |

En mode CPU hôte, les contrats existants (frame partielle `region`, debounce 90 ms, plafonds
2048/1024/512 px, `premultiplyRgba`) restent inchangés.

---

## 6. Contrat FFI / Dart (0.7.0)

Le contrat **0.7.0** expose, en plus des méthodes M4–M7 :

| Direction | Élément | Rôle |
|---|---|---|
| Kotlin → Rust (JNI) | `nativeRegisterSurface` / `nativeResizeSurface` / `nativeUnregisterSurface` | enregistre/met à jour/libère la `Surface` Android auprès de `android_surface.rs` |
| Dart → Rust | `attachViewportSurface(surfaceId, width, height) -> bool` | attache la surface native au viewport GPU |
| Dart → Rust | `resizeViewportSurface(width, height) -> bool` | reconfigure la surface (rotation/resize) |
| Dart → Rust | `detachViewportSurface() -> ()` | libère la surface, arrête les présentations |
| Dart → Rust | `presentViewport(ViewportRequestDto) -> ViewportPresentDto` | compose et présente directement sans pixels ; renvoie `{ presented, width, height, revision, generation, fallbackReason? }` |
| Dart → Rust (sync) | `rendererDiagnostics() -> RendererDiagnosticsDto` | backend actif, préférence, repli, adaptateur, capacités |
| Existant conservé | `requestViewport(ViewportRequestDto) -> FrameDto` | hôte/tests et repli CPU hôte |
| Existant conservé | snapshot, événements, export | inchangés (snapshot enrichi de `renderer`) |

Côté Dart, `FfiSession` expose l'état de viewport ; `CanvasPane` crée la surface via
`PlatformZeroCopySurface`, affiche `Texture(textureId)` en mode direct et n'utilise
`requestViewport`/`ui.Image` que hors mode strict (hôte, tests, `MockSession`). `MockSession`
reste CPU explicite.

---

## 7. Transport Android : options et choix

| Option | Fonctionnement | Avantages | Limites | Statut M9 |
|---|---|---|---|---|
| `TextureRegistry` + `SurfaceProducer`/`SurfaceTexture` → `Surface` → `wgpu::Surface` | Kotlin fournit une `Surface` native, Rust rend/présente dans la swapchain | zéro-copie Rust→Flutter ; Flutter gère le compositeur et le cycle de vie ; compatible Vulkan/GLES via `wgpu` | dépend de la capacité de créer une surface depuis un handle de fenêtre avec API sûre ; swapchain = copie interne GPU minime | **implémenté** |
| `ImageReader` + `AHardwareBuffer` (piloté Kotlin) | Kotlin crée un `ImageReader`, Flutter consomme des images ; Rust rendrait dans la surface/fenêtre associée | contrôle du nombre de buffers et de la cadence | exposition directe des buffers à Rust = interop mémoire externe ou copie CPU ; complexité de synchronisation | non retenu (Flutter `SurfaceProducer` peut s'en servir en interne) |
| Vulkan externe (`VK_ANDROID_external_memory_android_hardware_buffer`) | Rust rend hors écran dans une texture importée/exportée AHardwareBuffer, partagée avec Flutter/GLES | évite la swapchain, contrôle mémoire fin | `wgpu::hal`/handles externes = `unsafe` dans notre code ; support pilote/API hétérogène ; tests lourds | reporté M10, ADR sécurité requis |
| `AHardwareBuffer` + GLES (`EGLImageKHR`, `GL_TEXTURE_EXTERNAL_OES`) | Partage de textures via EGL entre rendu et compositeur | mature sur appareils anciens | interop GL/EGL native = `unsafe`/JNI ; coexistence avec `wgpu` Vulkan | reporté M10 |
| Repli `FrameDto` → `ui.Image` | copie Rust→Dart→Flutter actuelle | fonctionne partout, aucune dépendance | copie et conversion par frame | **repli hôte/tests** |

**Règle de sécurité appliquée** : Kotlin manipule les objets Android (`TextureRegistry`,
`SurfaceProducer`, `Surface`) ; `android_surface.rs` convertit la `Surface` en
`ANativeWindow*` et expose un handle `raw-window-handle` sûr ; `pixelity-render-gpu` crée la
`wgpu::Surface` via ses API sûres. Le workspace conserve `unsafe_code = "forbid"` partout
sauf l'exception ciblée et documentée par l'ADR-0035 dans `android_surface.rs` (compilé
uniquement sur Android) ; le test d'architecture, `cargo clippy` et `cargo deny` vérifient
cette frontière.

---

## 8. Tests de parité ΔE00 ≤ 1

### 8.1 Harnais

- **Référence** : rendu CPU déterministe (`compose_document` à l'échelle 1:1 pour la
  composition ; `CpuRenderer::render_viewport` pour le viewport, même contrat
  d'échantillonnage que le GPU).
- **Candidat** : `pixelity-render-gpu` en cible hors écran (mêmes `DocModel`, mêmes contrôles,
  même requête) lu en RGBA8 sRGB **droit** après encodage final.
- **Métrique** : `pixelity_core::metrics::compare(reference, candidate)` (SSIM, ΔE00 moyen/p95/
  max, PSNR) sur pixels RGBA8 de mêmes dimensions. Aucune métrique n'est réimplémentée côté
  test.
- **Corpus** : 20 documents (12 synthétiques + 8 photos libres lorsqu'elles sont disponibles ;
  à défaut, corpus synthétiques versionnés et reproductibles, avec mention explicite de
  couverture) ; tailles petites/moyennes et 12 MP / multi-tuiles, profils sRGB/P3/Adobe.

### 8.2 Matrice d'opérateurs à couvrir

| Famille | Cas | Seuil principal |
|---|---|---|
| Géométrie, transformations, recadrage | identité, translation entière/fractionnaire, échelle, rotation, miroir, bord de document | pixel-exact ou tolérance géométrique documentée ; ΔE00 max contrôlé |
| Masques, groupes, opacités | masque dur/doux, groupe isolé/traversant, imbrication, alpha=0 | ΔE00 moyen ≤ 1,0 ; max ≤ 3,0 ; alpha vérifié |
| Modes de fusion (27) | mires colorées + alpha partiel + transparence | ΔE00 moyen ≤ 1,0 ; max ≤ 3,0 |
| Profils couleur | sRGB, Display P3, Adobe RGB, écrêtage hors gamut | ΔE00 moyen ≤ 1,0 ; max ≤ 3,0 |
| Réglages M5 (18) | chaque opérateur, masque/opacité, `preview_bypass`, spatial avec halo | SSIM ≥ 0,995, ΔE00 moyen ≤ 1,0, max ≤ 3,0 |
| Effets M8 (31) | par effet actif, pile ordonnée, désactivation, halo/multi-tuiles | SSIM ≥ 0,990, ΔE00 moyen ≤ 1,5, max ≤ 4,0 ; retirer de l'allowlist/du chemin GPU si non tenu |
| Texte/vecteurs/styles | assets CPU réutilisés, transformations, masques | contrôles géométriques + ΔE00 seuils |
| Viewport | pan/zoom, 1:1, sous-échantillonnage, hors document, DPR fractionnaire | même contrat d'échantillonnage des deux côtés ; ΔE00 moyen ≤ 1,0 |
| Stabilité | deux rendus successifs, révisions, undo/redo, resize | pas de fuite/état résiduel ; différence nulle à entrées égales |

### 8.3 Politique de porte

- Un test de parité **vert** est la condition d'entrée d'un opérateur dans l'allowlist
  runtime. En cas d'échec, l'opérateur est retiré de l'allowlist et la frame repasse en CPU ;
  l'échec est un ticket avec recette minimale et métriques.
- En CI sans adaptateur GPU, les tests de parité sont **ignorés explicitement** (statut
  `ignored`/skip journalisé, pas un faux vert) ; la porte de fusion exige leur exécution sur
  la machine de référence et, avant clôture M9, sur tablette Android cible.
- Les tests utilisent des shaders embarqués et des entrées versionnées : aucun réseau, aucun
  asset externe non versionné, aucun résultat dépendant de l'horloge ou d'un RNG global.

---

## 9. Performance et instrumentation

Cibles canoniques : [`docs/PERFORMANCE.md`](PERFORMANCE.md) (Android API 31+, tablette 2023+).

| Scénario | Cible | Mesure M9 |
|---|---|---|
| Pan/zoom 12 MP | 60 fps, ≤ 8 ms côté Rust | temps worker GPU/encode/submit + temps frame Perfetto/`gfxinfo` ; compare CPU vs GPU |
| Trait de pinceau 2048² | 60 fps, input-to-photon ≤ 50 ms | latence bout-en-bout appareil ; upload tuiles sales vs temps de composition |
| Slider réglage (preview écran) | ≥ 30 fps (≤ 33,3 ms) | temps frame GPU et cadence de présentation |
| Mémoire document 24 MP / 8 calques | ≤ 1,5 Go | RSS + mémoire GPU allouée/caches, LRU vérifié |
| APK arm64 | ≤ 45 Mo | taille APK release après ajout `wgpu`/`bytemuck` |
| Stabilité | 0 crash sur 8 h | session instrumentée multi-scénarios, cycle vie surface/arrière-plan/rotation |

Compteurs de diagnostic exposés (sans pixels) : mode actif (CPU/GPU), backend/adaptateur,
préférence, tentative GPU, repli et raison, capacités. Les benchmarks hôte sont dans
`docs/benchmarks/` (`M9-performance.md`, `M9-gpu-drag.md`) et les mesures Fold 8 dans
`docs/benchmarks/FOLD8.md` ; aucune mesure n'est revendiquée sans exécution réelle.

---

## 10. Sécurité et hygiène

- `unsafe_code = "forbid"` dans les lints du workspace ; `#![forbid(unsafe_code)]` dans tous
  les crates sauf l'exception ciblée `core/pixelity-ffi/src/android_surface.rs` (compilé
  uniquement sur Android, ADR-0035) ; aucun `unsafe` dans `pixelity-render-gpu`,
  `pixelity-app`, `pixelity-render-cpu`, `pixelity-core` ni le reste de `pixelity-ffi` ; test
  d'architecture + `cargo clippy -- -D warnings` + `cargo deny` en CI.
- Aucun appel direct JNI/NDK/Vulkan/GLES hors de `android_surface.rs` ; la surface native
  passe par ce module borné et `pixelity-render-gpu` reste sûr.
- Shaders WGSL embarqués à la compilation, pas de chargement dynamique, pas de réseau, pas
  d'évaluation de code ; `wgpu` valide pipelines et bind groups.
- Bornes de ressources vérifiées avant allocation (dimensions document/viewport, budget de
  caches, nombre de cibles intermédiaires) ; OOM GPU → purge/repli, jamais de panique ni
  d'abandon du processus (profil `panic = "unwind"` conservé pour FRB).
- Cycle de vie de surface : aucune référence après `surfaceDestroyed` ; événements générés
  par génération ; pas de `unsafe` pour « contourner » le borrow checker.
- Aucune donnée utilisateur envoyée hors appareil ; pas de log de pixels ; diagnostics
  limités à des compteurs et identifiants de révision/erreur.
- Licences des dépendances (`wgpu`, `bytemuck`, `ndk`, `raw-window-handle`…) compatibles et
  vérifiées par `cargo deny` ; impact APK mesuré.

---

## 11. Limites M9 / M10 et état d'implémentation

### Limites M9

- GPU limité au **viewport** ; export/goldens/histogrammes/retouche/ML restent CPU.
- Couverture GPU partielle : profils non sRGB, réglages spatiaux et masque racine forcent un
  repli CPU par frame sur hôte ou une erreur typée sur Android ; la parité ΔE00 stricte sur
  20 documents reste à clôturer.
- Zéro-copie Android via `TextureRegistry`/`SurfaceProducer`/`Surface` et `wgpu::Surface`
  uniquement ; pas d'interopérabilité externe Vulkan/AHardwareBuffer/GLES directe.
- Pas de compute obligatoire, pas de rendu GPU multi-documents, pas de macOS (M10).
- Mesures Android restantes : cold start applicatif, taille APK arm64, scénario 24 MP /
  8 calques, input-to-photon Perfetto et stabilité 8 h.

### M10

- Réutilisation de `pixelity-render-gpu` avec backend Metal, intégration fenêtre Flutter macOS,
  multi-documents, menus/raccourcis/presse-papiers.
- Étude de l'interopérabilité mémoire externe (Vulkan externe/AHardwareBuffer/GLES) seulement
  si les mesures M9 le justifient, avec ADR sécurité dédié.

### Éléments livrés

1. Moteur `wgpu` (`pixelity-render-gpu`) : device/probe, formats linéaires prémultipliés,
   passes calques/masques/groupes/réglages/effets, surface Android.
2. Intégration FFI `0.7.0` : sélection runtime, diagnostic, `requestViewport` optimisé
   (prémultiplié, patchs), `presentViewport` et surface directe.
3. Zéro-copie strict Android : plugin Kotlin `SurfaceProducer`, pont JNI/NDK confiné,
   `CanvasPane` direct sans readback, écran bloquant de démarrage, validation Fold 8.
4. Optimisations de fluidité : canevas résident tuilé/mipmappé, composition directe avec
   checkpoints, caches fond/suffixe, transport patch et coalescing latest-wins.
5. Mesures et outillage : campagne hôte M9, benchmark GPU drag, Fold 8, portes
   `m9_gate.py`/`gpu_drag_gate.py`.
