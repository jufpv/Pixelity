# Spécification technique — backend GPU `wgpu` et zéro-copie Android

- **Statut** : spécification M9 (compagnon d'ADR-0034), aucune implémentation n'est encore
  livrée à la date du 2026-12-16.
- **Décision de rattachement** :
  [`ADR-0034`](adr/0034-rendu-gpu-wgpu-et-zero-copie-android.md) — option B retenue.
- **Rapport de jalon** : [`M9.md`](M9.md).
- **Invariant directeur** : CPU déterministe = vérité (`pixelity-core` /
  `pixelity-render-cpu`) ; GPU = **viewport interactif uniquement**. Export, `.imgn`,
  histogramme, vignettes et goldens ne passent jamais par le GPU.

Ce document décrit le contrat technique du crate `pixelity-render-gpu`, le pipeline de passes,
les formats de textures, la synchronisation et les caches, la sélection runtime/le repli CPU,
le transport zéro-copie Android et le protocole de validation de parité. Il ne modifie aucun
code ; les noms de types/méthodes proposés sont des cibles d'implémentation à figer lors du
lot M9 correspondant.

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
│ contrat 0.7.0 → 0.8.0 (proposé) : requestViewport (repli CPU),    │
│ attachGpuSurface / resizeGpuViewport / detachGpuSurface + events   │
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
  pont et les transmet au port viewport sans règle métier.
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
  1:1 reste exact (aucun golden M3/M4/M5 modifié). Le rééchantillonnage actuel au plus proche
  voisin du CPU est remplacé, lors du lot viewport, par le contrat bilinéaire + mipmaps
  validé ensemble sur le corpus, ou conservé à l'identique sur les deux chemins si le lot
  n'est pas encore fait.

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
- **Prérequis CPU M8** : `core/pixelity-core/src/render.rs` doit brancher le contrat
  `AdjustmentOp::tile_halo()` + `apply_buffer_at(origin)` (limite documentée dans
  `docs/M8.md` §4.1) avant de valider la parité des réglages spatiaux multi-tuiles. Sans
  cela, la référence CPU a des coutures et le test de parité GPU échouerait ou masquerait un
  défaut.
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
Kotlin (TextureRegistry)                Rust (FFI → worker GPU)
────────────────────────                ────────────────────────
createSurfaceProducer/ST  ──► id text. attachGpuSurface(textureId, gen)
Surface available         ──►           create wgpu::Surface (safe)
surfaceChanged(w,h,gen)   ──►           configure(w,h, DP)
render loop / présent     ◄─►           acquire/submit/present (Fifo)
surfaceDestroyed(gen)     ──►           drop surface, ignore gen périmée
texture released / app bg ──►           détachement propre, arrêt présentations
```

- La taille de surface est en **pixels physiques** ; Dart/Flutter fournit la taille logique
  et le `devicePixelRatio` ; aucun étirement implicite de pixels.
- Les événements sont strictement ordonnés par `(textureId, génération)` ; un événement
  d'ancienne génération est ignoré. Le worker ne conserve aucune référence de surface après
  `destroy`.
- `SurfaceLost`/`Outdated` : reconfiguration au prochain rendu, sans recréer device ni
  perdre le document. `DeviceLost` : une recréation de device/surface est tentée ; en cas
  d'échec, bascule définitive en mode CPU et émission d'un événement de mode.
- Le passage en arrière-plan/veille libère ou suspend la présentation ; le retour recrée la
  surface avec la génération suivante.
- Aucune permission Android nouvelle n'est requise.

---

## 5. Sélection runtime et repli CPU

### 5.1 Politique et probe

Politique de session : `ViewportPolicy { Auto, CpuOnly, GpuOnlyDiag }` (`Auto` par défaut,
`CpuOnly` pour tests/dépannage/arrêt d'urgence). En `Auto` :

1. **Probe** au premier attachement/rendu : énumération des adaptateurs `wgpu` (Android :
   Vulkan prioritaire, puis GLES ; macOS M10 : Metal ; hôte de dev : backend disponible),
   vérification des capacités minimales :
   - `Rgba16Float` rendable en attachment et filtrable (ou repli shader documenté si non
     filtrable — non retenu M9 : adaptateur inapte) ;
   - `max_texture_size ≥ 4096`, limites de taille d'attachement/échantillons suffisantes ;
   - support du format de surface (`Bgra8UnormSrgb`/`Rgba8UnormSrgb`) et modes de
     présentation (Fifo au minimum) ;
   - allocation d'un device/queue et compilation des pipelines WGSL de base réussie.
2. **Allowlist** : vérifie que tous les opérateurs nécessaires à la frame sont couverts par
   l'allowlist GPU validée (mêmes données que les tests de parité). Sinon → frame CPU.
3. **Sélection** : si probe + allowlist OK, le worker GPU rend et présente ; sinon le
   chemin CPU existant (`requestViewport` → `FrameDto` → Dart) est utilisé sans changement
   de contrat.

### 5.2 Matrice de repli

| Situation | Action | Conséquence |
|---|---|---|
| Pas d'adaptateur / features manquantes / probe en échec | mode CPU pour la session | viewport via `FrameDto`, aucune erreur visible |
| Surface non attachée (avant `surfaceCreated`, après `surfaceDestroyed`) | pas de rendu GPU, attente de surface valide | événement d'état ; le canevas garde la dernière frame CPU/GPU ou un état vide géré par Dart |
| Opérateur hors allowlist / profil non couvert | rendu de la **frame entière** par CPU | pas de mélange GPU/CPU dans une frame ; bascule au niveau frame/document |
| `SurfaceLost` / `Outdated` / timeout d'acquisition | reconfigurer / réessayer à la frame suivante | transitoire, pas de repli définitif |
| `OutOfMemory` GPU | purger caches, retenter une fois, sinon repli CPU | pas de crash, state documentaire intact |
| `DeviceLost` | tenter recréation device/surface une fois, sinon repli CPU définitif | bascule propre, événement de mode |
| Erreur de validation / pipeline | désactiver le GPU pour la session, journaliser | les tests CI attrapent avant livraison ; aucun crash utilisateur |
| `GpuOnlyDiag` demandé (diagnostic/tests) | pas de repli silencieux | l'échec est remonté explicitement pour les tests |

En mode CPU, les optimisations et contrats existants (frame partielle `region`, debounce
90 ms, plafonds 2048/1024 px, `premultiplyRgba`) restent exactement ceux d'aujourd'hui.

---

## 6. Contrat FFI / Dart (proposition 0.8.0)

Le contrat 0.7.0 et ses méthodes existantes ne changent pas. Ajouts proposés, sans pixels
dans la charge utile du mode GPU :

| Direction | Élément | Rôle |
|---|---|---|
| Kotlin → Rust (via FRB/handle) | `attach_gpu_surface(texture_id, generation, width_px, height_px)` | attache une surface à la session ; déclenche probe/config |
| Kotlin → Rust | `resize_gpu_surface(texture_id, generation, width_px, height_px)` | met à jour la configuration (pixels physiques) |
| Kotlin → Rust | `detach_gpu_surface(texture_id, generation)` | libère la surface, arrête les présentations |
| Rust → Dart | `GpuViewportStateDto { mode, texture_id?, width, height, revision, error? }` | état de mode (cpu/gpu), prêt, repli, diagnostic |
| Dart → Rust | `setViewportPolicy(policy)` (optionnel/diagnostic) | `auto`/`cpu` |
| Existant conservé | `request_viewport(ViewportRequestDto) → FrameDto` | repli CPU inchangé ; utilisé si mode CPU |
| Existant conservé | événements de session, snapshot, export… | inchangés |

Côté Dart, `FfiSession` expose l'état de viewport ; `CanvasView` affiche la texture
(`Texture(textureId)` dans la même géométrie que le canevas) quand le mode GPU est prêt, et
retombe sur le rendu `ui.Image` actuel sinon. Les gestes (pan/zoom, pinceau, sélection)
continuent d'émettre les mêmes commandes/requêtes de viewport ; le hit-testing reste délégué
au cœur. `MockSession` n'implémente pas le mode GPU et garde son comportement actuel.

---

## 7. Transport Android : options et choix

| Option | Fonctionnement | Avantages | Limites | Statut M9 |
|---|---|---|---|---|
| `TextureRegistry` + `SurfaceProducer`/`SurfaceTexture` → `Surface` → `wgpu::Surface` | Kotlin fournit une `Surface` native, Rust rend/présente dans la swapchain | zéro-copie Rust→Flutter ; Flutter gère le compositeur et le cycle de vie ; compatible Vulkan/GLES via `wgpu` | dépend de la capacité de créer une surface depuis un handle de fenêtre avec API sûre ; swapchain = copie interne GPU minime | **retenu** |
| `ImageReader` + `AHardwareBuffer` (piloté Kotlin) | Kotlin crée un `ImageReader`, Flutter consomme des images ; Rust rendrait dans la surface/fenêtre associée | contrôle du nombre de buffers et de la cadence | exposition directe des buffers à Rust = interop mémoire externe ou copie CPU ; complexité de synchronisation | non retenu (Flutter `SurfaceProducer` peut s'en servir en interne) |
| Vulkan externe (`VK_ANDROID_external_memory_android_hardware_buffer`) | Rust rend hors écran dans une texture importée/exportée AHardwareBuffer, partagée avec Flutter/GLES | évite la swapchain, contrôle mémoire fin | `wgpu::hal`/handles externes = `unsafe` dans notre code ; support pilote/API hétérogène ; tests lourds | reporté M10, ADR sécurité requis |
| `AHardwareBuffer` + GLES (`EGLImageKHR`, `GL_TEXTURE_EXTERNAL_OES`) | Partage de textures via EGL entre rendu et compositeur | mature sur appareils anciens | interop GL/EGL native = `unsafe`/JNI ; coexistence avec `wgpu` Vulkan | reporté M10 |
| Repli `FrameDto` → `ui.Image` | copie Rust→Dart→Flutter actuelle | fonctionne partout, aucune dépendance | copie et conversion par frame | **repli garanti** |

**Règle de sécurité appliquée au chemin retenu** : Kotlin manipule les objets Android
(`TextureRegistry`, `SurfaceProducer`, `SurfaceTexture`, `Surface`) ; Rust ne reçoit qu'un
handle de fenêtre/surface par une API sûre d'une dépendance auditée et crée la
`wgpu::Surface` via les API sûres de `wgpu`. Aucun `unsafe` n'est autorisé dans les crates du
workspace. Si la récupération du handle natif nécessite un `unsafe` dans notre code, le lot
zéro-copie ne fusionne pas en l'état : le repli `FrameDto` reste livré et un ADR dédié doit
trancher (par exemple exception étroite auditée ou absence d'alternative). Le test
d'architecture et `cargo deny`/`clippy` verrouillent `unsafe_code = "forbid"`.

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
- **Corpus** : les 20 documents de `docs/PLAN.md` §7.1 (12 synthétiques + 8 photos libres
  lorsqu'elles sont disponibles ; à défaut, corpus synthétiques versionnés et
  reproductibles, avec mention explicite de couverture) ; tailles petites/moyennes et
  12 MP / multi-tuiles (au moins les scénarios seuils), profils sRGB/P3/Adobe.

### 8.2 Matrice d'opérateurs à couvrir

| Famille | Cas | Seuil principal |
|---|---|---|
| Géométrie, transformations, recadrage | identité, translation entière/fractionnaire, échelle, rotation, miroir, bord de document | pixel-exact ou tolérance géométrique documentée ; ΔE00 max contrôlé |
| Masques, groupes, opacités | masque dur/doux, groupe isolé/traversant, imbrication, alpha=0 | ΔE00 moyen ≤ 1,0 ; max ≤ 3,0 ; alpha vérifié |
| Modes de fusion (27) | mires colorées + alpha partiel + transparence | ΔE00 moyen ≤ 1,0 ; max ≤ 3,0 (seuils par classe PLAN §7.1) |
| Profils couleur | sRGB, Display P3, Adobe RGB, écrêtage hors gamut | ΔE00 moyen ≤ 1,0 ; max ≤ 3,0 |
| Réglages M5 (18) | chaque opérateur, masque/opacité, `preview_bypass`, spatial avec halo | SSIM ≥ 0,995, ΔE00 moyen ≤ 1,0, max ≤ 3,0 |
| Effets M8 (31) | par effet actif, pile ordonnée, désactivation, halo/multi-tuiles | SSIM ≥ 0,990, ΔE00 moyen ≤ 1,5, max ≤ 4,0 (classe effets PLAN §7.1) ; défaut M9 : retirer de l'allowlist si non tenu |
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

Cibles `docs/PLAN.md` §6 (Android API 31+ tablette 2023+) :

| Scénario | Cible | Mesure M9 |
|---|---|---|
| Pan/zoom 12 MP | 60 fps, ≤ 8 ms côté Rust | temps worker GPU/encode/submit + temps frame Perfetto/`gfxinfo` ; compare CPU vs GPU |
| Trait de pinceau 2048² | 60 fps, input-to-photon ≤ 50 ms | latence bout-en-bout appareil ; upload tuiles sales vs temps de composition |
| Slider réglage (preview écran) | ≥ 30 fps (≤ 33,3 ms) | temps frame GPU et cadence de présentation |
| Mémoire document 24 MP / 8 calques | ≤ 1,5 Go | RSS + mémoire GPU allouée/caches, LRU vérifié |
| APK arm64 | ≤ 45 Mo | taille APK release après ajout `wgpu`/`bytemuck` |
| Stabilité | 0 crash sur 8 h | session instrumentée multi-scénarios, cycle vie surface/arrière-plan/rotation |

Compteurs de diagnostic à exposer (sans pixels) : mode actif (CPU/GPU), backend/adaptateur,
révision présentée, durée de rendu/encode/présent, octets de tuiles téléversés, octets de
caches, évictions, repli et raison. Les benchmarks desktop restent dans
`docs/benchmarks/` (M9 à produire) et les mesures appareil sont consignées dans le rapport
M9 ; aucune mesure n'est revendiquée sans exécution réelle.

---

## 10. Sécurité et hygiène

- `#![forbid(unsafe_code)]` dans tous les crates du workspace ; `unsafe_code = "forbid"` dans
  les lints du workspace ; aucun `unsafe` dans `pixelity-render-gpu`, `pixelity-ffi` ni le pont
  Android ; test d'architecture + `cargo clippy -- -D warnings` + `cargo deny` en CI.
- Aucun appel direct JNI/NDK/Vulkan/GLES dans notre code ; surface native uniquement via API
  sûre d'une dépendance auditée, sinon repli CPU (pas d'exception silencieuse).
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

