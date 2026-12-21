# ADR-0034 — Rendu GPU `wgpu` du viewport et chemin zéro-copie Android

- **Statut** : proposé
- **Date** : 2026-12-16
- **Décideurs** : architecture cœur, rendu GPU, plateforme Android, UI Flutter
- **Jalon** : M9 (prépare M10)

## Contexte

`docs/PLAN.md` §5 (M9) demande le **rendu GPU (wgpu/Vulkan) et le chemin zéro-copie** pour la
v1 Android ; M10 réutilisera le même backend `wgpu` avec **Metal** pour macOS. `docs/PLAN.md`
§2 (ADR-0002) et `docs/ARCHITECTURE.md` §7.1 posent déjà l'invariant : le **rendu CPU
déterministe est la vérité** (goldens, export, appareils sans GPU utile) et le **GPU ne sert
qu'au viewport interactif**. `docs/ARCHITECTURE.md` §7.2 place le transport zéro-copie en
« M8 » alors que le PLAN le fixe en M9 ; le présent ADR retient **M9** comme jalon de
livraison et considère la mention M8 comme un libellé anticipé.

État réel du dépôt avant ce lot :

- `core/pixelity-render-gpu` n'est qu'un **squelette** (`ROLE`, `ADAPTER_VERSION = 1`), sans
  dépendance `wgpu` ni implémentation ; aucune passe GPU n'existe.
- `core/pixelity-render-cpu` implémente le port `pixelity_app::ports::Renderer` : composition
  parallèle par tuiles 256², cache LRU, dirty-rect, viewport rééchantillonné au plus proche
  voisin, assets CPU (vecteurs, texte, styles, effets) préparés par révision.
- Le pont FFI (contrat **0.7.0**) expose `requestViewport(ViewportRequestDto) → FrameDto` :
  Rust compose une frame **RGBA8 sRGB non prémultipliée**, copiée par FRB puis convertie en
  prémultipliée côté Dart (`ui/lib/features/editor/frame_pixels.dart`) avant
  `decodeImageFromPixels`. `canvas_view.dart` débounce les demandes (90 ms), plafonne la frame
  à 2048 px (1024 px pendant un trait) et ne demande qu'une frame en vol. **Une copie par
  frame** est donc assumée aujourd'hui.
- Android : `minSdk 24`, `targetSdk 36`, `MainActivity.kt` ne porte que le canal
  `fr.dynatech.pixelity/io` (SAF/partage, ADR-0028). Aucun `TextureRegistry`, `SurfaceTexture`,
  `ImageReader` ni surface native n'est branché ; Flutter n'affiche le canevas que sous forme
  d'`ui.Image` décodée.
