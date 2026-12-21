# Pixelity — Architecture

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
│  │                        pixelity-ffi (pont, DTO, erreurs)                   │   │
│  └───────────────▲──────────────────────────────┬──────────────────────────┘   │
│                  │ Frame {tiles, dirty rect}    │ Command                    │
│  ┌───────────────┴──────────────────────────────▼──────────────────────────┐   │
│  │  pixelity-app — cas d'usage, ports, SessionActor, bus de commandes        │   │
│  └───────▲──────────────▲───────────────▲──────────────▲───────────────────┘   │
│          │              │               │              │                       │
│  ┌───────┴────┐ ┌───────┴─────┐ ┌───────┴──────┐ ┌─────┴────────┐              │
│  │pixelity-core │ │render-cpu   │ │   pixelity-io  │ │ pixelity-color │              │
│  │ (domaine)  │ │render-gpu   │ │ codecs/RAW   │ │ ICC, LUT     │              │
│  └────────────┘ └─────────────┘ └──────────────┘ └──────────────┘              │
└───────────────────────────────────────────────────────────────────────────────┘
```

Règles de dépendance (vérifiées en CI par `cargo-deny` + un test d'architecture) :

- `pixelity-core` : **zéro dépendance** à l'OS, au GPU, au FS, au temps. Pur, testable, `no_std`-compatible si possible.
- `pixelity-app` dépend de `core` uniquement + définit les **ports** (traits).
- Les adaptateurs (`render-*`, `io`, `color`) dépendent de `app` (pour implémenter les ports) et de leurs bibliothèques tierces.
- `pixelity-ffi` est le seul crate à parler à Dart ; il ne contient aucune règle métier.

---

## 2. Crates

| Crate | Rôle | Dépendances clés |
|---|---|---|
| `pixelity-core` | Document, calques, tuiles, blending, historique, géométrie, sélections, pinceau/gomme, recadrage, transformations, **profils couleur purs, réglages, histogramme**, pipeline de rendu (description) | aucune (éventuellement `glam`, `smallvec`) |
| `pixelity-app` | Cas d'usage (open, edit, export), ports (dont `DocumentJournal`), `SessionArchive` (M6), `SessionActor`, undo/redo transactionnel, recettes, commandes M5/M6 (`OpenArchive`, journal, réglages avec contrôles, avant/après, profil, histogramme) | `core`, `thiserror` |
| `pixelity-render-cpu` | Rendu de référence déterministe, rasterisation vectorielle, texte, styles, effets, 24 goldens (12 M3 + 4 M4 + 8 M5), benchmarks composition/trait/réglages | `tiny-skia`, `cosmic-text`, `swash`, `lyon`, `rayon` |
| `pixelity-render-gpu` | Viewport temps réel `wgpu` (calques, masques, groupes, 27 modes de fusion, réglages ponctuels, effets/texte/vecteur/styles), surface Android, diagnostics et repli hôte | `wgpu`, `bytemuck` |
| `pixelity-io` | **Codecs réels** PNG/JPEG/WebP/TIFF (`image = 0.25.8`), HEIC en lecture (`heif-oxide`), EXIF/orientation/DPI/ICC, conteneur `.imgn` 1.0 (ZIP/DEFLATE déterministe, `.imgnr`), WAL `WalJournal` (M6) | `image`, `heif-oxide`, `kamadak-exif`, `zip = 9.9`, `crc32fast`, `serde`, `serde_json` |
| `pixelity-color` | **Profils ICC, conversions RGBA8 via `lcms2`, validation ΔE00** (M5) ; LUT 3D différée (non livrée en M6) | `lcms2` |
| `pixelity-ffi` | API Dart (contrat **0.7.0**), DTO, mapping d'erreurs, frames, histogramme, export réel, `.imgn`, ouverture d'octets, stockage/reprise WAL, **sélection GPU, diagnostic renderer, présentation directe zéro-copie Android** (feature `gpu` active par défaut) | `flutter_rust_bridge`, `pixelity-io`, `pixelity-color`, `pixelity-render-gpu` (optionnel, défaut) |
| `pixelity-bench` | Mesures de latence reproductibles (std) ; campagnes M9 (`pixelity-bench/m9`, `gpu_drag`) | aucune (std) |

---

## 3. Domaine (`pixelity-core`)

### 3.1 Modèle

Deux représentations coopèrent (ADR-0018) :

- la **vue aplatie** `Vec<Layer>` reste la vérité de l'interface (ordre du panneau,
  `depth`, identifiants, historique) — c'est elle que le pont expose à Flutter ;
- le **modèle de rendu** `DocModel` est un arbre immuable dérivé de cette vue,
  consommé par le compositeur.

```rust
// pixelity-core::tree — modèle de rendu (M3)
pub struct DocModel {
    pub width: u32, pub height: u32,             // canevas de sortie effectif
    pub source_width: u32, pub source_height: u32, // espace des tuiles sources
    pub view: Affine,                            // sortie → source (recadrage/redressement)
    pub profile: ColorProfile,                   // profil d'interprétation des tuiles (M5)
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
    pub adjustment: Option<AdjustmentOp>, // opérateur résolu (M5, NodeKind::Adjustment)
    pub children: Vec<LayerNode>,    // ordre d'affichage (haut → bas)
}

pub struct ContentMap {              // contenu raster par identifiant de calque
    layers: BTreeMap<NodeId, LayerContent>,
    masks:  BTreeMap<NodeId, Arc<TileGrid>>,
}
```

```rust
// pixelity-core::tile — stockage (M3, ADR-0007)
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
  `pixelity_core::blend::BlendMode` selon le modèle W3C + PDF ; `PassThrough` ne
  concerne que les groupes.
- **Groupes** : composés isolément dès qu'ils portent une opacité, un masque ou
  un mode autre que `Normal`/`Traversant` ; sinon les enfants sont composés
  directement sur le fond (source-over associatif).

### 3.2 Historique