## 11. Limites M9 / M10 et ordre d'implémentation proposé

### Limites M9

- GPU limité au **viewport** ; export/goldens/histogrammes/retouche/ML restent CPU.
- Allowlist initiale partielle : les opérateurs non validés (et profils/effets globaux) font
  un repli CPU par frame.
- Zéro-copie Android via `TextureRegistry`/`Surface` (Vulkan/GLES) uniquement ; pas
  d'interopérabilité externe Vulkan/AHardwareBuffer/GLES directe.
- Pas de compute obligatoire, pas de rendu GPU multi-documents, pas de macOS (M10), pas de
  jeu de fonctionnalités produit supplémentaire.
- Pas de garantie 60 fps sur appareil sans les mesures réelles ; les seuils §6 restent la
  cible de clôture M9.

### M10

- Réutilisation de `pixelity-render-gpu` avec backend Metal, intégration fenêtre Flutter macOS,
  multi-documents, menus/raccourcis/presse-papiers.
- Étude de l'interopérabilité mémoire externe (Vulkan externe/AHardwareBuffer/GLES) seulement
  si les mesures M9 le justifient, avec ADR sécurité dédié.

### Ordre d'implémentation conseillé

1. Port de viewport/politique dans `pixelity-app` + squelette `pixelity-render-gpu` (device
   probe, cible hors écran, encodage sRGB) sans toucher au chemin visible.
2. Harnais de parité headless et allowlist initiale (géométrie, masques, groupes, blends,
   réglages ponctuels) ; corriger le contrat halo CPU M8 si nécessaire.
3. Pipeline complet des passes + caches/tuiles + tests multi-tuiles ; intégration du port
   viewport en mode GPU hors écran (readback de développement) et mesures hôte.
4. Plugin Kotlin `TextureRegistry`/`SurfaceProducer` + protocole FFI 0.8.0 + `Surface wgpu`
   zéro-copie ; cycle de vie, arrière-plan, resize, repli CPU ; tests Flutter avec canal
   mocké.
5. Mesures appareil Android (pan/zoom, trait, slider, mémoire, APK, 8 h), rédaction
   `docs/benchmarks/M9-*`, mise à jour `PARITY.md`/`M9.md` et clôture des portes.
