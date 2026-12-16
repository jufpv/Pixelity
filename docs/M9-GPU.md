# ImagIN — Intégration GPU M9 (P9) : sélection, repli CPU et chemin zéro-copie

- **Jalon** : M9 (étape P9/M9)
- **Branches fusionnées sur `main`** : `m9-gpu-core` (moteur `wgpu`) et `m9-gpu-integration`
  (sélection/repli, diagnostic, squelette zéro-copie).
- **Portée** : brancher le chemin GPU dans l'application avec un repli CPU sûr, exposer le diagnostic
  à Dart et préparer l'interface zéro-copie Android. La dépendance GPU reste optionnelle et la
  feature `gpu` est désactivée par défaut tant que la parité complète des opérateurs et la
  validation Android ne sont pas acquises ; `cargo test -p imagin-ffi --features gpu` et le
  moteur headless sont validés sur hôte.

## 1. Invariants

1. **Le CPU est toujours présent et reste la vérité** : `imagin_render_cpu::CpuRenderer` rend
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
       └─ SessionHandle (imagin-ffi/src/api/engine.rs)
            ├─ renderer_diagnostics: Arc<Mutex<RendererDiagnostics>>
            ├─ renderer_config: RendererConfig
            └─ SessionActor (thread imagin-session)
                 └─ FallbackRenderer (imagin-ffi/src/renderer.rs)
                      ├─ gpu: Option<Box<dyn Renderer>>   [viewport seulement]
                      └─ cpu: Box<CpuRenderer>            [document + repli viewport]

imagin-ffi features:
  default = []             -> compilation sans imagin-render-gpu (squelette hôte)
  gpu = ["dep:imagin-render-gpu"] -> active GpuRenderer::new()
```

### Contrat attendu de `imagin-render-gpu` (branche `m9-gpu-core`)

L'intégration ne dépend que de ce contrat minimal :

```rust
// core/imagin-render-gpu
pub struct GpuRenderer;
pub struct GpuInitError;

impl GpuRenderer {
    pub fn new() -> Result<GpuRenderer, GpuInitError>;
    // is_available()/diagnostic/capabilities : exposés par l'adaptateur
}

