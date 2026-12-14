# ImagIN — Architecture

> Cœur **hexagonal en Rust**, UI **Flutter**, une seule source de vérité pour le rendu.
> Ce document fige les invariants ; les détails évoluent par ADR.

---

## 1. Vue d'ensemble

```
┌─────────────────────────────── Android / macOS ───────────────────────────────┐
│                                                                               │
│  ┌───────────────────────────── Flutter (UI) ──────────────────────────────┐   │
│  │  features/  canvas · layers · tools · adjustments · export · settings   │   │
│  │  core/      design system · navigation · DI · i18n                      │   │
│  │  (aucune logique métier, aucun pixel calculé)                            │   │
│  └───────────────▲──────────────────────────────┬──────────────────────────┘   │
│                  │ événements (stream)          │ commandes (intent)            │
│  ┌───────────────┴──────────────────────────────▼──────────────────────────┐   │
│  │                        imagin-ffi (pont, DTO, erreurs)                   │   │
│  └───────────────▲──────────────────────────────┬──────────────────────────┘   │
│                  │ Frame {tiles, dirty rect}    │ Command                    │
│  ┌───────────────┴──────────────────────────────▼──────────────────────────┐   │
│  │  imagin-app — cas d'usage, ports, SessionActor, bus de commandes        │   │
│  └───────▲──────────────▲───────────────▲──────────────▲───────────────────┘   │
│          │              │               │              │                       │
│  ┌───────┴────┐ ┌───────┴─────┐ ┌───────┴──────┐ ┌─────┴────────┐              │
│  │imagin-core │ │render-cpu   │ │   imagin-io  │ │ imagin-color │              │
│  │ (domaine)  │ │render-gpu   │ │ codecs/RAW   │ │ ICC, LUT     │              │
│  └────────────┘ └─────────────┘ └──────────────┘ └──────────────┘              │
│                        └────────── imagin-ml (ONNX) ───────────┘              │
└───────────────────────────────────────────────────────────────────────────────┘
```

Règles de dépendance (vérifiées en CI par `cargo-deny` + un test d'architecture) :

- `imagin-core` : **zéro dépendance** à l'OS, au GPU, au FS, au temps. Pur, testable, `no_std`-compatible si possible.
- `imagin-app` dépend de `core` uniquement + définit les **ports** (traits).
- Les adaptateurs (`render-*`, `io`, `color`, `ml`) dépendent de `app` (pour implémenter les ports) et de leurs bibliothèques tierces.
- `imagin-ffi` est le seul crate à parler à Dart ; il ne contient aucune règle métier.

---

## 2. Crates

| Crate | Rôle | Dépendances clés |
|---|---|---|
| `imagin-core` | Document, calques, tuiles, blending, historique, géométrie, sélections, pinceau/gomme, recadrage, transformations, pipeline de rendu (description) | aucune (éventuellement `glam`, `smallvec`) |
| `imagin-app` | Cas d'usage (open, edit, export), ports, `SessionActor`, undo/redo transactionnel, recettes | `core`, `thiserror` |
| `imagin-render-cpu` | Rendu de référence déterministe, rasterisation vectorielle, texte, effets | `tiny-skia`, `cosmic-text`, `swash`, `lyon`, `rayon` |
| `imagin-render-gpu` | Viewport temps réel, composition par passes | `wgpu`, `bytemuck` |
| `imagin-io` | Décodage/encodage (JPEG, PNG, WebP, TIFF, HEIC), EXIF, conteneur `.imgn` | `image`, `zune-*`, `zip`, `kamadak-exif`, `serde` |
| `imagin-color` | Profils ICC, conversions, LUT 3D, ΔE00 | `lcms2` |
| `imagin-ml` | Super-résolution, débruitage, segmentation | `ort` (ONNX Runtime Mobile), *feature-gated* |
| `imagin-ffi` | API Dart, DTO, mapping d'erreurs, frames | `flutter_rust_bridge` |
| `imagin-bench` | Mesures de latence reproductibles (std) ; criterion et goldens en M3/M9 | aucune (std) |

---

## 3. Domaine (`imagin-core`)

### 3.1 Modèle

Deux représentations coopèrent (ADR-0018) :

- la **vue aplatie** `Vec<Layer>` reste la vérité de l'interface (ordre du panneau,
  `depth`, identifiants, historique) — c'est elle que le pont expose à Flutter ;
