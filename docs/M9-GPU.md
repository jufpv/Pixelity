# Pixelity — Intégration GPU M9 (P9) : sélection, repli CPU et chemin zéro-copie

- **Jalon** : M9 (étape P9/M9)
- **Branches fusionnées sur `main`** : `m9-gpu-core` (moteur `wgpu`) et `m9-gpu-integration`
  (sélection/repli, diagnostic, squelette zéro-copie).
- **Portée** : brancher le chemin GPU dans l'application avec un repli CPU sûr, l'activer par
  défaut dans les builds Android/APK, optimiser le transport des frames du viewport (frames GPU
  prémultipliées en Rust, patches partiels, coalescing des gestes) et préparer l'interface
  zéro-copie Android. La feature Cargo `gpu` est active par défaut (`default = ["gpu"]`) et le
  repli CPU reste automatique à l'exécution ; un build strictement CPU reste possible avec
  `--no-default-features`. `cargo test -p pixelity-ffi` (GPU actif), `--no-default-features` (CPU)
  et `cargo ndk -t arm64-v8a check -p pixelity-ffi --features gpu` sont validés.

## 1. Invariants

1. **Le CPU est toujours présent et reste la vérité** : `pixelity_render_cpu::CpuRenderer` rend
   l'export, l'archive, l'histogramme et le document (`render_document`), même si le viewport
   utilise le GPU.