```rust
// pixelity-core::undo (M3, ADR-0017)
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
- Reprise après crash (M6) : portée par le **WAL séparé** (`DocumentJournal`/`WalJournal`, ADR-0027), pas par `history.jsonl` — la pile undo/redo n'est pas sérialisée dans `.imgn` ni dans le WAL.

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

- `pixelity_core::selection` : masque `TileGrid` creux (couverture dans le canal
  `r`, tuile absente = 0), primitives rectangle/ellipse/lasso/polygone/baguette
  magique/plage de couleurs, combinaisons, inversion, feather, grow/shrink,
  résumé bornes/couverture ;
- `pixelity_core::paint` : `BrushSettings`, `PointerSample`, `PaintStroke` —
  accumulation par trait (opacité plafonnée, flux par touche), espacement,
  dureté, pression, inclinaison, stabilisation, gomme, sélection, fusion ;
  `base` immuable et `target` COW, rectangles sales bornés aux touches ;
- `pixelity_core::crop` : `CropSpec` (fenêtre + angle), transformation
  sortie→source, composition de recadrages, bornage ;
- `SessionState` orchestre les gestes (`BeginStroke`/`UpdateStroke`/`EndStroke`)
  avec `DocHistory::begin_gesture`/`update_gesture`/`end_gesture` : un trait =
  une entrée d'historique, une seule révision de rendu par échantillon.

**M5** ajoute les modules purs de couleur, de réglages et d'histogramme
(ADR-0022, ADR-0023, ADR-0024) :

- `pixelity_core::color` : `ColorProfile` (sRGB, Display P3, Adobe RGB,
  ProPhoto RGB, Niveaux de gris) avec primaires, blanc, transferts et matrices
  3×3 purs (adaptation Bradford D50→D65 pour ProPhoto) ; `decode_rgb_to_linear_srgb`
  et `encode_rgb_from_linear_srgb` composent linéarisation, `RGB → XYZ → linéaire
  sRGB D65` et chemin inverse ; le profil sRGB réutilise les tables M3 exactes ;
  l'encodage borne `[0,1]` (écrêtage du gamut sRGB de sortie).
- `pixelity_core::adjustment_descriptors` / `adjustments` : les 18 descripteurs du
  catalogue UI (plages, défauts, pas, choix, actions), `AdjustmentOp::resolve`
  depuis `AdjustmentInfo`, `ControlStore` et propriétaire `adj:<instance>`,
  `is_neutral`, `apply_buffer`/`apply_pixel` ; opérateurs ponctuels et spatiaux,
  alpha préservé sauf inversion du canal `Alpha`, identités strictes pour `lut`,
  `colorMatch` et `superResolution` sans fichier/source/modèle.
- `pixelity_core::histogram` : `Histogram` (R, V, B, luminance en 256 classes),
  `compute` sur RGBA8 sRGB droit (alpha nul ignoré), `max`, `normalized`.
- `DocModel::from_layers_with_render` porte le profil et les opérateurs résolus
  par identifiant de calque ; un nœud `Adjustment` applique son opérateur au
  tampon accumulé des calques inférieurs puis le mélange avec
  `opacité × couverture du masque` et le mode de fusion.
- `SessionState` porte `preview_bypass` (état de vue non historique) et
  `document.color_space` dans `HistoryState` ; les commandes
  `ApplyAdjustmentWithControls`, `SetPreviewBypass`, `SetDocumentProfile`
  invalident le rendu (`render_revision++`, dirty plein document) ; l'acteur
  répond à une requête d'histogramme à la demande.

---

## 4. Ports (`pixelity-app`)

```rust
pub trait DocumentStore  { fn load(&self, src: Source) -> Result<Document>; fn save(&self, d: &Document) -> Result<()>; }
pub trait ImageCodec     { fn decode(&self, bytes: &[u8]) -> Result<DecodedImage>; fn encode(&self, img: &Image, fmt: Format) -> Result<Vec<u8>>; }
pub trait ColorEngine    { fn profile(&self, id: ProfileId) -> Result<IccProfile>; fn transform(&self, img: &mut Image, to: ProfileId) -> Result<()>; }
pub trait Renderer       { fn render(&self, req: RenderRequest) -> Result<Frame>; }
pub trait MlEngine       { fn upscale(&self, img: &Image, factor: u8) -> Result<Image>; fn segment(&self, img: &Image) -> Result<Mask>; }
pub trait Clipboard      { fn read_image(&self) -> Option<Image>; fn write_image(&self, img: &Image); }
pub trait ThumbnailStore { fn put(&self, id: DocumentId, png: &[u8]) -> Result<()>; }
pub trait Clock          { fn now(&self) -> Instant; }
pub trait DocumentJournal { fn record(&mut self, generation: u64, archive: &SessionArchive) -> PortResult<()>; }
```

**M5** : `LcmsColorEngine` (crate `pixelity-color`) implémente `ColorEngine` —
`transform` convertit une `DecodedImage` RGBA8 sRGB droite vers le profil ICC
fourni via `lcms2` (intention relative, alpha préservé, pixels transparents
intacts). L'adaptateur expose aussi `icc_bytes` (génération des 5 profils ICC),
`transform_rgba8`/`convert_rgba8` (conversion entre profils du catalogue) et
sert de référence de validation ; `lcms2` reste interdit dans `pixelity-core` et
n'est jamais appelé dans le chemin chaud `compose_tile`, où les matrices pures
de `pixelity_core::color` interprètent le profil du document.

**M6** : `SessionArchive` (`pixelity-app::archive`) est l'état documentaire pur échangeable
avec les adaptateurs (document, calques, contenu COW/masques, réglages, contrôles, source,
recadrage, sélection, avant-plan, `preview_bypass`), sans historique ni préférences UI. Le port
`DocumentJournal` est implémenté par `pixelity_io::WalJournal` et branché sur l'acteur ;
`pixelity_io::codec`/`imgn` restent des fonctions et adaptateurs sans `unsafe`, derrière les
contrats `ImageCodec`/`DocumentStore` et le pont FFI. `pixelity-io` dépend de `pixelity-app` et
`pixelity-core`, jamais l'inverse.

Les tests d'intégration utilisent des doubles (`InMemoryStore`, `FakeMlEngine`) ; l'app Flutter ne teste
que l'adaptateur FFI.

---

## 5. Session et concurrence

```
Flutter isolate (UI) ──commandes typées──▶ SessionHandle (pixelity-ffi)
        ▲                                      │
        │ stream d'événements (coalescés)      ▼
        └──────────────────────── SessionActor (1 thread « pixelity-session », possède l'état)
                                               │
                                               ├─ cache d'instantané (Arc<Mutex<Snapshot>>)
                                               ├─ rayon pool : opérations par tuile (M3+)
                                               ├─ render thread : frames du viewport (M3+)
                                               └─ io thread : décodage/encodage, disque (M6+)
```

- **Un seul propriétaire** de l'état (document, calques, historique, préférences) : le thread
  `pixelity-session`. Aucun verrou sur le modèle ; la concurrence est dans les opérations.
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
  `pixelity-bench` (`cargo run -p pixelity-bench --bin latency -- 1000`).
- **Viewport (M3)** : le renderer (`pixelity-render-cpu::CpuRenderer`) est possédé par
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
  d'historique), `selection` (bornes + couverture) et `crop` (recadrage actif).
  Les calques exposent leur `transform` affine. Les couleurs sont des réglages
  par outil (`tool:<id>/color`, `fill`, `stroke`…) et non une couleur globale.
- **M5 (couleur et réglages)** :
  - l'instantané ajoute `preview_bypass` (comparaison avant/après) ; le
    document expose son profil (`color_space`) et les contrôles leurs
    dérogations (`adj:<instance>`) ;
  - toute mutation d'un contrôle `adj:` (`SetNumber`, `SetChoice`,
    `ResetOwner`), le changement de profil, la bascule `preview_bypass` et les
    ajouts/retraits/bascule de réglages incrémentent `render_revision` et
    marquent le rectangle plein document sale (un réglage peut toucher tous les
    pixels) ; l'événement porte `Controls`, `Adjustments` ou `Document` ;
  - `ApplyAdjustmentWithControls` résout les défauts, écrit les dérogations sous
    `adj:<nouvelle instance>`, crée le calque lié et pousse **une seule** entrée
    d'historique ; `SetDocumentProfile` stocke le profil dans `HistoryState` et
    pousse « Profil — <libellé> » (undo/redo exacts, `invalid_profile` si
    inconnu, même profil sans entrée) ; `SetPreviewBypass` n'écrit pas
    l'historique ;
  - l'acteur expose `histogram()` : il compose le document courant à sa
    résolution native (`renderer.render_document`, sans générer le contenu de
    démonstration) et appelle `pixelity_core::histogram::compute` ; la requête ne
    passe pas par le snapshot et ne bloque pas les frames du viewport au-delà
    du passage FIFO ;
  - les mutations de contrôles `adj:`, `RemoveAdjustment` et
    `ToggleAdjustment` invalident le rendu sans créer d'entrée d'historique
    dédiée en M5 (sémantique M1 conservée) : seuls
    `ApplyAdjustment(WithControls)` et `SetDocumentProfile` en créent.
- **M6 (I/O et persistance)** :
  - l'acteur expose `archive()` (`state.to_archive()`), `render_document()` (composition
    1:1 pour l'export, avec génération du contenu de démonstration si nécessaire) et
    `set_journal`/`reset_journal` ; la commande `OpenArchive(SessionArchive)` remplace
    l'état documentaire (document, calques, contenu, réglages, contrôles, recadrage,
    sélection, profil), désactive le contenu de démonstration et démarre un historique neuf ;
  - **journal avant acquittement** : pour chaque commande `Apply` réussie, si un document
    existe et qu'un journal est branché, l'acteur construit `state.to_archive()` et appelle
    `journal.record(state.generation(), &archive)` **avant** d'envoyer la réponse et de
    publier l'instantané. L'écriture est un best effort : une erreur de journal est ignorée
    et n'annule ni la commande ni l'événement. Un lot coalescé peut écrire une trame par
    commande appliquée (pas de seuil 60 s / 50 commandes ni cadence `autosaveSeconds`) ;
  - **export réel** : `exportDocumentBytes` lit `archive()` (nom du document), compose via
    `render_document()`, applique l'échelle demandée (rééchantillonnage plus proche voisin
    en M6), convertit la frame sRGB vers le profil de sortie par `pixelity-color` si besoin,
    encode via `pixelity-io` et retourne un `ExportFileDto` ; aucun état de session n'est muté ;
  - **`.imgn`** : `saveNativeDocument` sérialise `archive()` par `write_archive` ;
    `openDocumentBytes` choisit `read_archive` (signature ZIP ou `.imgn`) ou
    `decode_image` + `TileGrid::from_fn` puis dispatche `OpenArchive` ;
  - **stockage/WAL** : `setStorageDir` crée le répertoire, construit un `WalJournal` sur
    `<directory>/autosave.imgn.wal` et l'envoie par `SetJournal` ; `recoverAutosave` lit la
    dernière archive décodable via `recover_archive()` et dispatche `OpenArchive` ;
    `resetAutosave` détache le journal, tronque le fichier et le réattache.

---

### 5.1 Contrat Dart de session

`ui/lib/domain/session.dart` sépare le **contrat pur** `PixelitySession`
(abstract, sans état ni comportement par défaut) de `PixelitySessionBase`, qui
regroupe les implémentations par défaut et l'état métier partagé (sélection
multiple de calques, dégradés de l'outil Forme). `FfiSession` et le double de
test `MockSession` étendent la base ; `StartupFailureSession` est une session
inerte minimale qui n'hérite plus du double de test. `createAppSession()` ne
retombe plus sur une session locale : un échec du pont Rust produit un écran de
démarrage bloquant explicite.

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
  // M5 : réglages atomiques, avant/après, profil, histogramme
  Future<void> applyAdjustmentWithControls({
    required AdjustmentInfoDto info,
    required List<ControlNumberDto> numbers,
    required List<ControlChoiceDto> choices,
  });
  Future<void> setPreviewBypass({required bool enabled});
  Future<void> setDocumentProfile({required String profile});
  Future<HistogramDto> requestHistogram();
  // M6 : export réel, .imgn, import d'octets, stockage et reprise WAL
  Future<ExportFileDto> exportDocumentBytes({required ExportSettingsDto settings});
  Future<Uint8List> saveNativeDocument();
  Future<void> openDocumentBytes({required Uint8List bytes, required String fileName});
  Future<void> setStorageDir({required String directory});
  Future<bool> recoverAutosave();
  Future<void> resetAutosave();
  void shutdown();
}

Future<SessionHandle> createSession();
```

- **Handle opaque** : `SessionHandle` possède l'acteur ; Dart ne voit ni `SessionState` ni les
  types du domaine. Un handle par document.
- **Une méthode typée par intention**, en correspondance 1:1 avec `PixelitySession` (gelé en M1).
  Pas de `dispatch(PixelityCommand)` générique : l'écart avec l'esquisse initiale de ce document
  est assumé et justifié dans ADR-0001.
- **Ordre côté Dart** : `FfiSession` sérialise les commandes dans une file de `Future`s avant
  de les envoyer au handle, car le pool de threads du pont ne garantit pas l'ordre d'exécution
  des appels concurrents. L'acteur garantit ensuite l'ordre FIFO de son canal.
- **DTO plats au boundary** : structs de transfert (`SessionSnapshotDto`, `LayerDto`,
  `HistoryEntryDto`, `ControlEntryDto`…) avec `String`/`u32`/`f64`/`bool` et enums miroir.
  Pas de traits exposés, pas de `freezed`. Le mapping domaine → DTO vit dans `pixelity-ffi` ;
  `FfiSession` (Dart) adapte l'instantané à la surface synchrone de `PixelitySession`.
- **Événements** : `SessionEventDto { generation, kind, snapshot }`. L'instantané est complet
  pour l'instant (quelques Ko), coalescé par l'acteur ; les deltas viendront avec le document
  de M3.
- **Erreurs** : `PixelityError { code, message, detail? }` (miroir de `SessionError`) est généré
  en classe Dart `PixelityError implements FrbException` ; codes stables (`no_document`,
  `invalid_history_index`, `session_closed`…). Aucun `panic!` ne doit traverser la frontière :
  FRB convertit les panics en erreurs via `catch_unwind`, ce qui exige de **conserver
  `panic = "unwind"` en release** (le profil de build ne force pas `abort`).
- **Versionnage** : `api_version()` (constante **`0.7.0`**) et garde-fou au démarrage ; refus
  explicite si le Dart généré et la bibliothèque native divergent.
- **Frames (M3, étendu M9)** : `requestViewport(ViewportRequestDto) → FrameDto`.
  `ViewportRequestDto { x, y, width, height, out_width, out_height }` exprime la
  fenêtre en pixels du document ; `FrameDto { width, height, pixels, premultiplied,
  region?, revision, generation, dirty }` renvoie une image bornée par la taille
  de l'écran. Sur hôte/tests, une frame complète ou un patch `region` (< 50 % de la
  frame) est renvoyé ; le chemin GPU est prémultiplié côté Rust. Sur Android strict,
  le viewport passe par `presentViewport` et une surface native zéro-copie (voir §7.2),
  jamais par `requestViewport`.