- le **modèle de rendu** `DocModel` est un arbre immuable dérivé de cette vue,
  consommé par le compositeur.

```rust
// imagin-core::tree — modèle de rendu (M3)
pub struct DocModel {
    pub width: u32, pub height: u32,             // canevas de sortie effectif
    pub source_width: u32, pub source_height: u32, // espace des tuiles sources
    pub view: Affine,                            // sortie → source (recadrage/redressement)
    pub root: LayerNode,                         // groupe implicite, traversant
    pub revision: u64,                           // change si le rendu change
}

pub struct LayerNode {
    pub id: NodeId,
    pub kind: NodeKind,              // Raster | Group | Text | Adjustment
    pub name: String, pub subtitle: Option<String>,
    pub visible: bool, pub locked: bool, pub expanded: bool,
    pub opacity: f32,                // [0,1]
    pub blend: BlendMode,            // 27 modes documentés
    pub transform: Affine,           // libre : translation, échelle, rotation, miroir
    pub content: LayerContent,       // Empty | Raster(Arc<TileGrid>)
    pub mask: Option<Arc<TileGrid>>,
    pub children: Vec<LayerNode>,    // ordre d'affichage (haut → bas)
}

pub struct ContentMap {              // contenu raster par identifiant de calque
    layers: BTreeMap<NodeId, LayerContent>,
    masks:  BTreeMap<NodeId, Arc<TileGrid>>,
}
```

```rust
// imagin-core::tile — stockage (M3, ADR-0007)
pub struct Tile { /* RGBA8 sRGB droit, 256×256 = 256 Kio */ }
pub struct TileGrid { /* grille creuse BTreeMap<TileId, Arc<Tile>> */ }
pub struct DirtyRegion { /* rectangles sales fusionnés, bornés à 64 */ }
pub struct LruCache<K, V> { /* budget d'octets, éviction déterministe */ }
```

Invariants :

- **Non destructif par défaut** : réglages, effets et styles sont des propriétés/calques, jamais des
  pixels écrasés, tant que l'utilisateur ne rastérise pas explicitement.
- **COW** : les `TileGrid` sont partagés (`Arc<Tile>`) et clonés à l'écriture ; un undo n'est qu'un pointeur.
- **Coordonnées** : document en pixels, `f32`, origine haut-gauche ; les opérations de couleur
  s'exécutent en **linéaire prémultiplié**. Le stockage est en sRGB 8 bits, converti au
  moment de la composition (tables déterministes).
- **Modes de fusion** : les 27 libellés du catalogue sont implémentés par
  `imagin_core::blend::BlendMode` selon le modèle W3C + PDF ; `PassThrough` ne
  concerne que les groupes.
- **Groupes** : composés isolément dès qu'ils portent une opacité, un masque ou
  un mode autre que `Normal`/`Traversant` ; sinon les enfants sont composés
  directement sur le fond (source-over associatif).

### 3.2 Historique

```rust
// imagin-core::undo (M3, ADR-0017)
pub struct DocHistory<T> { /* instantanés + index + profondeur + budget octets */ }
impl<T> DocHistory<T> {
    pub fn push(&mut self, entry: HistoryEntry, state: T, delta_bytes: usize);
    pub fn begin_gesture(&mut self, id: u64, entry: HistoryEntry, state: T, delta: usize);
    pub fn update_gesture(&mut self, id: u64, state: T, delta: usize) -> bool;
    pub fn undo(&mut self) -> Option<&T>;
    pub fn redo(&mut self) -> Option<&T>;
    pub fn jump(&mut self, index: i64) -> Result<&T, CoreError>;
}
```