2. **Le GPU ne sert que le viewport interactif** (`render_viewport`). Toute indisponibilité ou
   erreur GPU (feature absente, plateforme non supportée, `new()` en `Err`, panique
   d'initialisation ou de rendu, erreur de frame) bascule sur le CPU sans faire échouer la
   session ni paniquer le processus.
3. **La sélection est runtime** : elle combine la feature compilée, la plateforme, les variables
   d'environnement et la préférence. Elle est résolue une fois à la création de session.
4. **Le diagnostic est vivant** : si le GPU échoue au premier rendu de viewport, le diagnostic
   partagé passe à `cpu` / `fallback_active = true` / `fallback_reason = "runtime_error: …"` et
   est relu par `snapshot()` et `renderer_diagnostics()`.

## 2. Architecture de l'intégration

```
Dart (FfiSession / settings)
  └─ SessionHandle.snapshot().renderer / SessionHandle.rendererDiagnostics()  [sync]
       └─ SessionHandle (pixelity-ffi/src/api/engine.rs)
            ├─ renderer_diagnostics: Arc<Mutex<RendererDiagnostics>>
            ├─ renderer_config: RendererConfig
            └─ SessionActor (thread pixelity-session)
                 └─ FallbackRenderer (pixelity-ffi/src/renderer.rs)
                      ├─ gpu: Option<Box<dyn Renderer>>   [viewport seulement]
                      └─ cpu: Box<CpuRenderer>            [document + repli viewport]

pixelity-ffi features:
  default = ["gpu"]        -> wgpu embarqué (Android/APK, hôte) avec repli CPU runtime
  gpu = ["dep:pixelity-render-gpu"] -> active GpuRenderer::new()
  --no-default-features    -> build strictement CPU (sans wgpu)
```

### Contrat attendu de `pixelity-render-gpu` (branche `m9-gpu-core`)

L'intégration ne dépend que de ce contrat minimal :

```rust
// core/pixelity-render-gpu
pub struct GpuRenderer;
pub struct GpuInitError;

impl GpuRenderer {
    pub fn new() -> Result<GpuRenderer, GpuInitError>;
    // is_available()/diagnostic/capabilities : exposés par l'adaptateur
}

impl pixelity_app::ports::Renderer for GpuRenderer {
    // Send + render_viewport + render_document (défaut)
    // Optionnel : surcharge de fn diagnostics(&self) -> RendererDiagnostics
    // pour renseigner adapter_name, device_backend et capabilities.
}
```

`pixelity-ffi/src/renderer.rs` appelle `GpuRenderer::new()`, l'enveloppe dans un
`Box<dyn pixelity_app::ports::Renderer>` puis lit `Renderer::diagnostics()` (méthode fournie par
défaut dans `ports.rs`, donc rétrocompatible). Si la branche GPU surcharge ce diagnostic, les
champs adaptateur/backend/capacités remontent automatiquement jusqu'à Dart ; sinon le backend
reste `gpu` avec des capacités par défaut. L'erreur d'initialisation est formatée via `Debug`
(`format!("{error:?}")`) pour ne pas imposer `Display` sur `GpuInitError`.

### Ajouts rétrocompatibles dans `pixelity-app`

`core/pixelity-app/src/ports.rs` (aucun trait existant cassé) :

- `RendererBackend { Null, Cpu, Gpu }` + `as_str()` ;
- `RendererCapabilities { max_texture_dimension_2d, supports_compute, supports_external_surface }` ;
- `RendererDiagnostics { active_backend, gpu_available, gpu_attempted, fallback_active,
  fallback_reason, adapter_name, device_backend, capabilities }` ;
- `Renderer::diagnostics(&self) -> RendererDiagnostics` avec implémentation par défaut (CPU) ;
  `NullRenderer` renvoie `Null` ;
- port zéro-copie Android : `ExternalSurfaceKind`, `ExternalSurfaceDescriptor`,
  `ZeroCopySurface { descriptor, attach, present, detach }`.

`core/pixelity-app/src/actor.rs` : requête et méthode `SessionActor::renderer_diagnostics()`
(additive) ; `pixelity-ffi` l'utilise indirectement via le diagnostic partagé pour l'instantané.

## 3. Sélection runtime et variables d'environnement

Ordre de décision dans `select_renderer()` (`core/pixelity-ffi/src/renderer.rs`) :

| Condition | Backend actif | `fallback_reason` | `gpu_attempted` |
|---|---|---|---|
| `PIXELITY_RENDERER=cpu` (ou `off`/`software`/`none`) ou `PIXELITY_DISABLE_GPU=1/true/yes/on` | CPU | `None` | `false` |
| Feature Cargo `gpu` désactivée (`--no-default-features`) | CPU | `gpu_feature_disabled` | `false` |
| Plateforme sans backend wgpu natif (ex. web) | CPU | `gpu_platform_unsupported` | `false` |
| Feature active mais fabrique absente | CPU | `gpu_factory_unavailable` | `false` |
| `GpuRenderer::new()` renvoie `Err(e)` | CPU | `gpu_init_failed: <Debug(e)>` | `true` |
| `GpuRenderer::new()` panique | CPU | `gpu_init_panic` | `true` |
| `GpuRenderer::new()` réussit | GPU (viewport) / CPU (document) | `None` | `true` |
| Erreur ou panique de `render_viewport` GPU | CPU (bascule définitive) | `runtime_error: <code> (<message>)` ou `runtime_panic` | `true` |

- `PIXELITY_RENDERER` accepte `auto` (défaut), `cpu`/`off`/`software`/`none`,
  `gpu`/`wgpu`/`hardware` ; une valeur inconnue retombe sur `auto`.
- `PIXELITY_DISABLE_GPU` est prioritaire sur `PIXELITY_RENDERER=gpu`.
- Avec la feature compilée et `auto`/`gpu`, une tentative GPU échouée ne renvoie jamais d'erreur
  de session : le CPU prend le relais (`fallback_active = true`).
- Les plateformes desktop headless (wgpu sans adaptateur) sont couvertes par le même chemin
  `gpu_init_failed` / `gpu_init_panic` / `runtime_error`.

## 4. Diagnostic exposé (Rust → FFI → Dart)

`SessionSnapshotDto` ajoute le champ `renderer: RendererDiagnosticsDto` et
`SessionHandle` expose :

```rust
#[flutter_rust_bridge::frb(sync)]
pub fn renderer_diagnostics(&self) -> RendererDiagnosticsDto
```

Champs du DTO (générés en Dart dans `RendererDiagnosticsDto` / `snapshot.renderer`) :

| Champ | Sens |
|---|---|
| `active_backend` | `cpu`, `gpu` ou `null` |
| `preference` | `auto`, `cpu` ou `gpu` |
| `gpu_feature_enabled` | feature Cargo `gpu` compilée |
| `gpu_platform_supported` | plateforme cible compatible wgpu |
| `gpu_available` | renderer GPU initialisé et actif |
| `gpu_attempted` | tentative d'init GPU effectuée |
| `fallback_active` | CPU actif alors que GPU demandé/attendu |
| `fallback_reason` | raison stable du repli |
| `adapter_name`, `device_backend` | diagnostic GPU si exposé |
| `max_texture_dimension_2d`, `supports_compute`, `supports_external_surface` | capacités |
| `zero_copy_available` | Android + capacité surface externe |

Côté Dart (`lib/domain/session.dart`) :

- `PixelitySession.rendererDiagnostics` (`RendererDiagnostics`, valeur par défaut CPU) ;
- `PixelitySession.usesGpuRenderer` (raccourci `activeBackend == 'gpu'`) ;
- `FfiSession.rendererDiagnostics` appelle l'API sync `handle.rendererDiagnostics()` et reflète
  un repli survenu pendant `requestViewport` ;
- `MockSession.rendererDiagnostics` est un CPU explicite (`preference: 'cpu'`,
  `fallbackReason: 'mock_session'`) ;
- l'écran Préférences → À propos affiche un résumé `Rendu` (`diagnostics.summary`).

## 5. Activation de la feature `gpu` (Android/APK et hôte)

1. Le moteur `pixelity-render-gpu` expose `GpuRenderer` ainsi que `Renderer::diagnostics()`
   (adaptateur, backend et capacités).
2. **La feature `gpu` est active par défaut** dans `core/pixelity-ffi/Cargo.toml`
   (`default = ["gpu"]`). C'est ce qui rend le build Android fiable : le cargokit vendorisé ne
   transmet pas de `--features`, il compile donc avec les features par défaut. Les scripts
   explicitalent aussi `--features gpu` pour ne pas dépendre d'un changement de défaut :
   - `tools/build_rust_android.sh` construit en GPU par défaut ; `--cpu-only` passe
     `--no-default-features` ;
   - `tools/build_apk.sh` vérifie après build que le `.so` embarqué contient bien le marqueur
     GPU `PIXELITY_FFI_GPU_WGPU` (sauf `PIXELITY_APK_EXPECT_CPU_ONLY=1` pour un APK CPU-only
     assumé). Un APK debug arm64 construit par cargokit a été contrôlé avec ce marqueur.
3. Vérifications de référence :

   ```bash
   cd core
   cargo test -p pixelity-ffi                       # GPU actif (défaut)
   cargo test -p pixelity-ffi --no-default-features # mode CPU seul
   cargo ndk -t arm64-v8a check -p pixelity-ffi --features gpu
   ```

   Les tests FFI s'adaptent au backend actif : le diagnostic accepte GPU ou repli CPU tracé,
   le transport vérifie le format prémultiplié côté GPU et les patches partiels, et un faux
   renderer GPU couvre le cache de diff sans dépendre d'un adaptateur réel.
4. **Forçage runtime** :
   - hôte / tests : `PIXELITY_RENDERER=cpu` (ou `PIXELITY_DISABLE_GPU=1`) force le CPU ;
     `PIXELITY_RENDERER=gpu` exige une tentative GPU (échec → repli CPU tracé) ;
   - Android : `MainActivity` recopie l'extra d'intention dans l'environnement via
     `android.system.Os.setenv` avant l'initialisation de la session Rust :

     ```bash
     # forcer le CPU sur l'APK sans reconstruire
     adb shell am start -n fr.dynatech.pixelity/.MainActivity --es pixelity_renderer cpu
     # forcer une tentative GPU explicite
     adb shell am start -n fr.dynatech.pixelity/.MainActivity --es pixelity_renderer gpu
     ```

     Le diagnostic est journalisé au démarrage (`PIXELITY_RENDERER=... backend=... gpu_feature=...
     fallback=... reason=... adapter=... device=... zero_copy=...`) et affiché dans
     Préférences → À propos (`Rendu`). `adb logcat | grep PIXELITY_RENDERER` suffit pour vérifier
     que l'APK tourne bien en GPU (`backend=gpu`, `adapter=...`) ou en repli CPU (`backend=cpu`,
     `reason=...`).
