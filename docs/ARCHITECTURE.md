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
| `imagin-core` | Document, calques, tuiles, blending, historique, géométrie, sélections, machines à états des outils, pipeline de rendu (description) | aucune (éventuellement `glam`, `smallvec`) |
| `imagin-app` | Cas d'usage (open, edit, export), ports, `SessionActor`, undo/redo transactionnel, recettes | `core`, `thiserror` |
| `imagin-render-cpu` | Rendu de référence déterministe, rasterisation vectorielle, texte, effets | `tiny-skia`, `cosmic-text`, `swash`, `lyon`, `rayon` |
| `imagin-render-gpu` | Viewport temps réel, composition par passes | `wgpu`, `bytemuck` |
| `imagin-io` | Décodage/encodage (JPEG, PNG, WebP, TIFF, HEIC), EXIF, conteneur `.imgn` | `image`, `zune-*`, `zip`, `kamadak-exif`, `serde` |
| `imagin-color` | Profils ICC, conversions, LUT 3D, ΔE00 | `lcms2` |
| `imagin-ml` | Super-résolution, débruitage, segmentation | `ort` (ONNX Runtime Mobile), *feature-gated* |
| `imagin-ffi` | API Dart, DTO, mapping d'erreurs, frames | `flutter_rust_bridge` |
| `imagin-bench` | Benchmarks criterion, génération de goldens | `criterion` |

---

## 3. Domaine (`imagin-core`)

### 3.1 Modèle

```rust
pub struct Document {
    pub id: DocumentId,
    pub canvas: Canvas,              // largeur, hauteur, résolution, profil ICC
    pub layers: LayerTree,           // racine = Group
    pub color_space: ColorSpace,     // LinearSrgb | DisplayP3 | AdobeRgb
    pub bit_depth: BitDepth,         // U8 | U16 | F32 (interne : toujours f32 linéaire)
    pub selection: Option<Selection>,
    pub recipes: Vec<Recipe>,        // historique sérialisable
}

pub enum LayerKind {
    Raster(TileSet),
    Vector(Vec<Path>),
    Text(TextBlock),
    Group(Vec<LayerId>),
    Adjustment(AdjustmentStack),
    Video(VideoRef),                 // V2
}

pub struct Layer {
    pub id: LayerId,
    pub name: String,
    pub kind: LayerKind,
    pub transform: Transform,        // affine + coin-pin optionnel
    pub opacity: f32,                // [0,1]
    pub blend: BlendMode,            // 27 modes documentés
    pub mask: Option<Mask>,          // bitmap ou vecteur
    pub clipping: Option<LayerId>,
    pub style: LayerStyle,           // contour, ombres, remplissage
    pub visible: bool, pub locked: bool,
}
```

Invariants :

- **Non destructif par défaut** : réglages, effets et styles sont des propriétés/calques, jamais des
  pixels écrasés, tant que l'utilisateur ne rastérise pas explicitement.
- **COW** : les `TileSet` sont partagés (`Arc`) et clonés à l'écriture ; un undo n'est qu'un pointeur.
- **Coordonnées** : document en pixels, `f32`, origine haut-gauche ; les opérations de couleur
  s'exécutent en **linéaire prémultiplié**.

### 3.2 Historique

```rust
pub trait Command: Send + Sync {
    fn label(&self) -> &str;
    fn apply(&self, doc: &mut Document) -> Result<Inverse, DomainError>;
}
```

- Pile d'undo bornée par mémoire (pas par nombre) ; snapshot périodique pour les documents lourds.
- Les gestes continus (trait de pinceau, slider) sont **coalescés** en une transaction unique.
- Journal JSONL facultatif (`history.jsonl`) pour la reprise après crash.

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
Flutter isolate (UI)  ──command──▶  SessionActor (1 thread dédié, possède le Document)
        ▲                                   │
        └────events / frames◀───────────────┘
                                            ├─ rayon pool : opérations par tuile
                                            ├─ render thread : frames du viewport
                                            └─ io thread : décodage/encodage, disque
```

- **Un seul propriétaire** du document ⇒ pas de locks sur le modèle ; la concurrence est dans les opérations.
- Toute commande porte un `generation: u64`. Un rendu obsolète est abandonné (preview annulable).
- Les frames sont produites à la demande (viewport) et **coalescées à 60 Hz** ; seules les tuiles
  sales sont retransmises.
- Aucun appel bloquant sur le thread UI Dart : toutes les API FFI sont `async`.

---

## 6. Contrat FFI

```dart
abstract class ImaginSession {
  Future<DocumentInfo> createDocument(NewDocumentSpec spec);
  Future<DocumentInfo> openDocument(OpenRequest req);
  Future<void> dispatch(ImaginCommand cmd);          // retour immédiat, effet via événements
  Stream<SessionEvent> events();                     // documentChanged, historyChanged, error…
  Future<Frame> requestViewport(ViewportRequest req); // tuiles RGBA + dirty rects
  Future<ExportResult> export(ExportRequest req);
  Future<void> undo(); Future<void> redo();
}
```

- DTO plats, `u32`/`f64`, pas de traits exposés ; enums miroir générés.
- Erreurs : `ImaginError { code, message, detail? }` — jamais de `panic!` traversant la frontière
  (`catch_unwind` à la lisière).
- Versionnage : `api_version` dans `createDocument`, refus explicite si incompatibilité.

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
| 0007 | Tuiles 256×256 + cache LRU, dirty-rect |

Chaque ADR suit `docs/adr/0000-template.md` : contexte, options, décision, conséquences, réversibilité.

---

## 11. Tests

| Niveau | Outil | Portée |
|---|---|---|
| Unitaire domaine | `cargo test` | blending, historique, géométrie, outils |
| Golden images | `tests/golden` + SSIM/ΔE00 | opérateurs, recettes complètes |
| Architecture | test dédié | règles de dépendance entre crates |
| FFI | `flutter test` + intégration Dart | contrat, erreurs, streams |
| UI | goldens Flutter + tests d'interaction | écrans, gestes |
| Performance | `criterion`, Perfetto | budgets §6 |
| Robustesse | `cargo fuzz` | décodeurs d'images, parseur `.imgn` |