- Historique par **instantanés COW** : l'état documentaire (`layers`, `applied`,
  `controls`, `content`) est cloné, les tuiles sont partagées par `Arc`.
  `delta_bytes` mesure les tuiles réellement nouvelles ; la pile est bornée par
  la profondeur préférentielle **et** un budget d'octets (512 Mio par défaut),
  sans jamais supprimer l'état courant.
- Les gestes continus (trait de pinceau, slider) sont **coalescés** : une seule
  entrée, mise à jour à chaque échantillon (`begin_gesture`/`update_gesture`).
  L'état sauvegardé inclut aussi la **sélection active** et le **recadrage**
  (`CropSpec`), ce qui rend les opérations M4 réversibles.
- Étiquettes et index conservent la sémantique M1 (troncature du futur,
  `setDepth` sans troncature immédiate, index `-1` si vide).
- Journal JSONL facultatif (`history.jsonl`) pour la reprise après crash (M6).

### 3.3 Outils (machines à états)

Chaque outil est une machine à états pure, indépendante de l'UI :

```rust
pub trait Tool {
    fn begin(&mut self, input: InputEvent, doc: &DocumentView) -> Vec<DocCommand>;
    fn update(&mut self, input: InputEvent) -> Vec<DocCommand>;
    fn end(&mut self) -> Option<DocCommand>;
    fn overlay(&self) -> Overlay;   // marching ants, poignées, guides
}
```

Cela rend les outils testables sans UI et identiques sur Android et macOS.

**M4** matérialise ces principes avec des modules purs :

- `imagin_core::selection` : masque `TileGrid` creux (couverture dans le canal
  `r`, tuile absente = 0), primitives rectangle/ellipse/lasso/polygone/baguette
  magique/plage de couleurs, combinaisons, inversion, feather, grow/shrink,
  résumé bornes/couverture ;
- `imagin_core::paint` : `BrushSettings`, `PointerSample`, `PaintStroke` —
  accumulation par trait (opacité plafonnée, flux par touche), espacement,
  dureté, pression, inclinaison, stabilisation, gomme, sélection, fusion ;
  `base` immuable et `target` COW, rectangles sales bornés aux touches ;
- `imagin_core::crop` : `CropSpec` (fenêtre + angle), transformation
  sortie→source, composition de recadrages, bornage ;
- `SessionState` orchestre les gestes (`BeginStroke`/`UpdateStroke`/`EndStroke`)
  avec `DocHistory::begin_gesture`/`update_gesture`/`end_gesture` : un trait =
  une entrée d'historique, une seule révision de rendu par échantillon.

---

## 4. Ports (`imagin-app`)

```rust
pub trait DocumentStore  { fn load(&self, src: Source) -> Result<Document>; fn save(&self, d: &Document) -> Result<()>; }
pub trait ImageCodec     { fn decode(&self, bytes: &[u8]) -> Result<DecodedImage>; fn encode(&self, img: &Image, fmt: Format) -> Result<Vec<u8>>; }
pub trait ColorEngine    { fn profile(&self, id: ProfileId) -> Result<IccProfile>; fn transform(&self, img: &mut Image, to: ProfileId) -> Result<()>; }
pub trait Renderer       { fn render(&self, req: RenderRequest) -> Result<Frame>; }
pub trait MlEngine       { fn upscale(&self, img: &Image, factor: u8) -> Result<Image>; fn segment(&self, img: &Image) -> Result<Mask>; }
pub trait Clipboard      { fn read_image(&self) -> Option<Image>; fn write_image(&self, img: &Image); }
pub trait ThumbnailStore { fn put(&self, id: DocumentId, png: &[u8]) -> Result<()>; }
pub trait Clock          { fn now(&self) -> Instant; }
```

Les tests d'intégration utilisent des doubles (`InMemoryStore`, `FakeMlEngine`) ; l'app Flutter ne teste
que l'adaptateur FFI.

---