5. Critères de sortie M9 GPU : les tests de parité headless couvrent les cas raster simples
   (ΔE00 moyen ≤ 1,5, max ≤ 4,0, SSIM ≥ 0,995) ; le seuil ADR strict ΔE00 ≤ 1,0 sur les 20
   documents et la validation appareil restent à compléter. La feature étant désormais
   compilée par défaut, le repli CPU par frame/erreur reste le filet de sécurité en cas
   d'opérateur non couvert (texte/vecteur/styles/effets/groupes isolés).

## 5 bis. Optimisation du transport des frames GPU (fluidité des calques)

Le chemin GPU a été allégé côté Rust FFI et Dart :

- **Prémultiplication dans la résolution GPU** : le pipeline GPU dispose d'une passe de
  résolution `resolve_premultiplied` qui encode sRGB puis pondère par alpha directement vers
  une cible `Rgba8Unorm` et marque `Frame::premultiplied = true`. Le pont FFI ne refait plus
  de passe CPU plein cadre ; il ne prémultiplie en place (`premultiply_rgba_in_place`, formule
  entière identique à `premultiplyRgba`) que pour un renderer GPU legacy qui renvoie encore
  du droit. Le contrat historique des frames CPU (`premultiplied = false`, RGBA8 droit) est
  inchangé.