- **Outils M4** : commandes typées `selectRectangle/selectEllipse/selectLasso/
  selectPolygon/magicWand/colorRangeSelect/invertSelection/featherSelection/
  growSelection/shrinkSelection/clearSelection/maskFromSelection`,
  `setForegroundColor`, `beginStroke/updateStroke/endStroke/cancelStroke`,
  `applyCrop/clearCrop`, `setLayerTransform/translateLayer/flipLayer/
  rotateLayer/resetLayerTransform`. Types plats associés : `PointDto`,
  `TransformDto`, `SelectionInfoDto`, `CropInfoDto` ; `LayerDto` porte
  `transform` ; `EventKindDto` ajoute `Content` et `Selection`.
- **Couleur et réglages M5 (contrat 0.5.0)** :
  - `applyAdjustmentWithControls(info, numbers: Vec<ControlNumberDto>,
    choices: Vec<ControlChoiceDto>)` → `SessionCommand::ApplyAdjustmentWithControls`
    (une seule entrée d'historique, motif des presets et du collage) ;
  - `setPreviewBypass(enabled)` → `SetPreviewBypass` ; `setDocumentProfile(profile)`
    → `SetDocumentProfile` (libellés du catalogue ou alias tolérés, erreur
    typée `invalid_profile`) ;
  - `requestHistogram()` → `HistogramDto { red, green, blue, luma: Vec<u32> }`
    (quatre listes de 256 compteurs), calculé à la demande par l'acteur sur
    l'image composée ; `FfiSession` l'expose en `computeHistogram()` ;
  - `SessionSnapshotDto` ajoute `preview_bypass`, le profil du document
    (`document.color_space`) et les contrôles ; `ControlNumberDto` et
    `ControlChoiceDto` sont des DTO plats. Les bindings Dart de
    `ui/lib/src/rust/**` sont régénérés par `flutter_rust_bridge_codegen` et
    reproductibles.
- **M7 (contrat 0.7.0)** : commandes vecteur/texte/styles et booléennes décrites dans ADR-0029 à ADR-0032 ; bindings Dart régénérés.
- **M9 (contrat 0.7.0, additif)** : `attachViewportSurface(surfaceId, width, height)`,
  `resizeViewportSurface(width, height)`, `detachViewportSurface()`,
  `presentViewport(ViewportRequestDto) → ViewportPresentDto` (signal léger sans pixels) et
  `rendererDiagnostics() → RendererDiagnosticsDto` (sync) ; `SessionSnapshotDto` ajoute
  `renderer`. `requestViewport` reste disponible pour l'hôte et les tests. Le plugin Kotlin
  `ZeroCopyTexturePlugin` enregistre la `Surface` auprès du pont JNI
  (`nativeRegisterSurface`/`nativeResizeSurface`/`nativeUnregisterSurface`).
- **I/O et persistance M6 (contrat 0.6.0)** :
  - `exportDocumentBytes(ExportSettingsDto) → ExportFileDto { bytes, file_name,
    mime_type, message, width, height }` : export réel PNG/JPEG/WebP lossless/TIFF ;
    `unsupported_format` pour HEIC/PSD/PDF/SVG/RAW, `invalid_profile` pour un profil
    inconnu, `no_document` sans document ; `FfiSession` l'expose en
    `exportDocumentFile()` → `ExportArtifact` ;
  - `saveNativeDocument() → Vec<u8>` : octets `.imgn` 1.0 de l'état courant ;
    `openDocumentBytes(bytes, file_name)` : archive `.imgn` ou image
    (JPEG/PNG/WebP/TIFF/HEIC) détectée par signature, ouverture atomique en cas
    d'échec (l'état précédent est conservé) ; `FfiSession` expose
    `saveNativeDocument()` et `openDocumentBytes()` ;
  - `setStorageDir(directory)` configure `<directory>/autosave.imgn.wal` et branche le
    `WalJournal` (erreur `storage_error` si création impossible) ;
    `recoverAutosave() → bool` restaure la dernière archive WAL décodable ;
    `resetAutosave()` tronque le journal et le réattache ; `FfiSession` expose
    `configureStorage()`/`recoverAutosave()` ;
  - `setAutosave(bool)`/`setAutosaveSeconds(u32)` restent des préférences de session
    (elles ne modulent pas la journalisation M6, qui écrit à chaque commande appliquée
    quand le journal est configuré).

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