- Sécurité : le workspace déclare `unsafe_code = "forbid"` dans `[workspace.lints.rust]` et
  chaque crate porte `#![forbid(unsafe_code)]` (vérifié par CI et par le test d'architecture).
- Budgets (`docs/PLAN.md` §6) : pan/zoom 12 MP **60 fps, ≤ 8 ms côté Rust**, trait de pinceau
  input-to-photon ≤ 50 ms, slider ≥ 30 fps, mémoire document 24 MP / 8 calques ≤ 1,5 Go, APK
  arm64 ≤ 45 Mo (mesure M2 : 20 Mo release arm64).

Contraintes structurantes :

- **pas de seconde vérité** : aucune composition de calques en Dart, aucun export/golden produit
  par le GPU ; le viewport GPU doit converger avec le CPU sous le seuil perceptuel ;
- **parité mesurable** : `docs/ARCHITECTURE.md` §7.1 impose un test CPU vs GPU sur 20 documents
  avec **ΔE00 ≤ 1,0**, sinon l'opérateur fautif est désactivé sur GPU ;
- **repli intégral** : sur appareil sans GPU exploitable, driver défaillant, perte de device ou
  surface indisponible, l'application doit continuer à afficher le viewport par le chemin CPU
  existant, sans crash ni perte de document ;
- **sécurité mémoire** : `#![forbid(unsafe_code)]` reste la règle absolue des crates du
  workspace ; aucun `unsafe`, pointeur brut JNI/NDK ou appel Vulkan/GLES direct n'est introduit
  dans notre code ;
- **budget APK et plateforme** : dépendances `wgpu`/`bytemuck` maîtrisées, licences
  permissives, pas de greffon Flutter tiers imposant une seconde pile graphique ;
- **non-régression UI** : `MockSession`, les tests Flutter sans canal natif et le développement
  macOS sans build Android doivent continuer à fonctionner ; le canevas reste piloté par le
  même contrat de session.

## Options

| Option | Avantages | Inconvénients | Risque |
|---|---|---|---|
| A — Conserver uniquement le chemin CPU et la copie `FrameDto` | zéro dépendance GPU, parité triviale, APK minimal | copie + conversion + décodage à chaque frame, pas de marge pour 60 fps pan/zoom 12 MP sur tablette, ne répond pas à M9 | moyen (budget performance et jalon non tenus) |
| B — Backend `wgpu` dédié au viewport, CPU vérité/export, transport zéro-copie `TextureRegistry` → `Surface` avec repli CPU automatique | rendu par passes accéléré, conforme à ADR-0002, zéro-copie sans peaufinage Dart, même socle `wgpu` pour Metal en M10, repli sûr | travail d'ingénierie des passes et de la parité, poids de `wgpu` dans l'APK, gestion du cycle de vie des surfaces Android | moyen |
| C — GPU comme moteur de vérité (aperçu, export, goldens) | un seul chemin de rendu | casse le déterminisme et les 24 goldens, dépend du driver/backend, export non reproductible hors GPU, viole ADR-0002 | élevé / inacceptable |
| D — Interopérabilité directe Vulkan externe / `AHardwareBuffer` / GLES `EGLImage` écrite en Rust | suppression de la swapchain et de la copie Flutter, contrôle fin de la mémoire | nécessite `unsafe` (import/export de mémoire externe, handles `wgpu::hal`, JNI/NDK), forte fragmentation pilotes API 24–36, effort de test multi-appareils | élevé (et incompatible avec `#![forbid(unsafe_code)]` en M9) |
| E — Greffon Flutter/GPU tiers ou composition en Dart | prototypage rapide | seconde source de vérité, pixels calculés hors cœur, dépendance lourde, divergence aperçu/export | élevé |

## Décision

**Option B.** Le viewport interactif est rendu par un adaptateur `wgpu` dans
`pixelity-render-gpu`, alimenté par les mêmes instantanés immuables de document et la même
description de rendu que le CPU. Le **CPU reste la seule vérité** pour l'état documentaire,
les tests golden, l'export, l'histogramme et les appareils sans GPU. Sur Android, le rendu
GPU est présenté **sans lire les pixels côté CPU** via `TextureRegistry` de Flutter et une
`Surface` native ; le transport `FrameDto` existant reste le **repli** et le chemin des
plateformes non encore branchées. L'interopérabilité Vulkan externe /
`AHardwareBuffer` / GLES directe est **hors périmètre M9** (réévaluée en M10) et aucun
`unsafe` n'est ajouté au workspace.

### 1. Périmètre : viewport GPU vs CPU vérité/export

| Concern | Responsable M9 | Garantie |
|---|---|---|
| État du document, tuiles, historique, réglages, effets, masques, transformations | `pixelity-core` / `pixelity-app` (CPU, déterministe) | seule source de vérité, inchangée |
| Pièces source rasterisées (formes, texte, styles) | `pixelity-render-cpu` (assets par révision, ADR-0029/0030/0031) | réutilisées à l'identique par le GPU, pas de re-rastérisation GPU en M9 |
| Composition du **viewport** (pan/zoom, sliders, gestes, aperçu avant/après) | `pixelity-render-gpu` (`wgpu`), allowlist d'opérateurs validés | parité ΔE00 avec le CPU ; repli CPU sinon |
| Export, `.imgn`, histogramme, vignettes, goldens, tests de référence | `pixelity-render-cpu` / `pixelity-core` | inchangés, bit à bit |
| Rendu viewport si GPU absent/désactivé/en erreur | `pixelity-render-cpu` + `FrameDto` | aucune régression, aucune perte de document |
| Transport Android sans copie | Kotlin (`TextureRegistry`) + `pixelity-ffi` + `wgpu` | zéro lecture CPU de la frame en production |

Le GPU ne reçoit jamais de commandes d'édition : il consomme des instantanés `DocModel`
immuables (tuiles `Arc<Tile>`, contrôles, révision) et produit des images d'écran. Toute
mutation (trait de pinceau, réglage, undo, import) reste appliquée par l'acteur de session ;
le GPU ne fait que présenter la révision courante. Les opérations de retouche/IA restent
CPU en M9 ; le GPU affiche les tuiles mises à jour.

### 2. Format des textures et couleur

- **Espace de travail GPU : linéaire sRGB D65, alpha prémultiplié**, comme `LinRgba` du cœur.
  Les cibles intermédiaires (calques, groupes, effets, réglages, tampon d'accumulation) sont
  des textures **`Rgba16Float`** (f16) en linéaire prémultiplié ; les calculs de fragment
  peuvent promouvoir en f32 par pixel. Si un adaptateur ne rend pas `Rgba16Float` filtrable
  ou en attachment, l'adaptateur est déclaré inapte (repli CPU) ; pas de chemin f32 non
  testé en M9.
- **Entrées** : les tuiles source 256² (stockage `Rgba8` sRGB droit, profil du document) sont
  converties **côté CPU avec les mêmes fonctions/tables que le compositeur**
  (`Rgba8::to_linear_premultiplied_in`, profil `DocModel::profile`) puis téléversées en
  `Rgba16Float` linéaire prémultiplié. Les masques sont des textures **`R8Unorm`** (couverture
  linéaire 0..1, identique à `mask_value.r / 255`). Les LUT/profils et tables de conversion
  sont des textures 1D/3D téléversées depuis les mêmes données que le CPU.
- **Prémultiplication** : toute texture de couleur manipulée par les passes est prémultipliée.
  Le mélange source-over matériel utilise `ONE` / `ONE_MINUS_SRC_ALPHA` (jamais le blend
  « straight » par défaut de `wgpu`). Les échantillonnages bilinéaires se font en linéaire
  prémultiplié pour éviter les halos aux bords alpha.
- **Sortie** : la passe finale encode en **sRGB 8 bits** avec les mêmes tables/OETF que
  `Rgba8::from_linear_premultiplied`. Le format de surface est `Bgra8UnormSrgb` ou
  `Rgba8UnormSrgb` selon la surface ; si le backend fournit un format non-sRGB, la passe
  finale effectue l'encodage explicitement. Les textures intermédiaires ne sont jamais
  exposées en 8 bits non linéaire.
- **Pas de conversion cachée** : les surfaces/attachments ne doivent pas subir de
  pré/post-traitement système inattendu ; la couleur attendue à l'écran est celle du CPU
  encodée sRGB. Les profils larges (Display P3, Adobe RGB) restent convertis vers sRGB D65
  dans l'espace de travail, avec écrêtage hors gamut identique au CPU (M5).

### 3. Pipeline de passes

Le graphe est ordonné de bas en haut comme `pixelity_core::render` (un groupe est isolé dès
qu'il porte opacité, masque ou mode autre que `Normal`/`PassThrough`) :

1. **Préparation des assets** (CPU, cache par révision) : styles (contour, ombres,
   remplissage), texte/vecteurs déjà rastérisés en tuiles, profils/LUT. Le GPU ne
   refaçonne ni ne tesselle rien en M9.
2. **Téléversement des tuiles visibles/sales** vers le cache de textures (tuiles 256² en
   atlas avec bordure d'un pixel reproduisant les voisins, ou texture d'étendue du calque
   si les limites d'adaptateur le permettent) ; les coutures inter-tuiles sont interdites.
3. **Effets non destructifs par calque** (si pile active) : prépass en coordonnées document
   avant opacité/masque/transformation/fusion, en ping-pong de textures `Rgba16Float`. Chaque
   effet utilise le halo `effect_halo` / l'étendue locale correspondant à la référence CPU ;
   les effets de remappage global (`tile`, `kaleidoscope`, `offset`) opèrent sur l'étendue
   du calque. `displace` sans carte reste l'identité. Un effet hors allowlist force le repli
   CPU de la frame.
4. **Transformations** : application de la vue du document (recadrage/redressement) puis de
   la transformation du calque (`Affine`), échantillonnage bilinéaire en linéaire
   prémultiplié ; chemin exact identité/translation entière conservé ; les masques suivent la
   même transformation que le calque (masques de groupe lus dans leurs coordonnées source).
5. **Calques de réglage** : appliqués au tampon accumulé des calques inférieurs de la même
   portée, dans une copie ping-pong, avec `facteur = opacité × couverture du masque` et la
   formule CPU : en `Normal`/`PassThrough`, `lerp(base, ajusté, facteur)` avec alpha
   d'origine conservé (ou alpha de l'ajusté si l'opérateur le modifie) ; sinon mélange de la
   fonction `B` calculée sur les couleurs **droites** linéaires puis prémultipliées et
   mélangées avec le même facteur. Un pixel d'alpha nul reste transparent. Les opérateurs
   spatiaux utilisent la même étendue/halo que le contrat CPU `tile_halo`/`apply_buffer_at`
   (prérequis de parité : corriger d'abord la limite M8 de `render.rs`).
6. **Masque, opacité, mode de fusion** : application du masque de calque, de l'opacité puis
   du mode parmi les **27 modes** du catalogue (formules W3C/PDF, équivalentes à
   `pixelity_core::blend::composite`). Les modes non séparables (Teinte, Saturation, Couleur,
   Luminosité, etc.) sont calculés en shader puis prémultipliés/mélangés ; les modes
   séparables peuvent utiliser le blend matériel quand la formule est exactement
   équivalente, sinon shader. `PassThrough` ne concerne que les groupes.
7. **Groupes** : cible intermédiaire `Rgba16Float` lorsque le groupe est isolé, sinon
   composition directe sur le fond parent ; opacité/masque/mode du groupe appliqués à la
   sortie du groupe comme en CPU.
8. **Vue viewport et présentation** : application de la fenêtre `ViewportRequestDto`
   (`x,y,width,height` document → `out_width×out_height` écran), contrat d'échantillonnage
   partagé avec le chemin CPU (identité 1:1 exacte ; sinon bilinéaire linéaire prémultiplié
   avec mipmaps/clamp alignés sur la référence CPU M9, mis à jour ensemble pour que la
   comparaison viewport reste valide), passe d'encodage sRGB, puis `present()` sur la
   `Surface` (Fifo/vsync) ou readback vidéo-mémoire pour les tests.

Les shaders sont en **WGSL** embarqués à la compilation, validés par `wgpu` ; aucun shader
n'est chargé dynamiquement ni fourni par l'utilisateur ou le réseau.

### 4. Synchronisation et caches

- **Worker GPU dédié** : l'acteur de session reste propriétaire exclusif de l'état ; il
  publie des instantanés immuables (`Arc<DocModel>`, tuiles `Arc<Tile>`, révision,
  génération) vers un worker `wgpu` par un canal **latest-wins** borné à 1 requête en
  attente, coalescé à 60 Hz. Un rendu obsolète est abandonné si sa révision est dépassée.
  Aucun verrou documentaire n'est tenu pendant une soumission GPU ; aucun `device.poll(Wait)`
  dans le chemin interactif.
- **Téléversements** : seules les tuiles visibles et sales non déjà en cache sont converties
  et téléversées (staging/`queue.write_texture`), avec file de priorités liée aux
  requêtes de viewport courantes. Les rectangles sales servent à invalider les caches et,
  en repli CPU, conservent le transport partiel `FrameDto.region`.
- **Clés de cache** : mêmes critères que le `CpuRenderer` — identifiant de nœud, contenu
  (`Arc`), styles, pile `EffectInstance`, contrôles d'instance `effect:<id>/…` filtrés,
  profil, révision. Les ressources GPU sont en LRU avec budget par défaut **256 Mio**
  (configurable, compté dans le budget mémoire global), éviction des entrées les plus
  anciennes avant allocation ; les caches d'effets/groupes intermédiaires sont bornés à la
  taille du viewport et libérés dès la frame présentée. Les ressources orphelines d'un
  undo/redo ou d'une fermeture de document sont libérées par clé/révision.
- **Cycle de frame** : au plus 2 frames en vol ; `acquire_next_texture` avec gestion
  `Timeout`/`Outdated`/`Lost` ; `present` en fin de frame. En mode zéro-copie, aucune
  lecture CPU n'a lieu : les tests de parité et benchmarks utilisent une cible hors écran
  + readback asynchrone borné (hors production).
- **Cycle de vie de surface Android** : Kotlin émet des événements sérialisés
  `surfaceCreated/Changed/Destroyed` portant un identifiant de génération ; le worker
  recrée/configure la `Surface` (`configure` à la taille physique, `devicePixelRatio`
  inclus), la libère avant de rendre la main, et ignore les événements d'une génération
  périmée. Passage en arrière-plan : détachement propre, arrêt des présentations, reprise
  à la restauration. Concurrence surface/render sérialisée par le worker.
- **Erreurs** : `OutOfMemory`, validation, `DeviceLost` → une tentative de recréation de
  device puis bascule définitive de la session en repli CPU avec notification de mode ;
  `SurfaceLost`/`Outdated` → reconfiguration transitoire sans perte d'état ni crash.

### 5. Sélection runtime et repli CPU

Au démarrage (et à la première demande de viewport GPU), un **probe de capacités** énumère
les adaptateurs `wgpu` : ordre de préférence Android **Vulkan puis GLES** (Metal sur macOS
en M10), filtre des exigences (`Rgba16Float` rendable + filtrable, formats de surface,
`max_texture_size` ≥ 4096, limites mémoire/attachments, pas de features optionnelles
exotiques), et publique un diagnostic lisible. Une politique de session (`auto` par défaut,
`cpu` forcé pour tests/dépannage) permet de désactiver le GPU sans reconstruire.

- **Allowlist par opérateur** : le GPU n'exécute un mode de fusion, un réglage ou un effet
  que si son test de parité est vert ; l'allowlist est unique (crate/config générée) et
  utilisée par les tests comme par le runtime. Un document contenant un opérateur hors
  allowlist, une pile d'effets non supportée ou un profil non couvert rend la frame par le
  **chemin CPU** (repli au niveau document/frame, pas de mélange de pixels GPU/CPU dans une
  même frame).
- **Repli transparent** : `FfiSession`/`CanvasView` gardent le contrat `CanvasFrame` et
  `requestViewport` pour le chemin CPU ; en mode GPU zéro-copie, Dart reçoit des événements
  de mode/état (attaché, taille, prêt, erreur, repli) et affiche un `Texture(textureId)`
  superposé au même emplacement de canevas, sans changer les gestes ni la logique de
  hit-testing. `MockSession` et les tests sans plugin natif restent sur le chemin simulé/CPU.
- **Critères de repli immédiat** : absence d'adaptateur ou de surface, features requises
  manquantes, erreur de validation/compilation (ne devrait pas arriver, shaders embarqués),
  `DeviceLost` irrécupérable, OOM GPU, timeouts répétés de présentation, allowlist
  insuffisante. La bascule est journalisée (diagnostic) et ne bloque jamais l'édition.

### 6. Chemin zéro-copie Android

**Chemin retenu (M9)** : Kotlin enregistre une texture auprès de
`TextureRegistry` de Flutter (`SurfaceProducer` en priorité, avec repli sur l'API
historique `createSurfaceTexture`/`SurfaceTextureEntry` pour compatibilité), expose un
`Texture(textureId)` au canevas et transmet au worker Rust la `Surface`/fenêtre native via
le pont FFI. Kotlin reste **propriétaire du cycle de vie** de la surface ; Rust crée une
`wgpu::Surface` sur cette fenêtre (`raw-window-handle`/`ndk`/`wgpu`, API **sûres
uniquement**), rend directement dans la swapchain et présente. Aucun pixel ne retraverse
FFI/Dart : zéro `FrameDto`, zéro `ui.Image`, zéro conversion prémultipliée Dart en mode GPU.

| Approche Android | Rôle M9 | Analyse |
|---|---|---|
| `TextureRegistry` + `SurfaceProducer` → `Surface` → `wgpu::Surface` (Vulkan/GLES) | **retenue** | zéro-copie, cycle de vie géré par Flutter, aucun `unsafe` dans nos crates si les API sûres `ndk`/`raw-window-handle`/`wgpu` suffisent ; Flutter peut en interne s'appuyer sur `ImageReader`/`SurfaceTexture` selon API |
| `SurfaceTexture` / `SurfaceProducer` classique | repli de compatibilité API 24–28 | disponible partout, moins optimal sur certains appareils ; même protocole Rust |
| `ImageReader` exposé directement à Rust (lecture/écriture via fenêtre) | non retenu en M9 | utile si l'on veut posséder le buffer hors Flutter, mais consomme une `Surface`/`AHardwareBuffer` et complique le partage ; Flutter le gère déjà derrière `SurfaceProducer` |
| `VK_ANDROID_external_memory_android_hardware_buffer` (Vulkan externe) | reporté M10 | permettrait d'éviter la swapchain, mais import/export de mémoire externe et handles `wgpu::hal` exigent `unsafe` et des tests pilotes lourds, incompatible avec la règle actuelle |
| `AHardwareBuffer` / GLES `EGLImage`/`OES` | reporté M10 | même obstacle `unsafe`/interop GL ; alternative si la swapchain s'avère trop coûteuse sur appareil |

**Contrainte `#![forbid(unsafe_code)]`** : aucun crate du workspace ne contient d'`unsafe`,
y compris `pixelity-ffi`, `pixelity-render-gpu` et le pont Android. Le passage de la surface
repose sur des API sûres de dépendances auditées (`wgpu`, `raw-window-handle`, `ndk`,
`bytemuck`) ; le code Kotlin/Android porte les appels plateforme et ne fait aucun calcul de
pixels. Si une étape incontournable (par exemple récupérer `ANativeWindow*` depuis un
`Surface` JNI) n'expose pas d'API sûre exploitable, le lot zero-copy est **bloqué** et le
chemin CPU `FrameDto` reste le repli livré ; introduire de l'`unsafe` exigerait un nouvel ADR
explicite et une revue humaine, jamais un contournement silencieux.

### 7. Tests de parité et portes de validation

- **Harnais de parité** : rendu CPU de référence (`compose_document` à l'échelle 1:1 et
  `CpuRenderer::render_viewport` avec le même contrat d'échantillonnage) vs rendu GPU hors
  écran lu en RGBA8 sRGB, sur le corpus de **20 documents** de `docs/PLAN.md` §7.1 (12
  synthétiques : dégradés, mires, aplats, texte, alpha, hautes fréquences ; 8 photos libres
  quand disponibles) et des recettes couvrant : 27 modes de fusion, groupes isolés/traversants,
  masques durs/doux, transformations (identité, translation entière/fractionnaire, échelle,
  rotation, miroir), recadrage/redressement, 18 réglages et calques de réglage, 31 effets
  (par opérateur allowlist), profils sRGB/P3/Adobe, texte/vecteurs/styles.
- **Seuils** : `pixelity_core::metrics::compare` sur la sortie 8 bits ; **ΔE00 moyen ≤ 1,0**
  et max ≤ 3,0 (aligné sur `docs/PLAN.md` §7.1 pour la couleur ; seuils plus stricts par
  classe le cas échéant), SSIM ≥ 0,995 pour les réglages/effets et vérification géométrique
  (pixel-exact ou tolérance de couverture documentée) pour géométrie/masques/vecteurs. Un
  opérateur qui échoue est retiré de l'allowlist runtime : le GPU est désactivé pour lui.
- **Portes** : tests unitaires/parité exécutés sur hôte avec adaptateur disponible (skip
  explicite et journalisé si aucun adaptateur en environnement de développement, mais porte
  obligatoire sur la machine de référence et sur tablette Android avant activation d'un
  opérateur) ; benchmarks pan/zoom/slider/trait ; stabilité 8 h ; budget mémoire ; taille
  APK ; test d'architecture vérifiant l'absence d'`unsafe` et l'isolement des dépendances
  GPU hors de `pixelity-core`.

### 8. Limites M9 / M10

- **M9** : viewport Android GPU + zéro-copie via `TextureRegistry`/`Surface`, repli CPU,
  parité par opérateur, budgets §6, aucune extension au-delà des assets CPU existants. Pas de
  GPU pour l'export, les goldens, l'histogramme, la retouche, l'IA (M11), ni pour le
  multi-documents. Pas d'interopérabilité Vulkan externe/`AHardwareBuffer`/GLES directe ;
  pas de compute obligatoire ; pas de nouvelle fonctionnalité produit.
- **M10** : même crate `pixelity-render-gpu` avec backend **Metal** pour macOS, intégration
  fenêtre Flutter macOS, multi-documents, menus/raccourcis presse-papiers ; étude de
  l'interopérabilité externe (Vulkan externe/AHardwareBuffer/GLES) uniquement si les mesures
  M9 montrent un gain justifiant un ADR sécurité dédié.

## Conséquences

- **Positives** :
  - une seule description de rendu, deux adaptateurs ; le CPU reste la référence et le filet
    de sécurité ;
  - le viewport Android passe par une `Surface` sans copie Rust→Dart, ce qui attaque
    directement le budget 60 fps / ≤ 8 ms côté Rust ;
  - socle `wgpu` unique pour Android (Vulkan/GLES) et macOS (Metal, M10) ;
  - parité et repli sont des mécanismes de produit (allowlist, modes), pas des promesses ;
  - aucun `unsafe` ajouté, surface d'audit maîtrisée.
- **Négatives / dette assumée** :
  - `wgpu`/`bytemuck` augmentent le poids et le temps de compilation de l'APK (à mesurer vs
    budget 45 Mo) ;
  - double implémentation à maintenir pour les opérateurs allowlistés, avec en plus la
    correction préalable du contrat halo `tile_halo`/`apply_buffer_at` de M8 ;
  - le contrat FFI devra évoluer (probablement **0.8.0**) pour les événements de surface et
    de mode viewport ; Dart régénéré via FRB ;
  - l'allowlist initiale sera partielle : certains effets/réglages resteront en repli CPU
    jusqu'à validation, donc la promesse « tout GPU » n'est pas prise pour M9 ;
  - l'interopérabilité externe (sans swapchain) reste une dette M10 si les mesures la
    réclament.
- **Impacts** : `pixelity-render-gpu` (implémentation, dépendances `wgpu`, `bytemuck`),
  `pixelity-ffi` (surface viewport, événements, bump contrat), `pixelity-app` (port/worker,
  politique de rendu), `pixelity-render-cpu` (contrat d'échantillonnage partagé, halo),
  `ui/` (plugin Kotlin `TextureRegistry`, `Texture`/overlay viewport, repli transparent),
  `ui/android` (manifeste/activité, aucune permission nouvelle), tests de parité et
  benchmarks, APK.

## Réversibilité

Coût **faible à moyen** pour revenir au tout-CPU : la politique `cpu` et le repli par frame
existent dès M9 ; retirer l'overlay `Texture` et l'allowlist GPU suffit à retrouver le chemin
`requestViewport`/`FrameDto` sans toucher au format `.imgn`, au cœur ni aux goldens. Le
backend `wgpu` peut être remplacé par un autre adaptateur derrière le même port sans modifier
le domaine. Conditions de révision : impossibilité d'obtenir une API sûre pour la surface
Android sans `unsafe`, coût mémoire/APK de `wgpu` incompatible avec le budget, parité
impossible à tenir sur un opérateur critique, ou mesures montrant que l'interopérabilité
externe est indispensable (nouvel ADR requis).

## Références

- `docs/PLAN.md` §2 (ADR-0002), §5 (M9/M10), §6 (budgets), §7.1 (seuils de comparaison)
- `docs/ARCHITECTURE.md` §1–§2 (crates, frontières), §6 (contrat FFI), §7 (rendu CPU/GPU,
  transport des frames), §9–§11
- `docs/GPU.md` — spécification technique du backend `wgpu` et du chemin zéro-copie
- `docs/M9.md` — rapport d'état initial et plan de validation M9
- ADR-0001 (pont FFI), ADR-0002 (rendu CPU/GPU), ADR-0003/0022 (couleur linéaire),
  ADR-0007 (tuiles/cache), ADR-0017 (historique COW), ADR-0018 (modèle de rendu),
  ADR-0019 (sélections/masques), ADR-0021 (recadrage/transformations), ADR-0023/0024
  (réglages, aperçu temps réel), ADR-0028 (canal Android `fr.dynatech.pixelity/io`),
  ADR-0029/0030/0031 (assets vecteur/texte/styles CPU), ADR-0032 (perf 60 fps),
  ADR-0033 (effets/retouche M8)
- `core/pixelity-render-gpu/src/lib.rs`, `core/pixelity-render-cpu/src/{renderer.rs,cache.rs}`,
  `core/pixelity-core/src/{render.rs,blend.rs,adjustments.rs,effects.rs,metrics.rs}`,
  `core/pixelity-ffi/src/api/{engine.rs,dto.rs}`, `ui/lib/features/editor/canvas_view.dart`,
  `ui/lib/data/ffi_session.dart`, `ui/android/app/src/main/kotlin/fr/dynatech/pixelity/MainActivity.kt`
