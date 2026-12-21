# Pixelity — Intégration GPU M9 : sélection, repli CPU et chemin zéro-copie Android

- **Jalon** : M9
- **Portée** : moteur `wgpu` du viewport, sélection runtime, diagnostic, transport optimisé
  des frames et présentation directe zéro-copie sur Android.
- **État** : intégré sur `main`. La feature Cargo `gpu` est active par défaut
  (`default = ["gpu"]`) ; le repli CPU reste automatique sur hôte, tandis qu'Android
  fonctionne en **mode strict GPU + zéro-copie** (aucun repli readback/CPU silencieux).
- **Contrat FFI** : `0.7.0`.
- **ADR** : [`0034`](adr/0034-rendu-gpu-wgpu-et-zero-copie-android.md),
  [`0035`](adr/0035-exception-unsafe-surface-android.md).
- **Spécification** : [`docs/GPU.md`](GPU.md).

## 1. Invariants

1. **Le CPU est toujours présent et reste la vérité** : `pixelity_render_cpu::CpuRenderer`
   rend l'export, l'archive, l'histogramme, les goldens et le document
   (`render_document`), même si le viewport utilise le GPU.
2. **Le GPU ne sert que le viewport interactif** (`render_viewport` / `present_viewport`).
3. **Hôte/desktop** : toute indisponibilité ou erreur GPU (feature absente, plateforme non
   supportée, `new()` en `Err`, panique d'initialisation ou de rendu, erreur de frame)
   bascule sur le CPU sans faire échouer la session ni paniquer le processus.
4. **Android strict** : toute indisponibilité GPU, absence de surface zéro-copie ou erreur
   de présentation remonte une erreur typée / un écran bloquant explicite ; il n'existe
   aucun repli readback/CPU pour le viewport.
5. **Diagnostic vivant** : `RendererDiagnostics` est partagé entre le renderer, l'instantané
   et l'API sync `rendererDiagnostics()` ; un repli hôte est reflété à chaud.

## 2. Architecture de l'intégration

```
Dart (FfiSession / bootstrap strict Android / CanvasPane)
  ├─ SessionHandle.snapshot().renderer / rendererDiagnostics()        [sync]
  ├─ attachViewportSurface / resizeViewportSurface / detachViewportSurface
  ├─ presentViewport(ViewportRequestDto) -> ViewportPresentDto       [sans pixels]
  └─ requestViewport(ViewportRequestDto) -> FrameDto                 [hôte/tests]
       └─ SessionHandle (pixelity-ffi/src/api/engine.rs)
            ├─ renderer_diagnostics: Arc<Mutex<RendererDiagnostics>>
            ├─ renderer_config: RendererConfig
            ├─ android_surface.rs (JNI/NDK, cfg(target_os = "android"), ADR-0035)
            └─ SessionActor (thread pixelity-session)
                 └─ FallbackRenderer (pixelity-ffi/src/renderer.rs)
                      ├─ gpu: Option<Box<dyn Renderer>>   [viewport seulement]
                      └─ cpu: Box<CpuRenderer>            [document + repli hôte]

pixelity-ffi features:
  default = ["gpu"]                  -> wgpu embarqué (Android/APK, hôte)
  gpu = ["dep:pixelity-render-gpu"]  -> active GpuRenderer::new()
  --no-default-features              -> build strictement CPU (sans wgpu)
```

- `pixelity-render-gpu` expose `GpuRenderer::new()`, le rendu viewport `wgpu`, la surface
  Android (`surface.rs`) et les diagnostics (adaptateur, backend, capacités).
- `pixelity-ffi/src/android_surface.rs` est la seule exception `unsafe` du workspace
  (ADR-0035) : il convertit la `Surface` Android en `ANativeWindow*`, gère la référence NDK
  des surfaces enregistrées par JNI et fournit un handle `raw-window-handle` sûr au moteur
  `wgpu`.
- `MainActivity` enregistre `ZeroCopyTexturePlugin` dans `configureFlutterEngine` et ignore
  l'extra `pixelity_zero_copy=false` (journalisé) : la présentation zéro-copie est
  obligatoire.

## 3. Sélection runtime (hôte)

Ordre de décision dans `select_renderer()` (`core/pixelity-ffi/src/renderer.rs`) :

| Condition | Backend actif | `fallback_reason` | `gpu_attempted` |
|---|---|---|---|
| `PIXELITY_RENDERER=cpu` (ou `off`/`software`/`none`) ou `PIXELITY_DISABLE_GPU=1/true/yes/on` | CPU | `None` | `false` |
| Feature Cargo `gpu` désactivée (`--no-default-features`) | CPU | `gpu_feature_disabled` | `false` |
| Plateforme sans backend wgpu natif | CPU | `gpu_platform_unsupported` | `false` |
| Feature active mais fabrique absente | CPU | `gpu_factory_unavailable` | `false` |
| `GpuRenderer::new()` renvoie `Err(e)` | CPU | `gpu_init_failed: <Debug(e)>` | `true` |
| `GpuRenderer::new()` panique | CPU | `gpu_init_panic` | `true` |
| `GpuRenderer::new()` réussit | GPU (viewport) / CPU (document) | `None` | `true` |
| Erreur ou panique de `render_viewport` GPU (hôte) | CPU (bascule définitive) | `runtime_error: <code> (<message>)` ou `runtime_panic` | `true` |
| Erreur GPU/surface sur Android | erreur typée, écran bloquant | `gpu_required`, `gpu_present_failed`, `surface_attach_failed`, … | `true` |

- `PIXELITY_RENDERER` accepte `auto` (défaut), `cpu`/`off`/`software`/`none`,
  `gpu`/`wgpu`/`hardware` ; une valeur inconnue retombe sur `auto`.
- `PIXELITY_DISABLE_GPU` est prioritaire sur `PIXELITY_RENDERER=gpu`.
- Sur Android, `MainActivity` recopie l'extra d'intention `pixelity_renderer` dans
  `PIXELITY_RENDERER` via `Os.setenv` avant la création de session. Un build CPU ou
  `--es pixelity_renderer cpu` est refusé explicitement par le démarrage strict.

## 4. Diagnostic exposé (Rust → FFI → Dart)

`SessionSnapshotDto` porte `renderer: RendererDiagnosticsDto` et `SessionHandle` expose :

```rust
#[flutter_rust_bridge::frb(sync)]
pub fn renderer_diagnostics(&self) -> RendererDiagnosticsDto
```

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

Côté Dart :

- `PixelitySession.rendererDiagnostics` (`RendererDiagnostics`, défaut CPU) ;
- `PixelitySession.usesGpuRenderer` (`activeBackend == 'gpu'`) ;
- `FfiSession.rendererDiagnostics` appelle l'API sync et reflète un repli survenu pendant
  `requestViewport` ;
- `MockSession.rendererDiagnostics` est un CPU explicite (`preference: 'cpu'`,
  `fallbackReason: 'mock_session'`) ;
- Préférences → À propos affiche un résumé `Rendu` (`diagnostics.summary`) ;
- au démarrage, la ligne journalisée contient
  `PIXELITY_RENDERER=... backend=... gpu_feature=... fallback=... reason=... adapter=...
  device=... zero_copy=...`.

## 5. Transport des frames et zéro-copie Android

### 5.1 Hôte et tests

- `request_viewport` renvoie `FrameDto` : frame complète ou patch `region` si la zone sale
  cumulée occupe moins de 50 % de la frame (surface croppée, base conservée par viewport).
- Le chemin GPU prémultiplie en place si nécessaire (`premultiplied = true`) ; Dart décode
  directement le tampon sans `premultiplyRgba`. Le chemin CPU conserve le RGBA8 sRGB droit.
- `FfiSession` ne garde qu'une requête de viewport en vol (latest-wins) et coalesce les
  mises à jour de transformation.

### 5.2 Android strict (présentation directe)

- **Kotlin** : `ZeroCopyTexturePlugin` expose `capabilities` (dont `nativeLibraryLoaded`),
  `createSurface`, `resize`, `present`, `releaseSurface` sur le canal
  `fr.dynatech.pixelity/zero_copy`. Il crée des `TextureRegistry.SurfaceProducer`, enregistre
  la `Surface` auprès du pont JNI (`nativeRegisterSurface`, `nativeResizeSurface`,
  `nativeUnregisterSurface`) et suit les callbacks de recréation/destruction de surface.
  En cas d'échec, `createSurface` retourne `null` et le démarrage/canevas strict affiche une
  erreur.
- **Rust FFI (contrat 0.7.0)** :
  - `attach_viewport_surface(surface_id, width, height)` attache la surface native au
    renderer GPU ;
  - `resize_viewport_surface(width, height)` reconfigure la surface (rotation/resize) ;
  - `detach_viewport_surface()` libère la surface ;
  - `present_viewport(ViewportRequestDto) -> ViewportPresentDto` compose et présente
    directement dans la surface sans copier les pixels vers Dart. Sur Android, une erreur
    GPU remonte en `PixelityError` typée ; l'absence de surface produit
    `surface_not_attached`.
- **Dart** : `bootstrap.dart` évalue `evaluateStrictGpuReadiness` (`backend=gpu`,
  `fallback=false`, capacité surface externe, plugin natif chargé) ; en cas d'échec,
  `StartupFailureSession` affiche l'écran bloquant « Démarrage impossible ».
  `CanvasPane` crée la surface via `PlatformZeroCopySurface`, l'attache, affiche
  `Texture(textureId)` et présente par `presentViewport` (latest-wins). En mode strict
  (`Platform.isAndroid`), il n'appelle jamais `requestViewport` ni
  `decodeImageFromPixels` ; une erreur de surface/présentation affiche
  `_DirectViewportError` et tente une seule recréation.
- **Rendu direct** : canevas résident tuilé/mipmappé, chemin rapide « caméra seule »,
  composition directe avec checkpoints pour drag/éditions, ancre de pan/zoom sur le dernier
  viewport présenté.

## 6. Tests et vérifications

- `core/pixelity-ffi/src/renderer.rs` : parsing d'environnement, CPU forcé, feature absente,
  plateforme non supportée, GPU actif (viewport GPU + document CPU), échec d'init, panique
  d'init, erreur runtime → bascule CPU et diagnostic, panique de rendu.
- `core/pixelity-ffi/src/api/engine.rs` : diagnostic dans l'instantané et via
  `renderer_diagnostics()`, surface attach/resize/present/detach, signal léger sans pixels,
  transport patch/prémultiplié, repli CPU hôte.
- `core/pixelity-app/tests/architecture.rs` : dépendance GPU optionnelle du pont et exception
  `unsafe` confinée à `android_surface.rs`.
- `core/pixelity-render-gpu/tests/` : parité headless, drag cache, régression déplacement de
  calque, composition directe.
- `ui/test/m9_gpu_test.dart`, `strict_startup_test.dart`, `ffi_session_test.dart`,
  `canvas_frame_test.dart`, `performance_regression_test.dart` : diagnostic, port zéro-copie,
  mode strict, transport et frame pacing.
- Validation matérielle Fold 8 : voir `docs/benchmarks/FOLD8.md` et `docs/PERFORMANCE.md`.

Limites assumées : couverture GPU partielle (profils non sRGB, réglages spatiaux, masque
racine), parité ΔE00 stricte sur 20 documents non clôturée, mesures Android restantes
(cold start, APK, 24 MP, input-to-photon, soak 8 h). Le CPU reste la vérité
export/document/histogramme/goldens/retouche.