- **Hôte / tests** : `requestViewport` renvoie `FrameDto` ; Dart crée un `ui.Image` via
  `ImmutableBuffer.fromUint8List` + `ImageDescriptor.raw`. Les patches `region` limitent la
  copie aux zones sales et les frames GPU sont déjà prémultipliées.
- **Android strict (M9)** : présentation directe zéro-copie — `MainActivity` enregistre
  `ZeroCopyTexturePlugin` (`TextureRegistry.SurfaceProducer`), la `Surface` est convertie en
  `ANativeWindow*` par `android_surface.rs` (unique exception `unsafe`, ADR-0035) et attachée
  à une `wgpu::Surface` dans `pixelity-render-gpu`. Dart affiche `Texture(textureId)` et appelle
  `presentViewport` sans copier de pixels ; aucun repli `requestViewport`/`decodeImageFromPixels`
  n'existe sur Android. Si GPU ou surface manquent, le démarrage ou le canevas affiche une
  erreur bloquante explicite.
- Le canevas Flutter ne fait **jamais** de composition de calques lui-même ; il affiche et gère les
  gestes (hit-testing délégué au cœur pour les poignées).

### 7.2 bis Composition CPU de M3

- `pixelity_core::render::compose_tile(doc, tile)` : fonction **pure** qui compose
  une tuile 256² (parcours bas → haut, groupes isolés, masques, opacité, modes
  de fusion) et la convertit en RGBA8. C'est la vérité partagée par les tests,
  les goldens et le viewport.