## 5. Session et concurrence

```
Flutter isolate (UI) ──commandes typées──▶ SessionHandle (imagin-ffi)
        ▲                                      │
        │ stream d'événements (coalescés)      ▼
        └──────────────────────── SessionActor (1 thread « imagin-session », possède l'état)
                                               │
                                               ├─ cache d'instantané (Arc<Mutex<Snapshot>>)
                                               ├─ rayon pool : opérations par tuile (M3+)
                                               ├─ render thread : frames du viewport (M3+)
                                               └─ io thread : décodage/encodage, disque (M6+)
```

- **Un seul propriétaire** de l'état (document, calques, historique, préférences) : le thread
  `imagin-session`. Aucun verrou sur le modèle ; la concurrence est dans les opérations.
- **Canal FIFO** (`mpsc`) : les commandes arrivent dans l'ordre. `SessionActor` vide le canal
  par lot (`try_recv`), applique les commandes, puis émet **un seul événement par lot** avec la
  dernière nature de changement et l'instantané final (voir ADR-0016).
- **Lecture du cache** : le dernier instantané est publié dans un cache partagé ; `snapshot()`
  ne passe pas par l'acteur et ne consomme pas d'événement. Le mutex du handle est brièvement
  tenu, y compris pendant qu'une commande est en cours.
- Toute commande **appliquée avec succès** incrémente `generation: u64` ; une commande refusée
  (erreur typée) ne produit ni incrément ni événement. Un événement plus ancien que l'état
  courant est ignoré côté Dart.
- **Commandes hors du thread UI** : les mutations et l'export sont `async` ; `dispatch`
  s'exécute sur un thread de travail et attend la réponse de l'acteur. `listen`, `snapshot`,
  `shutdown` et `api_version` sont **synchrones** : `listen` enregistre le puits, `snapshot`
  lit le cache, `shutdown` arrête l'acteur. En M2 ces appels durent moins d'une milliseconde ;
  M3/M6 devront les rendre non bloquants pour les opérations longues (rendu, export).
- `FfiSession` (Dart) enfile les commandes dans une `Future` chaînée : le pool de threads du
  pont peut exécuter deux appels concurrents dans le désordre, la file rétablit l'ordre
  observable avant l'envoi.
- Budget : aller-retour commande → instantané **< 16 ms**, mesuré sans interface par
  `imagin-bench` (`cargo run -p imagin-bench --bin latency -- 1000`).
- **Viewport (M3)** : le renderer (`imagin-render-cpu::CpuRenderer`) est possédé par
  le thread de session. Dart demande une frame (`requestViewport`) ; l'acteur
  génère à la demande le contenu de démonstration manquant, consomme les zones
  sales accumulées, compose en parallèle les tuiles absentes du cache puis
  rééchantillonne au plus proche voisin à la taille de l'écran. La frame porte
  sa révision et ses rectangles sales.
- Le rendu ne bloque jamais l'interface : `requestViewport` est asynchrone côté
  Dart et la file de commandes reste FIFO. Le coalescing temporel des demandes
  est assuré côté Flutter (anti-rebond de 90 ms pour pan/zoom, ramené à 8 ms
  pendant un trait de pinceau) ; l'acteur coalesce déjà les lots de commandes.