- **Décodage direct Dart** : `CanvasPane` lit le marqueur via `ui/lib/data/frame_transport.dart`
  et passe directement `frame.pixels` à `decodeImageFromPixels` sur les frames GPU ; le
  `premultiplyRgba` O(n) et son allocation plein cadre ne restent que pour le CPU/les tests.
- **Patchs partiels GPU sans copie inutile** : le pont FFI cumule la dirty-rect par viewport
  et, si elle occupe moins de la moitié de la frame, découpe le patch **en place** dans le
  tampon de la frame (`FrameDto.region`), sans réallocation ni clone de la base ; le cache ne
  conserve que les métadonnées de viewport/dirty (plus de copie plein cadre à chaque frame
  complète). Les compteurs de transport exposent octets pleins/partiels, passes de
  prémultiplication et clones de cache pour les tests.
- **Frame pacing Dart** : `CanvasPane` n'arme qu'un seul callback post-frame Flutter par
  vsync (dernière géométrie/dernière frame gagnante), y compris pour les demandes Disposition
  à délai nul, sans empiler de timers ; les frames de même révision et mêmes pixels/région ne
  sont ni redécodées ni réémises. `FfiSession` coalesce les `requestViewport` en vol
  (latest-wins) avec compteurs de dispatch/coalescing.