- `pixelity-render-cpu::CpuRenderer` : parallélise les tuiles avec `rayon`, met en
  cache les tuiles composées (LRU versionné par `DocModel.revision`),
  n'invalide que les rectangles sales et rééchantillonne le viewport.
- `pixelity_core::render::compose_document` : composition séquentielle 1:1 pour
  les goldens et l'export.
- **M4** : `DocModel.view` (sortie → source) applique le recadrage/redressement
  non destructif ; la transformation d'un calque est échantillonnée en
  **bilinéaire** dans l'espace linéaire prémultiplié (chemin exact conservé pour
  identité/translation entière, donc goldens M3 inchangés). Les masques de
  calque suivent la transformation ; les masques de groupe suivent la vue.
- **M5 (profil et réglages)** :
  - chaque pixel de tuile est décodé depuis le profil du document
    (`DocModel.profile`) vers `LinRgba` linéaire sRGB D65 prémultiplié, sur le
    chemin rapide comme sur l'échantillonnage bilinéaire ; le profil `Srgb`
    conserve les tables M3 exactes (aucun golden M3/M4 modifié) ;
  - après composition, la frame est encodée en **sRGB 8 bits** droit ; les
    valeurs hors gamut sRGB des profils larges sont écrêtées canal par canal ;
  - un nœud `Adjustment` actif (opérateur résolu non neutre, calque visible,
    `preview_bypass = false`) applique `AdjustmentOp::apply_buffer` à une copie
    du tampon courant de la tuile (les calques inférieurs de la même portée),
    puis mélange le résultat avec `factor = opacité × couverture du masque`
    (masque éventuellement transformé/échantillonné) et le mode de fusion :
    `Normal` → `lerp(base, ajusté, factor)`, autre mode →
    `lerp(base, blend(base, ajusté), factor)` ; un pixel transparent reste
    transparent ;
  - les opérations spatiales (`clarity`, `sharpen`, `denoise`, `deband`)
    travaillent sur la tuile 256² avec bords clampés (limite de frontières
    documentée dans `pixelity-core` et mesurée par le corpus M5) ; les opérations
    ponctuelles sont exactes par construction ;
  - le viewport (`CpuRenderer`), `compose_tile` et `compose_document`
    partagent exactement ces opérateurs et ce tampon linéaire : pas de second
    chemin de calcul en Dart.
- Métriques de comparaison dans `pixelity_core::metrics` (SSIM, ΔE00, PSNR), sans
  dépendance.

### 7.3 Texte et vecteurs