impl imagin_app::ports::Renderer for GpuRenderer {
    // Send + render_viewport + render_document (défaut)
    // Optionnel : surcharge de fn diagnostics(&self) -> RendererDiagnostics
    // pour renseigner adapter_name, device_backend et capabilities.
}
```

`imagin-ffi/src/renderer.rs` appelle `GpuRenderer::new()`, l'enveloppe dans un
`Box<dyn imagin_app::ports::Renderer>` puis lit `Renderer::diagnostics()` (méthode fournie par
défaut dans `ports.rs`, donc rétrocompatible). Si la branche GPU surcharge ce diagnostic, les
champs adaptateur/backend/capacités remontent automatiquement jusqu'à Dart ; sinon le backend
reste `gpu` avec des capacités par défaut. L'erreur d'initialisation est formatée via `Debug`
(`format!("{error:?}")`) pour ne pas imposer `Display` sur `GpuInitError`.

### Ajouts rétrocompatibles dans `imagin-app`

`core/imagin-app/src/ports.rs` (aucun trait existant cassé) :

- `RendererBackend { Null, Cpu, Gpu }` + `as_str()` ;
- `RendererCapabilities { max_texture_dimension_2d, supports_compute, supports_external_surface }` ;
- `RendererDiagnostics { active_backend, gpu_available, gpu_attempted, fallback_active,
  fallback_reason, adapter_name, device_backend, capabilities }` ;
- `Renderer::diagnostics(&self) -> RendererDiagnostics` avec implémentation par défaut (CPU) ;
  `NullRenderer` renvoie `Null` ;
- port zéro-copie Android : `ExternalSurfaceKind`, `ExternalSurfaceDescriptor`,
  `ZeroCopySurface { descriptor, attach, present, detach }`.

`core/imagin-app/src/actor.rs` : requête et méthode `SessionActor::renderer_diagnostics()`
(additive) ; `imagin-ffi` l'utilise indirectement via le diagnostic partagé pour l'instantané.

## 3. Sélection runtime et variables d'environnement

Ordre de décision dans `select_renderer()` (`core/imagin-ffi/src/renderer.rs`) :

| Condition | Backend actif | `fallback_reason` | `gpu_attempted` |
|---|---|---|---|
| `IMAGIN_RENDERER=cpu` (ou `off`/`software`/`none`) ou `IMAGIN_DISABLE_GPU=1/true/yes/on` | CPU | `None` | `false` |
| Feature Cargo `gpu` désactivée (`default`) | CPU | `gpu_feature_disabled` | `false` |
| Plateforme sans backend wgpu natif (ex. web) | CPU | `gpu_platform_unsupported` | `false` |
| Feature active mais fabrique absente | CPU | `gpu_factory_unavailable` | `false` |
| `GpuRenderer::new()` renvoie `Err(e)` | CPU | `gpu_init_failed: <Debug(e)>` | `true` |
| `GpuRenderer::new()` panique | CPU | `gpu_init_panic` | `true` |
| `GpuRenderer::new()` réussit | GPU (viewport) / CPU (document) | `None` | `true` |
| Erreur ou panique de `render_viewport` GPU | CPU (bascule définitive) | `runtime_error: <code> (<message>)` ou `runtime_panic` | `true` |

- `IMAGIN_RENDERER` accepte `auto` (défaut), `cpu`/`off`/`software`/`none`,
  `gpu`/`wgpu`/`hardware` ; une valeur inconnue retombe sur `auto`.
- `IMAGIN_DISABLE_GPU` est prioritaire sur `IMAGIN_RENDERER=gpu`.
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

- `ImaginSession.rendererDiagnostics` (`RendererDiagnostics`, valeur par défaut CPU) ;
- `ImaginSession.usesGpuRenderer` (raccourci `activeBackend == 'gpu'`) ;
- `FfiSession.rendererDiagnostics` appelle l'API sync `handle.rendererDiagnostics()` et reflète
  un repli survenu pendant `requestViewport` ;
- `MockSession.rendererDiagnostics` est un CPU explicite (`preference: 'cpu'`,
  `fallbackReason: 'mock_session'`) ;
- l'écran Préférences → À propos affiche un résumé `Rendu` (`diagnostics.summary`).

## 5. Activation de la feature `gpu` (moteur fusionné)

1. Le moteur `imagin-render-gpu` est fusionné dans `main` et expose `GpuRenderer` ainsi que
   `Renderer::diagnostics()` (adaptateur, backend et capacités).
2. Vérifier la compilation du crate GPU puis de la feature :

   ```bash
   cd core
   cargo check -p imagin-render-gpu
   cargo test -p imagin-ffi --features gpu
   cargo build -p imagin-ffi --features gpu
   ```

3. Si `GpuRenderer` ne surcharge pas encore `Renderer::diagnostics`, ce n'est pas bloquant :
   l'adaptateur est détecté via `GpuRenderer::new()` et `active_backend = "gpu"`. Pour exposer
   adaptateur/backend/capacités dans le diagnostic, implémenter la méthode fournie :

   ```rust
   fn diagnostics(&self) -> RendererDiagnostics {
       RendererDiagnostics::gpu(self.adapter_name(), self.device_backend(), self.capabilities())
   }
   ```

4. Pour activer le GPU dans l'application (feature encore opt-in) :
   - **hôte / tests FFI** : `cargo build -p imagin-ffi --features gpu`, ou
     `IMAGIN_FFI_LIB=...` pointant vers la bibliothèque compilée avec la feature ;
   - **Android / desktop via cargokit** : cargokit vendorisé ne transmet pas de `--features` ;
     ajouter l'option dans un lot build dédié (ou passer `default = ["gpu"]` dans
     `core/imagin-ffi/Cargo.toml` **après** validation appareil). En attendant, le défaut reste
     `default = []` pour que tout le monde compile sans la branche GPU ;
   - **forçage diagnostic** : `IMAGIN_RENDERER=cpu` ou `IMAGIN_DISABLE_GPU=1` pour vérifier le
     repli ; `IMAGIN_RENDERER=gpu` pour exiger une tentative GPU (échec → repli CPU tracé).

5. Critères de sortie M9 GPU : les tests de parité headless couvrent les cas raster simples
   (ΔE00 moyen ≤ 1,5, max ≤ 4,0, SSIM ≥ 0,995) ; le seuil ADR strict ΔE00 ≤ 1,0 sur les 20
   documents et la validation Android restent à compléter avant d'activer `gpu` par défaut.

## 6. Chemin zéro-copie Android (squelette, non testable sur hôte)

Livré sous forme d'interfaces + squelette, sans brancher le canevas :

- **Port Rust** : `imagin_app::ports::{ExternalSurfaceKind, ExternalSurfaceDescriptor,
  ZeroCopySurface}` (surface `SurfaceTexture`/`ImageReader`/`HardwareBuffer`, `attach`,
  `present`, `detach`).
- **Kotlin** : `ui/android/app/src/main/kotlin/com/jufpv/imagin/ZeroCopyTexturePlugin.kt`,
  enregistré dans `MainActivity.configureFlutterEngine`. Il crée des
  `TextureRegistry.SurfaceProducer`, expose `isSupported`/`createSurface`/`present`/
  `releaseSurface` sur le canal `com.jufpv.imagin/zero_copy`. `ENABLE_ZERO_COPY_PRESENTATION`
  est volontairement `false` tant que le hook natif n'est pas validé.
- **Dart** : `ui/lib/data/zero_copy_surface.dart` (`ZeroCopySurfaceHost`,
  `PlatformZeroCopySurface`, `ZeroCopySurfaceDescriptor`) ; sans canal (hôte/tests/web), toutes
  les méthodes retournent `false`/`null`/no-op sans exception.
- **Reste à faire hors hôte** : transmettre le `Surface` Android au moteur wgpu via JNI
  (`ANativeWindow_fromSurface`) puis import Vulkan externe
  (`VK_ANDROID_external_memory_android_hardware_buffer`), présenter dans le `SurfaceProducer` et
  remplacer la lecture des frames CPU dans `CanvasPane`. En attendant, le canevas garde le
  transport de frames existant (copie RGBA) et le CPU reste la vérité export/document.

## 7. Tests et vérifications

- `core/imagin-ffi/src/renderer.rs` (unitaires, sans feature GPU) :
  parsing d'environnement, CPU forcé, feature absente, plateforme non supportée, GPU actif
  (viewport GPU + document CPU), échec d'init, panique d'init, erreur de rendu runtime →
  bascule CPU et diagnostic, panique de rendu.
- `core/imagin-ffi/src/api/engine.rs` : test FFI du diagnostic dans l'instantané et via
  `renderer_diagnostics()`, viewport et export toujours fonctionnels en repli CPU.
- `core/imagin-app/src/actor.rs` : diagnostic lisible via l'acteur (`NullRenderer` → `Null`).
- `core/imagin-app/tests/architecture.rs` : `imagin-render-gpu` autorisé comme dépendance
  optionnelle du pont.
- Dart : `ui/test/m9_gpu_test.dart` (diagnostic MockSession, résumés, port zéro-copie sans
  canal) et `ui/test/ffi_session_test.dart` (diagnostic réel FfiSession + viewport + repli).
- Script de contrôle : `./tools/check_gpu_integration.sh`.

Limites assumées : la branche `m9-gpu-core` n'est pas présente dans ce worktree, donc
`cargo check --features gpu` échoue encore sur l'absence de `GpuRenderer` ; aucun rendu GPU réel
ni mesure d'appareil Android n'est validé ici. Le CPU par défaut et ses tests existants restent
la référence.