- **Instantané M4** : en plus des propriétés M1–M3, il expose `render_revision`
  (pour déclencher une frame pendant un geste sans nouvelle entrée
  d'historique), `foreground_color` (ARGB), `selection` (bornes + couverture) et
  `crop` (recadrage actif). Les calques exposent leur `transform` affine.

---

## 6. Contrat FFI

Surface générée par `flutter_rust_bridge` v2 (2.13), épinglée et documentée par ADR-0001 :

```dart
// Extrait de ui/lib/src/rust/api/engine.dart (généré par FRB 2.13).
abstract class SessionHandle implements RustOpaqueInterface {
  Future<void> createDocument({required NewDocumentSpecDto spec});
  Future<void> setLayerOpacity({required String id, required double value});
  Future<void> undo();
  Stream<SessionEventDto> listen();
  Future<ExportResultDto> export_({required ExportSettingsDto settings});
  SessionSnapshotDto snapshot();   // lecture du cache, synchrone
  Future<FrameDto> requestViewport({required ViewportRequestDto request});
  // M4 : sélections, pinceau, recadrage, transformations
  Future<void> selectRectangle(...); Future<void> magicWand(...);
  Future<void> beginStroke(...); Future<void> endStroke();
  Future<void> applyCrop(...); Future<void> setLayerTransform(...);
  void shutdown();
}

Future<SessionHandle> createSession();
```

- **Handle opaque** : `SessionHandle` possède l'acteur ; Dart ne voit ni `SessionState` ni les
  types du domaine. Un handle par document.
- **Une méthode typée par intention**, en correspondance 1:1 avec `ImaginSession` (gelé en M1).
  Pas de `dispatch(ImaginCommand)` générique : l'écart avec l'esquisse initiale de ce document
  est assumé et justifié dans ADR-0001.
- **Ordre côté Dart** : `FfiSession` sérialise les commandes dans une file de `Future`s avant
  de les envoyer au handle, car le pool de threads du pont ne garantit pas l'ordre d'exécution
  des appels concurrents. L'acteur garantit ensuite l'ordre FIFO de son canal.
- **DTO plats au boundary** : structs de transfert (`SessionSnapshotDto`, `LayerDto`,
  `HistoryEntryDto`, `ControlEntryDto`…) avec `String`/`u32`/`f64`/`bool` et enums miroir.
  Pas de traits exposés, pas de `freezed`. Le mapping domaine → DTO vit dans `imagin-ffi` ;
  `FfiSession` (Dart) adapte l'instantané à la surface synchrone de `ImaginSession`.
- **Événements** : `SessionEventDto { generation, kind, snapshot }`. L'instantané est complet
  pour l'instant (quelques Ko), coalescé par l'acteur ; les deltas viendront avec le document
  de M3.
- **Erreurs** : `ImaginError { code, message, detail? }` (miroir de `SessionError`) est généré
  en classe Dart `ImaginError implements FrbException` ; codes stables (`no_document`,
  `invalid_history_index`, `session_closed`…). Aucun `panic!` ne doit traverser la frontière :
  FRB convertit les panics en erreurs via `catch_unwind`, ce qui exige de **conserver
  `panic = "unwind"` en release** (le profil de build ne force pas `abort`).
- **Versionnage** : `api_version()` (constante `0.4.1`) et garde-fou au démarrage ; refus
  explicite si le Dart généré et la bibliothèque native divergent.
- **Frames (M3)** : `requestViewport(ViewportRequestDto) → FrameDto`.
  `ViewportRequestDto { x, y, width, height, out_width, out_height }` exprime la
  fenêtre en pixels du document ; `FrameDto { width, height, pixels (RGBA8
  droit), revision, generation, dirty }` renvoie une image bornée par la taille
  de l'écran. Une copie par frame est assumée ; le chemin zéro-copie
  (`SurfaceTexture`/`wgpu`) est étudié en M8.
- **Outils M4** : commandes typées `selectRectangle/selectEllipse/selectLasso/
  selectPolygon/magicWand/colorRangeSelect/invertSelection/featherSelection/
  growSelection/shrinkSelection/clearSelection/maskFromSelection`,
  `setForegroundColor`, `beginStroke/updateStroke/endStroke/cancelStroke`,
  `applyCrop/clearCrop`, `setLayerTransform/translateLayer/flipLayer/
  rotateLayer/resetLayerTransform`. Types plats associés : `PointDto`,
  `TransformDto`, `SelectionInfoDto`, `CropInfoDto` ; `LayerDto` porte
  `transform` ; `EventKindDto` ajoute `Content` et `Selection`.

---

## 7. Rendu

### 7.1 Deux moteurs, une description

Le domaine produit un **plan de rendu** (`RenderRequest` → liste de calques, opacité, masques,
opérations) ; deux adaptateurs le consomment :

| | CPU (`tiny-skia`) | GPU (`wgpu`) |
|---|---|---|
| Rôle | vérité, goldens, export, appareils sans GPU utile | viewport interactif |
| Précision | f32 linéaire, déterministe | f16/f32 selon backend, tolérance ΔE |
| Parallélisme | par tuile, `rayon` | par passe, compute/fragment |
| Utilisé par | tests, export, ML fallback | pan/zoom, pinceau, sliders |

Test de cohérence : à chaque jalon, un test compare CPU vs GPU sur 20 documents et impose
ΔE00 ≤ 1,0 (sinon le GPU est désactivé pour l'opérateur concerné).

### 7.2 Transport des frames vers Flutter

- **MVP** : Rust écrit des tuiles RGBA dans un buffer ; Dart crée un `ui.Image` via
  `ImmutableBuffer.fromUint8List` + `ImageDescriptor.raw` (une copie, tuiles sales uniquement).
- **M8** : chemin zéro-copie — `SurfaceTexture`/`ImageReader` + `wgpu` (Vulkan externe) exposé par
  `TextureRegistry` ; repli sur `AHardwareBuffer`/GLES si non supporté.
- Le canevas Flutter ne fait **jamais** de composition de calques lui-même ; il affiche et gère les
  gestes (hit-testing délégué au cœur pour les poignées).

### 7.2 bis Composition CPU de M3

- `imagin_core::render::compose_tile(doc, tile)` : fonction **pure** qui compose
  une tuile 256² (parcours bas → haut, groupes isolés, masques, opacité, modes
  de fusion) et la convertit en RGBA8. C'est la vérité partagée par les tests,
  les goldens et le viewport.
- `imagin-render-cpu::CpuRenderer` : parallélise les tuiles avec `rayon`, met en
  cache les tuiles composées (LRU versionné par `DocModel.revision`),
  n'invalide que les rectangles sales et rééchantillonne le viewport.
- `imagin_core::render::compose_document` : composition séquentielle 1:1 pour
  les goldens et l'export.
- **M4** : `DocModel.view` (sortie → source) applique le recadrage/redressement
  non destructif ; la transformation d'un calque est échantillonnée en
  **bilinéaire** dans l'espace linéaire prémultiplié (chemin exact conservé pour
  identité/translation entière, donc goldens M3 inchangés). Les masques de
  calque suivent la transformation ; les masques de groupe suivent la vue.
- Métriques de comparaison dans `imagin_core::metrics` (SSIM, ΔE00, PSNR), sans
  dépendance.

### 7.3 Texte et vecteurs

`cosmic-text` (façonnage, BiDi, shaping) + `swash` (rasterisation glyphes) + `lyon` (tessellation).
Polices : embarquées sous licence OFL + polices système via un port `FontProvider`.
Rendu texte CPU = référence ; le GPU réutilise les glyphes en atlas.

---

## 8. Persistance

### 8.1 Format natif `.imgn`

Conteneur ZIP64, manifeste lisible, sans aucune parenté avec `.pxd` :

```
manifest.json          # schema_version, canvas, color, layer tree, recipes, assets
layers/<id>/tiles.json # index des tuiles + rects
layers/<id>/<tx>_<ty>.webp   # lossless, ou .imgnr brut si > 16 bits
masks/<id>.png
paths/<id>.json
fonts/manifest.json    # polices référencées (jamais embarquées si licence l'interdit)
thumb.png
history.jsonl          # optionnel, journal de reprise
```

- Écriture **atomique** : fichier temporaire + `fsync` + `rename`.
- Version de schéma `MAJOR.MINOR` ; migration explicite, refus si `MAJOR` inconnu.
- Autosave : toutes les 60 s ou 50 commandes, dans un journal séparé.

### 8.2 Import/export

| Format | v1 | Notes |
|---|---|---|
| PNG, JPEG, WebP | ✅ | ICC, EXIF, orientation |
| TIFF, HEIC | ✅ lecture, TIFF écriture | via codecs système si besoin |
| PSD | V2 (lecture), V2 (écriture) | spécification Adobe publique ; groupes, calques raster |
| SVG / PDF | V2 | import vectoriel, export PDF via `printpdf` |
| RAW | optionnel | adaptateur `rawler`, hors chemin critique |
| AI / EPS | hors périmètre | dépendance externe lourde (Ghostscript) |

---

## 9. Flutter

```
lib/
  core/        theme, tokens, routing, di, l10n, platform
  features/
    canvas/    viewport, gestures, overlays, texture binding
    layers/    arbre, réordonnancement, propriétés
    tools/     barre contextuelle par outil, options
    adjustments/ panneaux générés depuis un descripteur Rust
    color/     pipette, nuancier, profils
    export/    formats, presets, partage
    settings/
  ui/          composants réutilisables (sliders, chips, bottom sheets)
```

### Disposition : canevas plein cadre + panneaux flottants

```
┌──────────────────────────────────────────────────────────────┐
│  en-tête bord à bord (barre d'état + document), bord franc   │
│ ┌──────────────────────────────────────────────────────────┐ │
│ │            canevas plein cadre (aucun panneau à gauche)  │ │
│ └──────────────────────────────────────────────────────────┘ │
│                    ┌────────────────────────┐  ┌───────────┐ │
│                    │ panneau flottant unique│  │ rail      │ │
│                    │ (outils/calques/…)     │  │ d'outils  │ │
│                    └────────────────────────┘  └───────────┘ │
│ ┌──────────────┐                              ┌───────────┐  │
│ │ calques      │        canevas plein cadre   │ réglages  │  │
│ │ (verre,      │        (rendu Rust,          │ (verre)   │  │
│ │  fermable)   │         gestes tactiles)     │           │  │
│ └──────────────┘                              └───────────┘  │
│                              rail d'outils + panneaux (verre)│
└──────────────────────────────────────────────────────────────┘
```

- Le canevas est **plein cadre** ; le chrome (barres, panneaux, rail, dock) flotte au-dessus.
- `GlassPanel` = `ClipRRect` + `BackdropFilter` + teinte + liseré + ombre. Un filtre par panneau
  visible ; `GlassPanel.blurOverride = 0` désactive le flou (accessibilité, appareil faible).
- L'en-tête est **bord à bord et à une rangée** : barre d'état Android, nom du fichier,
  historique, **indicateur de zoom dynamique** (`CanvasZoom`, pincement temps réel + menu), menu. Bord inférieur franc. Les barres système sont transparentes
  (`SystemUiMode.edgeToEdge`), les marges viennent de `MediaQuery`.
- **Un seul panneau flottant**, toujours à droite, à gauche du rail : même position, même largeur
  (`clamp(34 %, 240, 340)`), même hauteur (sous l'en-tête → bas de l'écran), même habillage.
- Il accueille **tous** les contenus : réglages de l'outil (par défaut), calques, ajustements,
  effets, couleur, historique, bibliothèque, plus. Un seul à la fois ; le rail ouvre, re-taper ou
  la croix ferme. Aucun panneau à gauche : le canevas est plein largeur.
- Plus de dock : les panneaux se lancent depuis le **rail d'outils** (zone fixe en bas du rail) —
  Calques, Réglages, Effets, Couleur, Plus. Le rail reste visible quand un panneau est ouvert.
  Sur téléphone, un seul panneau flottant à la fois, arrêté à gauche du rail.
- Les pastilles du canevas (zoom, informations) sont décalées des panneaux par `leftInset`,
  `rightInset`, `bottomInset` : le canevas n'est jamais rétréci.
- Les règles/grid sont désactivées par défaut (masquées par le chrome) mais restent disponibles.
- Voir `docs/adr/0009-panneaux-flottants.md`.

- **Canevas (M3)** : le canevas demande une frame au cœur
  (`ImaginSession.requestViewport`) et affiche l'image RGBA composée par Rust
  (`CanvasFrame` décodée en `ui.Image`). La demande est anti-rebondie (80–120 ms)
  et bornée à la taille de l'écran (2 048 px max sur le grand côté). Sans frame
  (double de test `MockSession`, web, macOS sans build), le canevas retombe sur
  l'illustration procédurale de M1, à l'identique — les captures de référence
  restent donc stables.
- **Canevas M4** : avec le cœur Rust, un doigt agit avec l'outil actif
  (pinceau/gomme avec pression et inclinaison stylet, sélections par
  glissement/lasso/polygone/baguette, recadrage avec grille et redressement,
  déplacement de calque) ; deux doigts pan/zoom. Un `Listener` brut reçoit les
  événements pointeur (pression/inclinaison) ; les aperçus de sélection, de
  lasso, de recadrage et le curseur pinceau sont peints localement. Le double
  local `MockSession` conserve le comportement M1 (pan/zoom au glissement) pour
  les tests et captures.
- **Panneaux générés par descripteur** : Rust expose la liste des paramètres d'un réglage
  (`nom, type, min, max, défaut, pas, unité`) ; Flutter construit l'UI. ⇒ ajouter un réglage
  ne demande aucun code UI.
- État : `Riverpod` (ou `Bloc`) côté présentation ; l'état métier vit dans Rust, jamais dupliqué.
- Aucun calcul d'image en Dart. Aucun `CustomPainter` pour la composition raster.
- Accessibilité et cibles tactiles ≥ 48 dp ; thème sombre par défaut.

---

## 10. Décisions consignées

| ADR | Décision |
|---|---|
| 0001 | Pont : `flutter_rust_bridge` v2 |
| 0002 | Rendu : CPU déterministe = vérité, GPU = viewport (M8) |
| 0003 | Couleur : linéaire f32 prémultiplié, ICC `lcms2`, P3 si l'écran le permet |
| 0004 | Persistance : conteneur ZIP `.imgn`, manifeste versionné |
| 0005 | ML : ONNX Runtime Mobile, modèles optionnels, licence permissive |
| 0006 | Texte : `cosmic-text` + `swash` |
| 0007 | Tuiles 256×256 + cache LRU, dirty-rect (M3) |
| 0017 | Historique par instantanés COW, gestes coalescés (M3) |
| 0018 | Modèle de rendu dérivé de la vue aplatie (M3) |
| 0019 | Sélections en tuiles, masques et cycle de vie du contenu (M4) |
| 0020 | Moteur de pinceau pur et transactions de geste (M4) |
| 0021 | Recadrage par vue affine et transformations bilinéaires (M4) |

Chaque ADR suit `docs/adr/0000-template.md` : contexte, options, décision, conséquences, réversibilité.

---

## 11. Tests

| Niveau | Outil | Portée |
|---|---|---|
| Unitaire domaine | `cargo test` | blending, historique, géométrie, outils |
| Golden images | `tests/golden` + SSIM/ΔE00 | corpus M3 (12) + sélection, pinceau, recadrage, transformation (4 M4) |
| Outils M4 | `imagin-app/tests/m4_tools.rs` + tests FFI/Flutter | sélections, gestes, recadrage, transformations, masques, canevas |
| Composition | `imagin-render-cpu` tests | 27 modes, groupes, masques, tuiles, viewport |
| Performance | `compose_bench` + `stroke_bench` (release) | 8 calques 12 MP < 120 ms ; trait 2048² < 8,33 ms/échantillon (120 Hz) |
| Architecture | test dédié | règles de dépendance entre crates |
| FFI | `flutter test` + intégration Dart | contrat, erreurs, streams |
| UI | goldens Flutter + tests d'interaction | écrans, gestes |
| Performance | `criterion`, Perfetto | budgets §6 |
| Robustesse | `cargo fuzz` | décodeurs d'images, parseur `.imgn` |