`cosmic-text` (façonnage, BiDi, shaping) + `swash` (rasterisation glyphes) + `lyon` (tessellation).
Polices : embarquées sous licence OFL + polices système via un port `FontProvider`.
Rendu texte CPU = référence ; le GPU réutilise les glyphes en atlas.

---

## 8. Persistance

### 8.1 Format natif `.imgn` (schéma `1.0`, M6)

Conteneur ZIP déterministe (`zip = 9.9`, compression **DEFLATE** sur toutes les
entrées, horodatage fixe `1980-01-01 00:00:00`), manifeste JSON lisible, sans
propre à Pixelity :

```
manifest.json                     # schema_version "1.0", canvas/document, source, calques,
                                  # réglages, contrôles, crop, avant-plan, preview_bypass,
                                  # has_selection
layers/<id>/tiles.json            # index { width, height, tiles: [{ x, y, path }] }
layers/<id>/<tx>_<ty>.imgnr       # 262 144 octets RGBA8 non prémultipliés (256×256) bruts
masks/<id>/tiles.json
masks/<id>/<tx>_<ty>.imgnr
selection/tiles.json
selection/<tx>_<ty>.imgnr
```

- `<id>` est un segment de chemin sûr (pourcent-encodage UTF-8 : seuls
  `A-Z a-z 0-9 - _` restent littéraux) ; le lecteur refuse chemins inattendus,
  traversées `..`, entrées dupliquées et tailles de tuile ≠ 262 144 octets.
- **Écriture atomique** : fichier temporaire unique dans le même répertoire
  (`create_new`), écriture complète, `sync_all`, `rename` atomique ; temporaire
  supprimé en cas d'échec, cible précédente préservée.
- **Version de schéma** `MAJOR.MINOR` : majeure ≠ 1 refusée
  (`unsupported_schema`), mineure supérieure lisible si les champs `1.0` sont
  présents (champs inconnus ignorés) ; données invalides/corrompues →
  `corrupt_archive`, `empty_archive`, `invalid_tile` ou `invalid_archive`.
- **Intégrité** : `read_archive` appelle `zip.validate_header_consistency()`
  (RUSTSEC-2026-0548) avant toute lecture d'entrée ; CRC ZIP et validation des
  dimensions/longueurs.
- **Exclus en M6** : pile d'historique undo/redo (`history.jsonl` non écrit et non
  lu), préférences UI, vignette `thumb.png`, polices et nœuds vecteur/texte
  (M7), tuiles 16 bits. À la réouverture, l'historique repart à neuf.
- **WAL d'autosave** (ADR-0027) : journal append-only séparé, fichier
  `<dir>/autosave.imgn.wal` où `<dir>` est le répertoire configuré par
  `setStorageDir` (Android : `filesDir/autosave`, soit
  `<filesDir>/autosave/autosave.imgn.wal`). Chaque trame porte un en-tête de
  **24 octets** — magie ASCII `IMGWAL1\n` (8 o), génération `u64` LE (8 o),
  longueur de charge utile `u32` LE (4 o), CRC32 IEEE `u32` LE (4 o) — suivi
  d'une archive `.imgn` complète. `append` écrit puis `sync_data` ; l'acteur
  appelle `record(generation, archive)` **avant d'acquitter chaque commande
  appliquée** avec succès (best effort, sans seuil 60 s / 50 commandes ni
  cadence `autosaveSeconds`). `recover_last` ignore une queue tronquée ou
  corrompue ; `recover_archive` remonte les trames valides jusqu'à la dernière
  archive décodable ; `reset` tronque le journal. Coût assumé : ré-encodage
  complet de l'archive à chaque commande appliquée (pas de delta ni compaction).

### 8.2 Import/export réel (M6)

| Format | Import M6 | Export M6 | Notes |
|---|---|---|---|
| PNG | ✅ | ✅ | RGBA8 sans perte, alpha, ICC/EXIF lus à l'import |
| JPEG | ✅ | ✅ | qualité 1..100 (défaut 0,9), fond blanc si `transparent = false` |
| WebP | ✅ | ✅ | export **sans perte uniquement** (qualité ignorée par `image 0.25.8`) |
| TIFF | ✅ | ✅ | RGBA8 sans perte |
| HEIC/HEIF | ✅ (`heif-oxide`) | ❌ `unsupported_format` | lecture seule en M6 (fixture `sample.heic`) |
| PSD / SVG / PDF | ❌ `unsupported_format` | ❌ `unsupported_format` | V2 (DOC-12 à DOC-14) |
| RAW | ❌ `unsupported_format` | — | V2, adaptateur optionnel DOC-10 non embarqué |

- Décodage RGBA8 non prémultiplié, orientation EXIF 1..8 appliquée aux pixels,
  EXIF/DPI exposés, ICC bruts + libellé reconnu parmi les 5 profils M5.
- Encodage : PNG/JPEG/WebP lossless/TIFF ; **EXIF et ICC ne sont pas réinjectés**
  à l'écriture, `keep_metadata` est accepté sans effet en M6. L'échelle
  d'export diffère de 1 utilise un rééchantillonnage plus proche voisin.
- Aucun `unsafe` ni bibliothèque C dans `pixelity-io`, licences permissives
  validées par `cargo deny` ; `pixelity-core` et le rendu ne dépendent pas des
  codecs. Mesures 12 MP : voir `docs/benchmarks/M6-io.md` (hôte uniquement ;
  mesures Android/SAF à faire).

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
  (`PixelitySession.requestViewport`) et affiche l'image RGBA composée par Rust
  (`CanvasFrame` décodée en `ui.Image`). La demande est anti-rebondie (80–120 ms)
  et bornée à la taille de l'écran (2 048 px max sur le grand côté). Sans frame
  (chargement initial), seul le damier de transparence est affiché : il n'existe
  plus d'illustration procédurale ni de filtre Dart de repli.