- **Coalescing des gestes** : `FfiSession` ne met plus en file toutes les mises à jour
  `updateLayerTransform` (jusqu'à 120 Hz) ; seule la dernière position cumulée est envoyée,
  `endLayerTransform` flush la position finale avant de clore le geste, `cancel` l'ignore. Le
  canevas ne déclenche plus de `setState` inutile sur chaque mouvement et conserve
  l'anti-rebond court (~16 ms) pour les changements de contenu, y compris lorsqu'une frame
  précédente se termine pendant le geste (le pan/zoom garde ses ~90 ms).

Gains attendus : suppression d'une allocation + boucle Dart plein cadre par frame GPU, transfert
et décodage réduits à la zone déplacée, suppression des rafales de commandes FFI pendant le
drag. Mesure hôte préliminaire (Apple M4, release, harnais `flutter test`, viewport 512×512,
20 déplacements) : ~2,5 ms par aller-retour commande + frame GPU ; la prémultiplication Dart
d'un tampon 1024×1024 coûtait ~2,5–3 ms par frame dans le même harnais et n'est plus exécutée
sur le chemin GPU. Les mesures appareil restent à faire (Perfetto/`gfxinfo`, logcat
`PIXELITY_RENDERER`).

## 6. Chemin zéro-copie Android (squelette, non testable sur hôte)

Livré sous forme d'interfaces + squelette, sans brancher le canevas :

- **Port Rust** : `pixelity_app::ports::{ExternalSurfaceKind, ExternalSurfaceDescriptor,
  ZeroCopySurface}` (surface `SurfaceTexture`/`ImageReader`/`HardwareBuffer`, `attach`,
  `present`, `detach`).
- **Kotlin** : `ui/android/app/src/main/kotlin/fr/dynatech/pixelity/ZeroCopyTexturePlugin.kt`,
  enregistré dans `MainActivity.configureFlutterEngine`. Il crée des
  `TextureRegistry.SurfaceProducer`, expose `isSupported`/`capabilities`/`createSurface`/
  `resize`/`present`/`releaseSurface` sur le canal `fr.dynatech.pixelity/zero_copy`.
  `ENABLE_ZERO_COPY_PRESENTATION` reste `false` en production tant que le hook natif n'est pas
  validé, mais le plugin est conditionnellement activable pour les essais de protocole avec
  `--ez pixelity_zero_copy true` (le canal rapporte alors `presentationEnabled=true` et
  `vulkanExternalMemory=false`). Les surfaces sont libérées au détachement du moteur.
- **Dart** : `ui/lib/data/zero_copy_surface.dart` (`ZeroCopySurfaceHost`,
  `PlatformZeroCopySurface`, `ZeroCopySurfaceCapabilities`, `ZeroCopySurfaceDescriptor`) ;
  sans canal (hôte/tests/web), toutes les méthodes retournent `false`/`null`/no-op sans
  exception. Les tests `m9_gpu_test.dart` couvrent le canal mocké (capacités, création,
  resize, present, release).
- **Reste à faire hors hôte (bloqué sans `unsafe`)** : exposer le `Surface` Android au moteur
  wgpu exige un handle de fenêtre natif (`ANativeWindow_fromSurface` via JNI ou
  `raw-window-handle`) ; aucune API sûre du `SurfaceProducer` Flutter ne le fournit à un crate
  Rust `#![forbid(unsafe_code)]`. Conformément à l'ADR-0034, ce hook reste donc non branché
  (aucun `unsafe` ajouté) : le protocole Kotlin/Dart et l'activation conditionnelle sont prêts,
  et le canevas conserve le transport de frames GPU optimisé décrit au §5 bis. Le CPU reste la
  vérité export/document.

## 7. Tests et vérifications

- `core/pixelity-ffi/src/renderer.rs` (unitaires, sans feature GPU) :
  parsing d'environnement, CPU forcé, feature absente, plateforme non supportée, GPU actif
  (viewport GPU + document CPU), échec d'init, panique d'init, erreur de rendu runtime →
  bascule CPU et diagnostic, panique de rendu.
- `core/pixelity-ffi/src/api/engine.rs` : test FFI du diagnostic dans l'instantané et via
  `renderer_diagnostics()`, viewport et export toujours fonctionnels en repli CPU.
- `core/pixelity-app/src/actor.rs` : diagnostic lisible via l'acteur (`NullRenderer` → `Null`).
- `core/pixelity-app/tests/architecture.rs` : `pixelity-render-gpu` autorisé comme dépendance
  optionnelle du pont.
- Transport/rendu : `core/pixelity-ffi/src/api/engine.rs` (prémultiplication en place, diff de
  frame GPU, patch partiel, repli CPU non prémultiplié, cache par viewport) ; Dart
  `ui/lib/data/frame_transport.dart`, `ui/lib/data/ffi_session.dart`, tests
  `ui/test/frame_pixels_test.dart`, `ui/test/canvas_frame_test.dart` (décodage direct d'une
  frame prémultipliée, anti-rebond court du déplacement de calque) et
  `ui/test/ffi_session_test.dart` (format de frame GPU/CPU, patches, coalescing des
  transformations).
- Dart : `ui/test/m9_gpu_test.dart` (diagnostic MockSession, résumés, port zéro-copie sans
  canal et protocole mocké `capabilities`/`resize`) et `ui/test/ffi_session_test.dart`
  (diagnostic réel FfiSession + viewport + repli).
- Script de contrôle : `./tools/check_gpu_integration.sh`.

Limites assumées : le moteur GPU ne couvre que les calques raster simples ; les documents
utilisant texte/vecteur/styles/effets/groupes isolés retombent sur le CPU au premier rendu
(erreur GPU typée convertie en repli tracé). Aucune mesure de fluidité sur appareil Android
réel n'est encore instrumentée ici ; le CPU par défaut et ses tests existants restent la
référence.