- **Canevas M4** : un doigt agit avec l'outil actif (pinceau/gomme avec pression
  et inclinaison stylet, sélections par glissement/lasso/polygone/baguette,
  recadrage avec grille et redressement, déplacement de calque) ; deux doigts
  pan/zoom, et l'outil Main pan à un doigt. Un `Listener` brut reçoit les
  événements pointeur (pression/inclinaison) ; les aperçus de sélection, de
  lasso, de recadrage et le curseur pinceau sont peints localement. Le double
  de test `MockSession` vit désormais sous `ui/test/support/` et suit le même
  chemin de gestes.
- **Canevas M5** : aucun `ColorFilter` Dart n'est superposé aux frames
  (les réglages et le profil sont déjà rendus par Rust). Les demandes de frame
  liées aux réglages, au profil ou à l'avant/après sont anti-rebondies à
  **16 ms** (pan/zoom 90 ms, trait de pinceau 8 ms) ; un badge « Avant »
  s'affiche quand `previewBypass` est actif.
- **Panneau Réglages M5** : `AdjustmentsPanel` expose l'histogramme
  (`HistogramView`, calcul à la demande via `computeHistogram`, anti-rebond
  200 ms, réponses obsolètes ignorées), le bouton « Avant / après », la
  recherche et les catégories, les réglages appliqués, des presets propres
  (6 du catalogue + personnalisés en mémoire UI), les 18 réglages, le détail
  brouillon/appliqué généré par descripteurs (`ControlList`), l'éditeur
  graphique de courbe avec curseur « Courbe en S », le copier/coller de
  réglages (presse-papiers statique UI) et les actions de preset, ainsi que le
  sélecteur de profil du document.
- **Couleurs par outil** : `ColorPicker` (`showColorPicker`) est un composant
  modal réutilisable (roue, RVB, alpha, nuancier, harmonies) appelé par
  `ControlList` et `ColorField` (texte, styles). Chaque outil stocke ses propres
  couleurs dans ses contrôles ; il n'existe plus de couleur d'avant-plan globale
  ni de panneau Couleur autonome dans le rail.
- **I/O et persistance M6** :
  - `PlatformIo` (`lib/data/platform_io.dart`) encapsule le `MethodChannel`
    `fr.dynatech.pixelity/io` (`getStorageDir`, `pickDocument`, `saveDocument`,
    `shareDocument`) et capture `MissingPluginException`/`PlatformException` en
    repli neutre (`null`/`false`) hors Android/test. `MainActivity.kt` implémente
    SAF (`ACTION_OPEN_DOCUMENT`/`ACTION_CREATE_DOCUMENT`, `ContentResolver` sur
    executor), le partage (`cacheDir/shared` + `FileProvider`
    `fr.dynatech.pixelity.fileprovider` + `ACTION_SEND`) ; aucune permission de
    stockage, `res/xml/file_paths.xml` limite le cache partagé.
  - Démarrage : `initializeSessionStorage` (`lib/core/startup.dart`) appelle
    `getStorageDir` → `configureStorage` → `recoverAutosave` ; si une session est
    reprise, `app.dart` passe `recovered: true` à `DocumentsScreen`, qui affiche la
    bannière `recovered-banner` « Session récupérée ».
  - Documents : le bouton **Importer** appelle `PlatformIo.pickDocument` puis
    `session.openDocumentBytes(bytes, name: name)` (détection `.imgn`/image côté
    Rust), affiche un toast d'erreur typée et laisse l'état précédent intact en cas
    d'échec ; l'annulation SAF est silencieuse.
  - Éditeur : menu Plus « Enregistrer (.imgn) » (`saveNativeDocument` →
    `PlatformIo.saveDocument` avec MIME `application/x-imgn`), « Partager (PNG) »
    (export puis `shareDocument`), et feuille `export_sheet.dart` branchée sur
    `exportDocumentFile` : formats réels PNG/JPEG/WebP/TIFF, formats expérimentaux
    HEIC/PSD/PDF/SVG marqués V2 et refusés avant appel (`unsupported_format`),
    échelle, profil, transparence, estimation indicative, actions « Enregistrer
    sur l'appareil »/« Partager vers une autre application » ; l'action presse-
    papiers reste un placeholder V1. Les erreurs typées s'affichent dans la
    feuille sans la fermer ; l'état occupé désactive le bouton principal.
  - Le double de test `MockSession` (`ui/test/support/mock_session.dart`)
    fournit des octets factices et un stockage simulé pour les tests et les
    captures ; les tests M6 (`m6_io_test.dart`, 15 tests) remplacent
    `PlatformIo.instance` par un double et vérifient les échanges d'octets, les
    annulations, les erreurs et la bannière de reprise.
- **Panneaux générés par descripteur** : Rust expose la liste des paramètres d'un réglage
  (`nom, type, min, max, défaut, pas, unité`) ; Flutter construit l'UI. ⇒ ajouter un réglage
  ne demande aucun code UI.
- **Source de vérité du catalogue** : le catalogue descripteur n'est pas généré
  depuis Rust à ce stade. `ui/lib/domain/catalog.dart` reste la source UI
  (libellés, icônes, presets, ordre des contrôles) ; les constantes et bornes
  moteur (`EFFECT_IDS`, `BLEND_MODES`, `adjustment_descriptors`, `retouch`)
  restent la source Rust. La dérive est bloquée par les tests de parité croisés
  `ui/test/m8_catalog_parity_test.dart` et
  `core/pixelity-core/tests/m8_catalog_parity.rs` / `m8_effects.rs` ; une
  génération FFI pourra remplacer cette duplication si le catalogue évolue.
- État : `Riverpod` (ou `Bloc`) côté présentation ; l'état métier vit dans Rust, jamais dupliqué.
- Aucun calcul d'image en Dart. Aucun `CustomPainter` pour la composition raster.
- Accessibilité et cibles tactiles ≥ 48 dp ; thème sombre par défaut.

---

## 10. Décisions consignées

| ADR | Décision |
|---|---|
| 0001 | Pont : `flutter_rust_bridge` v2 |
| 0002 | Rendu : CPU déterministe = vérité, GPU = viewport interactif |
| 0003 | Couleur : linéaire f32 prémultiplié, ICC `lcms2`, P3 si l'écran le permet |
| 0004 | Persistance : conteneur ZIP `.imgn`, manifeste versionné |
| 0005 | ML (M11 facultative) : ONNX Runtime Mobile, modèles optionnels, licence permissive |
| 0006 | Texte : `cosmic-text` + `swash` |
| 0007 | Tuiles 256×256 + cache LRU, dirty-rect (M3) |
| 0017 | Historique par instantanés COW, gestes coalescés (M3) |
| 0018 | Modèle de rendu dérivé de la vue aplatie (M3) |
| 0019 | Sélections en tuiles, masques et cycle de vie du contenu (M4) |
| 0020 | Moteur de pinceau pur et transactions de geste (M4) |
| 0021 | Recadrage par vue affine et transformations bilinéaires (M4) |
| 0022 | Espace linéaire sRGB D65, profils ICC purs et `lcms2` en validation (M5) |
| 0023 | Moteur de réglages pur et calques de réglage non destructifs (M5) |
| 0024 | Aperçu temps réel, avant/après, histogramme et presets (M5) |
| 0025 | Codecs images Rust purs (`image`, `heif-oxide`, `kamadak-exif`), HEIC lecture seule, EXIF/orientation/ICC (M6) |
| 0026 | Format `.imgn` : ZIP DEFLATE déterministe schema 1.0, manifeste JSON, tuiles brutes `.imgnr`, écriture atomique (M6) |
| 0027 | Autosave WAL : port `DocumentJournal`, trames `.imgn` CRC32 (`IMGWAL1\n`, 24 o), reprise tolérante (M6) |
| 0028 | Android SAF/partage via `MethodChannel fr.dynatech.pixelity/io`, `FileProvider`, échange d'octets Flutter (M6) |
| 0029–0032 | Vecteur, texte `cosmic-text`/`swash`, styles de calque, édition de nœuds (M7) |
| 0033 | Retouche classique déterministe, effets CPU purs, ML optionnel (M8) |
| 0034 | Rendu GPU `wgpu` du viewport et chemin zéro-copie Android (M9) |
| 0035 | Exception `unsafe` confinée à `android_surface.rs` pour la surface Android (M9) |

Chaque ADR suit `docs/adr/0000-template.md` : contexte, options, décision, conséquences, réversibilité.

---

## 11. Tests

| Niveau | Outil | Portée |
|---|---|---|
| Unitaire domaine | `cargo test` | blending, historique, géométrie, outils |
| Golden images | `tests/golden` + SSIM/ΔE00 | corpus M3 (12) + sélection, pinceau, recadrage, transformation (4 M4) + 8 scénarios couleur/réglages M5 = **24** |
| Outils M4 | `pixelity-app/tests/m4_tools.rs` + tests FFI/Flutter | sélections, gestes, recadrage, transformations, masques, canevas |
| Réglages M5 | `pixelity-core/tests/adjustments.rs`, `pixelity-render-cpu/tests/m5_adjustments.rs`, `m5_color_corpus.rs`, `pixelity-app/tests/m5_adjustments.rs` + tests FFI/Flutter/UI | 18 opérateurs, calques de réglage (ordre, masque, opacité, blend, alpha), 10 références analytiques, multi-tuiles, limite de tuile, scénario courbe en S masquée, presets/avant-après/histogramme |
| I/O et persistance M6 | `pixelity-io/tests/{codec,imgn,wal}.rs` (17 + 5 + 4), `pixelity-app/tests/m6_archive.rs` (4), tests FFI M6, `ui/test/m6_io_test.dart` (15), tests Dart FFI M6 (6) | codecs PNG/JPEG/WebP/TIFF/HEIC, EXIF/orientation/ICC, erreurs typées, `.imgn` aller-retour exact + version/atomicité + `validate_header_consistency`, WAL (`IMGWAL1\n`, CRC32, troncature, reprise, reset), export réel, import d'octets, SAF/`PlatformIo` mocké ; SAF/`ShareSheet` non testés appareil |
| Couleur M5 | `pixelity-color/tests/color.rs`, `pixelity-core::color`, golden `m5_profile_p3`, corpus profils | 5 profils ICC, pure vs `lcms2` (ΔE00 moyen ≤ 0,005, max ≤ 0,619), P3/Adobe sur corpus (moyen ≤ 0,0021, max ≤ 0,7035), changement de profil réversible |
| Composition | `pixelity-render-cpu` tests | 27 modes, groupes, masques, tuiles, viewport |
| Performance | `compose_bench`, `stroke_bench`, `adjustment_bench`, `io_bench` (release) | 8 calques 12 MP < 120 ms ; trait 2048² < 8,33 ms/échantillon (120 Hz) ; slider preview 26,91 ms < 33,33 ms ; réglage 12 MP 208,99 ms ≤ 300 ms ; M6 hôte : décodage JPEG 12 MP 29,12 ms ≤ 1 500 ms (+ tuiles 41,23 ms), export JPEG 12 MP 186,08 ms ≤ 800 ms, `.imgn` 12 MP écriture 190,96 ms / lecture 27,17 ms (2,88 Mo, 192 tuiles exactes) |
| Architecture | test dédié | règles de dépendance entre crates (dont `lcms2` confiné à `pixelity-color`) |
| FFI | `flutter test` + intégration Dart | contrat 0.7.0, erreurs, streams, réglages M5, export réel, `.imgn`, import d'octets, stockage/reprise WAL, diagnostic GPU et surface zéro-copie |
| UI | goldens Flutter + tests d'interaction | écrans, gestes |
| Performance | `criterion`, Perfetto | budgets de performance |
| Robustesse | `cargo fuzz` | décodeurs d'images, parseur `.imgn` (prévu ; tests de corruption/entrées tronquées déjà couverts en M6) |
