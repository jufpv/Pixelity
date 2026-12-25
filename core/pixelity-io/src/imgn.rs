//! Conteneur natif historique `.imgn` (désormais `.pixelity`) : ZIP versionné
//! et sans perte (M6). Le schéma `1.0` est partagé entre l'ancienne extension
//! `.imgn` (lue et convertie via [`crate::legacy_imgn`]) et `.pixelity`.
//!
//! Contrat public consommé par le pont FFI et le journal WAL.
//!
//! # Format `.pixelity` / `.imgn` — schéma `1.0`
//!
//! Un conteneur ZIP (compression DEFLATE pour toutes les entrées, horodatage
//! fixe `1980-01-01 00:00:00`, ordre d'écriture déterministe) contenant :
//!
//! ```text
//! manifest.json                     # manifeste JSON UTF-8 lisible
//! layers/<id>/tiles.json            # index { width, height, tiles: [{ x, y, path }] }
//! layers/<id>/<tx>_<ty>.imgnr       # 262 144 octets RGBA8 non prémultipliés (256×256)
//! masks/<id>/tiles.json             # même principe pour les masques binaires
//! masks/<id>/<tx>_<ty>.imgnr
//! selection/tiles.json              # même principe pour la sélection active
//! selection/<tx>_<ty>.imgnr
//! ```
//!
//! `<id>` est l'identifiant du calque encodé en un segment de chemin sûr
//! (pourcent-encodage UTF-8 : seuls `A-Z a-z 0-9 - _` restent littéraux, tout
//! le reste devient `%XX`). `.`, `/`, `\`, `%` et les caractères non ASCII
//! sont donc toujours encodés, ce qui exclut `..` et toute traversée de
//! répertoire ; le lecteur n'accepte que les motifs de chemin listés ci-dessus
//! et rejette tout le reste.
//!
//! Seules les tuiles présentes dans la grille creuse (`TileGrid::iter_tiles`)
//! sont écrites ; une tuile absente est transparente.
//!
//! Le manifeste contient : `schema_version` (`"1.0"`), `canvas` (document
//! optionnel : nom, dimensions, résolution, espace colorimétrique, profondeur,
//! graine, `dirty`), `source_width`/`source_height`, `layers` (toutes les
//! propriétés de `Layer`, transformation affine, instance de réglage et pile
//! d'effets non destructifs comprises), `selected_layer`,
//! `applied_adjustments`, `controls`, `crop`, `preview_bypass` et
//! `has_selection`. Le champ `effects` des calques est optionnel à la lecture
//! (`serde(default)`) : les archives antérieures à M8 sont relues avec une
//! pile vide.
//!
//! # Versionnage
//!
//! `schema_version` est de la forme `MAJOR.MINOR`. Un `MAJOR` différent de `1`
//! est refusé avec le code `unsupported_schema`. Un `MINOR` supérieur à `0`
//! est accepté si les champs connus du schéma `1.0` sont présents et valides ;
//! les champs supplémentaires inconnus sont ignorés (compatibilité ascendante
//! dans la même version majeure).
//!
//! `SessionArchive::schema_version` (entier) est fixé à `1` à la lecture : le
//! versionnage du conteneur est porté par `manifest.json`.
//!
//! # Erreurs typées
//!
//! - `empty_archive` : archive sans document ni aucun contenu, ou octets vides ;
//! - `unsupported_schema` : version majeure inconnue ;
//! - `corrupt_archive` : ZIP, manifeste JSON ou index de tuiles illisible,
//!   chemin dangereux/inattendu, entrée manquante ou incohérente ;
//! - `invalid_tile` : taille de tuile incorrecte (autre que 262 144 octets) ou
//!   coordonnées hors grille ;
//! - `archive_too_large` : borne de robustesse dépassée (manifeste, index,
//!   nombre d'entrées, total décompressé, dimensions/pixels hors limites) ;
//! - `io_error` : échec d'accès au système de fichiers ;
//! - `invalid_archive` : état non sérialisable à l'écriture (identifiant vide,
//!   flottant non fini).
//!
//! # Garde-fous de lecture
//!
//! La lecture est conçue pour un corpus malformé ou hostile : taille du
//! manifeste et des index bornée, nombre d'entrées borné, budget total
//! d'octets décompressés vérifié au fil de la lecture (sans faire confiance
//! aux tailles déclarées), dimensions canvas/grilles bornées en pixels. Toute
//! violation renvoie une erreur typée sans panique ni allocation non bornée.
//!
//! # Préférences persistantes
//!
//! Les préférences d'interface (dont `undo_depth`) sont encodées dans un
//! fichier de configuration JSON séparé via [`write_preferences_file`] /
//! [`read_preferences_file`]. Le format est rétrocompatible : chaque champ
//! absent prend sa valeur par défaut, et les champs inconnus sont ignorés.
//!
//! # Écriture atomique
//!
//! [`write_archive_file`] crée le répertoire parent si nécessaire, écrit dans
//! un fichier temporaire unique du même dossier, appelle `sync_all`, puis
//! renomme atomiquement sur la cible ; le temporaire est supprimé en cas
//! d'échec.

use std::collections::{BTreeMap, HashSet};
use std::fs::{self, OpenOptions};
use std::io::{Cursor, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

use pixelity_app::archive::PersistedPreferences;
use pixelity_app::SessionArchive;
use pixelity_core::text::{DEFAULT_TEXT_BOX_HEIGHT, DEFAULT_TEXT_BOX_WIDTH};
use pixelity_core::{
    AdjustmentInfo, Affine, AppliedAdjustment, Bevel, ContentMap, ControlStore, ControlValue,
    CropSpec, Document, DropShadow, EffectInstance, Fill, FillRule, Glow, GradientStop,
    InnerShadow, Layer, LayerKind, LayerStyle, LineCap, LineJoin, PathNode, PathStroke, Rect,
    Rgba8, Satin, ShapeGeometry, ShapeKind, StrokePosition, StyleStroke, Subpath, TextAlign,
    TextCharacterRun, TextCharacterStyle, TextData, TextDirection, TextOrigin, TextOverflow,
    TextParagraphRun, TextParagraphStyle, TextRange, Tile, TileGrid, TileId, Vec2, VectorData,
    VectorPath, TILE_BYTES,
};
use serde::{Deserialize, Serialize};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, DateTime, ZipArchive, ZipWriter};

use crate::{IoError, IoResult};

/// Version de schéma écrite dans `manifest.json`.
pub const IMGN_SCHEMA_VERSION: &str = "1.0";

const MANIFEST_NAME: &str = "manifest.json";
const TILE_EXTENSION: &str = "imgnr";

/// Taille maximale acceptée pour `manifest.json` décompressé.
pub const MAX_MANIFEST_BYTES: usize = 4 * 1024 * 1024;
/// Taille maximale acceptée pour un index `tiles.json` décompressé.
pub const MAX_INDEX_BYTES: usize = 4 * 1024 * 1024;
/// Nombre maximal d'entrées ZIP dans une archive.
pub const MAX_ARCHIVE_ENTRIES: usize = 16_384;
/// Budget maximal d'octets décompressés lus dans une archive.
pub const MAX_ARCHIVE_UNCOMPRESSED_BYTES: u64 = 512 * 1024 * 1024;
/// Nombre maximal de pixels d'un canvas ou d'une grille de tuiles.
pub const MAX_ARCHIVE_PIXELS: u64 = 100_000_000;
/// Dimension maximale (largeur ou hauteur) d'un canvas ou d'une grille.
pub const MAX_ARCHIVE_DIMENSION: u32 = 32_768;
/// Taille maximale d'un fichier de préférences JSON.
pub const MAX_CONFIG_BYTES: usize = 1024 * 1024;
/// Version de schéma du fichier de préférences.
pub const PREFERENCES_SCHEMA_VERSION: u32 = 1;

// ---------------------------------------------------------------------------
// Manifeste sérialisable (pixelity-core n'a pas serde)
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Serialize, Deserialize)]
struct Manifest {
    schema_version: String,
    canvas: Option<CanvasManifest>,
    source_width: u32,
    source_height: u32,
    layers: Vec<LayerManifest>,
    selected_layer: Option<String>,
    applied_adjustments: Vec<AppliedAdjustmentManifest>,
    controls: Vec<ControlManifest>,
    crop: Option<CropManifest>,
    preview_bypass: bool,
    has_selection: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
struct PreferencesManifest {
    schema_version: u32,
    autosave: bool,
    autosave_seconds: u32,
    undo_depth: u32,
    language: String,
    theme_name: String,
    interpolation: String,
    brush_cursor: bool,
    tool_rail_side: String,
    compact_panels: bool,
}

impl Default for PreferencesManifest {
    fn default() -> Self {
        Self::from(&PersistedPreferences::default())
    }
}

impl From<&PersistedPreferences> for PreferencesManifest {
    fn from(preferences: &PersistedPreferences) -> Self {
        Self {
            schema_version: PREFERENCES_SCHEMA_VERSION,
            autosave: preferences.autosave,
            autosave_seconds: preferences.autosave_seconds,
            undo_depth: preferences.undo_depth,
            language: preferences.language.clone(),
            theme_name: preferences.theme_name.clone(),
            interpolation: preferences.interpolation.clone(),
            brush_cursor: preferences.brush_cursor,
            tool_rail_side: preferences.tool_rail_side.clone(),
            compact_panels: preferences.compact_panels,
        }
    }
}

impl From<PreferencesManifest> for PersistedPreferences {
    fn from(preferences: PreferencesManifest) -> Self {
        Self {
            autosave: preferences.autosave,
            autosave_seconds: preferences.autosave_seconds,
            undo_depth: preferences.undo_depth,
            language: preferences.language,
            theme_name: preferences.theme_name,
            interpolation: preferences.interpolation,
            brush_cursor: preferences.brush_cursor,
            tool_rail_side: preferences.tool_rail_side,
            compact_panels: preferences.compact_panels,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct CanvasManifest {
    name: String,
    width: u32,
    height: u32,
    resolution: f32,
    color_space: String,
    bit_depth: u8,
    /// Profil ICC brut éventuel (additif, absent des anciennes archives).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    icc_profile: Option<Vec<u8>>,
    seed: u32,
    dirty: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct LayerManifest {
    id: String,
    name: String,
    kind: String,
    opacity: f32,
    #[serde(default = "default_one")]
    fill_opacity: f32,
    blend: String,
    visible: bool,
    locked: bool,
    #[serde(default)]
    lock_transparency: bool,
    #[serde(default)]
    lock_position: bool,
    has_mask: bool,
    #[serde(default)]
    clipping: bool,
    #[serde(default = "default_one")]
    mask_density: f32,
    #[serde(default)]
    mask_feather: f32,
    #[serde(default)]
    mask_inverted: bool,
    #[serde(default = "default_true")]
    mask_linked: bool,
    #[serde(default)]
    mask_disabled: bool,
    depth: u32,
    subtitle: Option<String>,
    expanded: bool,
    transform: TransformManifest,
    adjustment_instance: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    vector: Option<VectorDataManifest>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    text: Option<TextDataManifest>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    styles: Option<LayerStyleManifest>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    fill: Option<FillManifest>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    vector_mask: Option<VectorDataManifest>,
    /// Pile ordonnée d'effets non destructifs (M8). `serde(default)` assure la
    /// lecture des archives antérieures à M8, où la clé est absente.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    effects: Vec<EffectInstanceManifest>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct EffectInstanceManifest {
    id: String,
    effect_id: String,
    #[serde(default = "default_effect_enabled")]
    enabled: bool,
}

fn default_effect_enabled() -> bool {
    true
}

fn default_one() -> f32 {
    1.0
}

fn default_true() -> bool {
    true
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
struct Vec2Manifest {
    x: f32,
    y: f32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct PathNodeManifest {
    point: Vec2Manifest,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    in_handle: Option<Vec2Manifest>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    out_handle: Option<Vec2Manifest>,
    #[serde(default)]
    smooth: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct SubpathManifest {
    #[serde(default)]
    nodes: Vec<PathNodeManifest>,
    #[serde(default)]
    closed: bool,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
struct VectorPathManifest {
    #[serde(default)]
    subpaths: Vec<SubpathManifest>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct ShapeGeometryManifest {
    kind: String,
    x: i32,
    y: i32,
    width: i32,
    height: i32,
    corner_radius: f32,
    sides: u32,
    inner_ratio: f32,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
struct GradientStopManifest {
    offset: f32,
    color: RgbaManifest,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum FillManifest {
    Solid {
        color: RgbaManifest,
    },
    LinearGradient {
        start: Vec2Manifest,
        end: Vec2Manifest,
        stops: Vec<GradientStopManifest>,
    },
    RadialGradient {
        center: Vec2Manifest,
        radius: f32,
        stops: Vec<GradientStopManifest>,
    },
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct PathStrokeManifest {
    color: RgbaManifest,
    width: f32,
    cap: String,
    join: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    dash: Vec<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    gradient: Option<FillManifest>,
    #[serde(default = "default_one")]
    opacity: f32,
}

fn default_fill_rule() -> String {
    "nonzero".to_string()
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct VectorDataManifest {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    shape: Option<ShapeGeometryManifest>,
    #[serde(default)]
    path: VectorPathManifest,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    fill: Option<FillManifest>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    stroke: Option<PathStrokeManifest>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    fills: Vec<FillManifest>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    strokes: Vec<PathStrokeManifest>,
    #[serde(default = "default_fill_rule")]
    fill_rule: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct DropShadowManifest {
    color: RgbaManifest,
    offset_x: f32,
    offset_y: f32,
    blur: f32,
    spread: f32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct StyleStrokeManifest {
    color: RgbaManifest,
    width: f32,
    position: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct GlowManifest {
    color: RgbaManifest,
    blur: f32,
    spread: f32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct BevelManifest {
    size: f32,
    angle_degrees: f32,
    altitude: f32,
    soften: f32,
    highlight_color: RgbaManifest,
    shadow_color: RgbaManifest,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct SatinManifest {
    color: RgbaManifest,
    angle_degrees: f32,
    distance: f32,
    size: f32,
    blur: f32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct LayerStyleManifest {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    stroke: Option<StyleStrokeManifest>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    strokes: Vec<StyleStrokeManifest>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    shadows: Vec<DropShadowManifest>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    fill: Option<FillManifest>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    inner_shadows: Vec<DropShadowManifest>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    outer_glow: Option<GlowManifest>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    inner_glow: Option<GlowManifest>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    bevel: Option<BevelManifest>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    satin: Option<SatinManifest>,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
struct TextRangeManifest {
    start: u32,
    length: u32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct TextCharacterStyleManifest {
    font_family: String,
    font_size: f32,
    font_weight: u32,
    italic: bool,
    color: RgbaManifest,
    tracking: f32,
    kerning: f32,
    baseline_shift: f32,
    horizontal_scale: f32,
    vertical_scale: f32,
    ligatures: bool,
    underline: bool,
    strikethrough: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct TextCharacterRunManifest {
    range: TextRangeManifest,
    style: TextCharacterStyleManifest,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct TextParagraphStyleManifest {
    align: String,
    line_height: f32,
    space_before: f32,
    space_after: f32,
    first_line_indent: f32,
    start_indent: f32,
    end_indent: f32,
    hyphenation: bool,
    direction: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct TextParagraphRunManifest {
    range: TextRangeManifest,
    style: TextParagraphStyleManifest,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct TextDataManifest {
    content: String,
    font_family: String,
    font_size: f32,
    font_weight: u32,
    color: RgbaManifest,
    align: String,
    tracking: f32,
    line_height: f32,
    ligatures: bool,
    position: Vec2Manifest,
    /// Ancienne largeur maximale (compatibilité schéma 1.0) : reflète
    /// `box_width` à l'écriture et sert de repli à la lecture.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    max_width: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    box_width: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    box_height: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    overflow: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    italic: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    kerning: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    baseline_shift: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    horizontal_scale: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    vertical_scale: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    underline: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    strikethrough: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    space_before: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    space_after: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    first_line_indent: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    start_indent: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    end_indent: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    hyphenation: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    direction: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    origin: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    point_origin: Option<Vec2Manifest>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    character_runs: Vec<TextCharacterRunManifest>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    paragraph_runs: Vec<TextParagraphRunManifest>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    path_layer_id: Option<String>,
    #[serde(default)]
    path_offset: f32,
    #[serde(default)]
    path_flip: bool,
    #[serde(default)]
    path_spacing: f32,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
struct TransformManifest {
    a: f32,
    b: f32,
    c: f32,
    d: f32,
    e: f32,
    f: f32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct AppliedAdjustmentManifest {
    instance_id: String,
    info: AdjustmentInfoManifest,
    enabled: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct AdjustmentInfoManifest {
    id: String,
    name: String,
    category: String,
    summary: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct ControlManifest {
    owner_id: String,
    control_id: String,
    value: ControlValueManifest,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum ControlValueManifest {
    Number { value: f64 },
    Choice { value: String },
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
struct CropManifest {
    x: f32,
    y: f32,
    width: u32,
    height: u32,
    angle_degrees: f32,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
struct RgbaManifest {
    r: u8,
    g: u8,
    b: u8,
    a: u8,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct TilesIndex {
    width: u32,
    height: u32,
    #[serde(default, skip_serializing_if = "is_false")]
    unbounded: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    content_bounds: Option<GridBoundsManifest>,
    tiles: Vec<TileRef>,
}

fn is_false(value: &bool) -> bool {
    !*value
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
struct GridBoundsManifest {
    x: i32,
    y: i32,
    width: i32,
    height: i32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct TileRef {
    x: i32,
    y: i32,
    path: String,
}

// ---------------------------------------------------------------------------
// Conversions domaine ↔ manifeste
// ---------------------------------------------------------------------------

impl From<&Document> for CanvasManifest {
    fn from(document: &Document) -> Self {
        Self {
            name: document.name.clone(),
            width: document.width,
            height: document.height,
            resolution: document.resolution,
            color_space: document.color_space.clone(),
            bit_depth: document.bit_depth,
            icc_profile: document.icc_profile.clone(),
            seed: document.seed,
            dirty: document.dirty,
        }
    }
}

impl From<CanvasManifest> for Document {
    fn from(canvas: CanvasManifest) -> Self {
        Self {
            name: canvas.name,
            width: canvas.width,
            height: canvas.height,
            resolution: canvas.resolution,
            color_space: canvas.color_space,
            bit_depth: canvas.bit_depth,
            icc_profile: canvas.icc_profile,
            seed: canvas.seed,
            dirty: canvas.dirty,
        }
    }
}

impl From<&Affine> for TransformManifest {
    fn from(transform: &Affine) -> Self {
        Self {
            a: transform.a,
            b: transform.b,
            c: transform.c,
            d: transform.d,
            e: transform.e,
            f: transform.f,
        }
    }
}

impl From<TransformManifest> for Affine {
    fn from(transform: TransformManifest) -> Self {
        Self {
            a: transform.a,
            b: transform.b,
            c: transform.c,
            d: transform.d,
            e: transform.e,
            f: transform.f,
        }
    }
}

impl From<&Layer> for LayerManifest {
    fn from(layer: &Layer) -> Self {
        Self {
            id: layer.id.clone(),
            name: layer.name.clone(),
            kind: layer.kind.as_str().to_string(),
            opacity: layer.opacity,
            fill_opacity: layer.fill_opacity,
            blend: layer.blend.clone(),
            visible: layer.visible,
            locked: layer.locked,
            lock_transparency: layer.lock_transparency,
            lock_position: layer.lock_position,
            has_mask: layer.has_mask,
            clipping: layer.clipping,
            mask_density: layer.mask_density,
            mask_feather: layer.mask_feather,
            mask_inverted: layer.mask_inverted,
            mask_linked: layer.mask_linked,
            mask_disabled: layer.mask_disabled,
            depth: layer.depth,
            subtitle: layer.subtitle.clone(),
            expanded: layer.expanded,
            transform: TransformManifest::from(&layer.transform),
            adjustment_instance: layer.adjustment_instance.clone(),
            vector: layer
                .vector
                .as_ref()
                .map(|vector| VectorDataManifest::from(vector.clone())),
            text: layer
                .text
                .as_ref()
                .map(|text| TextDataManifest::from(text.clone())),
            styles: layer
                .styles
                .as_ref()
                .map(|styles| LayerStyleManifest::from(styles.clone())),
            fill: layer.fill.clone().map(FillManifest::from),
            vector_mask: layer
                .vector_mask
                .as_ref()
                .map(|mask| VectorDataManifest::from(mask.clone())),
            effects: layer
                .effects
                .iter()
                .map(EffectInstanceManifest::from)
                .collect(),
        }
    }
}

impl From<&EffectInstance> for EffectInstanceManifest {
    fn from(effect: &EffectInstance) -> Self {
        Self {
            id: effect.id.clone(),
            effect_id: effect.effect_id.clone(),
            enabled: effect.enabled,
        }
    }
}

impl From<EffectInstanceManifest> for EffectInstance {
    fn from(effect: EffectInstanceManifest) -> Self {
        Self {
            id: effect.id,
            effect_id: effect.effect_id,
            enabled: effect.enabled,
        }
    }
}

impl TryFrom<LayerManifest> for Layer {
    type Error = IoError;

    fn try_from(layer: LayerManifest) -> Result<Self, Self::Error> {
        let kind = LayerKind::parse(&layer.kind)
            .ok_or_else(|| corrupt(format!("nature de calque inconnue : {}", layer.kind)))?;
        Ok(Self {
            id: layer.id,
            name: layer.name,
            kind,
            opacity: layer.opacity,
            fill_opacity: layer.fill_opacity.clamp(0.0, 1.0),
            blend: layer.blend,
            visible: layer.visible,
            locked: layer.locked,
            lock_transparency: layer.lock_transparency,
            lock_position: layer.lock_position,
            has_mask: layer.has_mask,
            clipping: layer.clipping,
            mask_density: layer.mask_density.clamp(0.0, 1.0),
            mask_feather: layer.mask_feather.max(0.0),
            mask_inverted: layer.mask_inverted,
            mask_linked: layer.mask_linked,
            mask_disabled: layer.mask_disabled,
            depth: layer.depth,
            subtitle: layer.subtitle,
            expanded: layer.expanded,
            transform: Affine::from(layer.transform),
            adjustment_instance: layer.adjustment_instance,
            vector: layer.vector.map(TryInto::try_into).transpose()?,
            text: layer.text.map(TryInto::try_into).transpose()?,
            styles: layer.styles.map(TryInto::try_into).transpose()?,
            fill: layer.fill.map(Fill::from),
            vector_mask: layer.vector_mask.map(TryInto::try_into).transpose()?,
            effects: layer
                .effects
                .into_iter()
                .map(EffectInstance::from)
                .collect(),
            bounds: Rect::empty(),
        })
    }
}

// --- conversions vectorielles, texte et styles (M7) -----------------------

impl From<Vec2> for Vec2Manifest {
    fn from(point: Vec2) -> Self {
        Self {
            x: point.x,
            y: point.y,
        }
    }
}

impl From<Vec2Manifest> for Vec2 {
    fn from(point: Vec2Manifest) -> Self {
        Self {
            x: point.x,
            y: point.y,
        }
    }
}

impl From<PathNode> for PathNodeManifest {
    fn from(node: PathNode) -> Self {
        Self {
            point: node.point.into(),
            in_handle: node.in_handle.map(Into::into),
            out_handle: node.out_handle.map(Into::into),
            smooth: node.smooth,
        }
    }
}

impl From<PathNodeManifest> for PathNode {
    fn from(node: PathNodeManifest) -> Self {
        Self {
            point: node.point.into(),
            in_handle: node.in_handle.map(Into::into),
            out_handle: node.out_handle.map(Into::into),
            smooth: node.smooth,
        }
    }
}

impl From<Subpath> for SubpathManifest {
    fn from(subpath: Subpath) -> Self {
        Self {
            nodes: subpath.nodes.into_iter().map(Into::into).collect(),
            closed: subpath.closed,
        }
    }
}

impl From<SubpathManifest> for Subpath {
    fn from(subpath: SubpathManifest) -> Self {
        Self {
            nodes: subpath.nodes.into_iter().map(Into::into).collect(),
            closed: subpath.closed,
        }
    }
}

impl From<VectorPath> for VectorPathManifest {
    fn from(path: VectorPath) -> Self {
        Self {
            subpaths: path.subpaths.into_iter().map(Into::into).collect(),
        }
    }
}

impl From<VectorPathManifest> for VectorPath {
    fn from(path: VectorPathManifest) -> Self {
        Self {
            subpaths: path.subpaths.into_iter().map(Into::into).collect(),
        }
    }
}

impl From<ShapeGeometry> for ShapeGeometryManifest {
    fn from(shape: ShapeGeometry) -> Self {
        Self {
            kind: shape.kind.as_str().to_string(),
            x: shape.rect.x,
            y: shape.rect.y,
            width: shape.rect.width,
            height: shape.rect.height,
            corner_radius: shape.corner_radius,
            sides: shape.sides,
            inner_ratio: shape.inner_ratio,
        }
    }
}

impl TryFrom<ShapeGeometryManifest> for ShapeGeometry {
    type Error = IoError;

    fn try_from(shape: ShapeGeometryManifest) -> Result<Self, Self::Error> {
        let kind = ShapeKind::parse(&shape.kind)
            .ok_or_else(|| corrupt(format!("nature de forme inconnue : {}", shape.kind)))?;
        Ok(Self {
            kind,
            rect: Rect::new(shape.x, shape.y, shape.width, shape.height),
            corner_radius: shape.corner_radius,
            sides: shape.sides,
            inner_ratio: shape.inner_ratio,
        })
    }
}

impl From<GradientStop> for GradientStopManifest {
    fn from(stop: GradientStop) -> Self {
        Self {
            offset: stop.offset,
            color: stop.color.into(),
        }
    }
}

impl From<GradientStopManifest> for GradientStop {
    fn from(stop: GradientStopManifest) -> Self {
        Self {
            offset: stop.offset,
            color: stop.color.into(),
        }
    }
}

impl From<Fill> for FillManifest {
    fn from(fill: Fill) -> Self {
        match fill {
            Fill::Solid(color) => Self::Solid {
                color: color.into(),
            },
            Fill::LinearGradient { start, end, stops } => Self::LinearGradient {
                start: start.into(),
                end: end.into(),
                stops: stops.into_iter().map(Into::into).collect(),
            },
            Fill::RadialGradient {
                center,
                radius,
                stops,
            } => Self::RadialGradient {
                center: center.into(),
                radius,
                stops: stops.into_iter().map(Into::into).collect(),
            },
        }
    }
}

impl From<FillManifest> for Fill {
    fn from(fill: FillManifest) -> Self {
        match fill {
            FillManifest::Solid { color } => Self::Solid(color.into()),
            FillManifest::LinearGradient { start, end, stops } => Self::LinearGradient {
                start: start.into(),
                end: end.into(),
                stops: stops.into_iter().map(Into::into).collect(),
            },
            FillManifest::RadialGradient {
                center,
                radius,
                stops,
            } => Self::RadialGradient {
                center: center.into(),
                radius,
                stops: stops.into_iter().map(Into::into).collect(),
            },
        }
    }
}

impl From<PathStroke> for PathStrokeManifest {
    fn from(stroke: PathStroke) -> Self {
        let opacity = stroke.clamped_opacity();
        Self {
            color: stroke.color.into(),
            width: stroke.width,
            cap: stroke.cap.as_str().to_string(),
            join: stroke.join.as_str().to_string(),
            dash: stroke.dash,
            gradient: stroke.gradient.map(Into::into),
            opacity,
        }
    }
}

impl TryFrom<PathStrokeManifest> for PathStroke {
    type Error = IoError;

    fn try_from(stroke: PathStrokeManifest) -> Result<Self, Self::Error> {
        let cap = LineCap::parse(&stroke.cap)
            .ok_or_else(|| corrupt(format!("extrémité de contour inconnue : {}", stroke.cap)))?;
        let join = LineJoin::parse(&stroke.join)
            .ok_or_else(|| corrupt(format!("jonction de contour inconnue : {}", stroke.join)))?;
        let opacity = if stroke.opacity.is_finite() {
            stroke.opacity.clamp(0.0, 1.0)
        } else {
            1.0
        };
        Ok(Self {
            color: stroke.color.into(),
            width: stroke.width,
            cap,
            join,
            dash: stroke.dash,
            gradient: stroke.gradient.map(Into::into),
            opacity,
        })
    }
}

impl From<VectorData> for VectorDataManifest {
    fn from(mut data: VectorData) -> Self {
        data.normalize_fills_strokes();
        Self {
            shape: data.shape.map(Into::into),
            path: data.path.into(),
            fill: data.fill.map(Into::into),
            stroke: data.stroke.map(Into::into),
            fills: data.fills.into_iter().map(Into::into).collect(),
            strokes: data.strokes.into_iter().map(Into::into).collect(),
            fill_rule: match data.fill_rule {
                FillRule::NonZero => "nonzero".to_string(),
                FillRule::EvenOdd => "evenodd".to_string(),
            },
        }
    }
}

impl TryFrom<VectorDataManifest> for VectorData {
    type Error = IoError;

    fn try_from(data: VectorDataManifest) -> Result<Self, Self::Error> {
        let fill_rule = match data.fill_rule.as_str() {
            "nonzero" => FillRule::NonZero,
            "evenodd" => FillRule::EvenOdd,
            other => return Err(corrupt(format!("règle de remplissage inconnue : {other}"))),
        };
        let mut converted = Self {
            shape: data.shape.map(TryInto::try_into).transpose()?,
            path: data.path.into(),
            fill: data.fill.map(Into::into),
            stroke: data.stroke.map(TryInto::try_into).transpose()?,
            fills: data.fills.into_iter().map(Into::into).collect(),
            strokes: data
                .strokes
                .into_iter()
                .map(TryInto::try_into)
                .collect::<Result<Vec<_>, _>>()?,
            fill_rule,
        };
        converted.normalize_fills_strokes();
        Ok(converted)
    }
}

impl From<DropShadow> for DropShadowManifest {
    fn from(shadow: DropShadow) -> Self {
        Self {
            color: shadow.color.into(),
            offset_x: shadow.offset_x,
            offset_y: shadow.offset_y,
            blur: shadow.blur,
            spread: shadow.spread,
        }
    }
}

impl From<DropShadowManifest> for DropShadow {
    fn from(shadow: DropShadowManifest) -> Self {
        Self {
            color: shadow.color.into(),
            offset_x: shadow.offset_x,
            offset_y: shadow.offset_y,
            blur: shadow.blur,
            spread: shadow.spread,
        }
    }
}

impl From<StyleStroke> for StyleStrokeManifest {
    fn from(stroke: StyleStroke) -> Self {
        Self {
            color: stroke.color.into(),
            width: stroke.width,
            position: stroke.position.as_str().to_string(),
        }
    }
}

impl TryFrom<StyleStrokeManifest> for StyleStroke {
    type Error = IoError;

    fn try_from(stroke: StyleStrokeManifest) -> Result<Self, Self::Error> {
        let position = StrokePosition::parse(&stroke.position).ok_or_else(|| {
            corrupt(format!(
                "position de contour de style inconnue : {}",
                stroke.position
            ))
        })?;
        Ok(Self {
            color: stroke.color.into(),
            width: stroke.width,
            position,
        })
    }
}

impl From<InnerShadow> for DropShadowManifest {
    fn from(shadow: InnerShadow) -> Self {
        Self {
            color: shadow.color.into(),
            offset_x: shadow.offset_x,
            offset_y: shadow.offset_y,
            blur: shadow.blur,
            spread: shadow.spread,
        }
    }
}

impl From<DropShadowManifest> for InnerShadow {
    fn from(shadow: DropShadowManifest) -> Self {
        Self {
            color: shadow.color.into(),
            offset_x: shadow.offset_x,
            offset_y: shadow.offset_y,
            blur: shadow.blur,
            spread: shadow.spread,
        }
    }
}

impl From<Glow> for GlowManifest {
    fn from(glow: Glow) -> Self {
        Self {
            color: glow.color.into(),
            blur: glow.blur,
            spread: glow.spread,
        }
    }
}

impl From<GlowManifest> for Glow {
    fn from(glow: GlowManifest) -> Self {
        Self {
            color: glow.color.into(),
            blur: glow.blur,
            spread: glow.spread,
        }
    }
}

impl From<Bevel> for BevelManifest {
    fn from(bevel: Bevel) -> Self {
        Self {
            size: bevel.size,
            angle_degrees: bevel.angle_degrees,
            altitude: bevel.altitude,
            soften: bevel.soften,
            highlight_color: bevel.highlight_color.into(),
            shadow_color: bevel.shadow_color.into(),
        }
    }
}

impl From<BevelManifest> for Bevel {
    fn from(bevel: BevelManifest) -> Self {
        Self {
            size: bevel.size,
            angle_degrees: bevel.angle_degrees,
            altitude: bevel.altitude,
            soften: bevel.soften,
            highlight_color: bevel.highlight_color.into(),
            shadow_color: bevel.shadow_color.into(),
        }
    }
}

impl From<Satin> for SatinManifest {
    fn from(satin: Satin) -> Self {
        Self {
            color: satin.color.into(),
            angle_degrees: satin.angle_degrees,
            distance: satin.distance,
            size: satin.size,
            blur: satin.blur,
        }
    }
}

impl From<SatinManifest> for Satin {
    fn from(satin: SatinManifest) -> Self {
        Self {
            color: satin.color.into(),
            angle_degrees: satin.angle_degrees,
            distance: satin.distance,
            size: satin.size,
            blur: satin.blur,
        }
    }
}

impl From<LayerStyle> for LayerStyleManifest {
    fn from(mut style: LayerStyle) -> Self {
        style.normalize_strokes();
        Self {
            stroke: style.stroke.map(Into::into),
            strokes: style.strokes.into_iter().map(Into::into).collect(),
            shadows: style.shadows.into_iter().map(Into::into).collect(),
            fill: style.fill.map(Into::into),
            inner_shadows: style.inner_shadows.into_iter().map(Into::into).collect(),
            outer_glow: style.outer_glow.map(Into::into),
            inner_glow: style.inner_glow.map(Into::into),
            bevel: style.bevel.map(Into::into),
            satin: style.satin.map(Into::into),
        }
    }
}

impl TryFrom<LayerStyleManifest> for LayerStyle {
    type Error = IoError;

    fn try_from(style: LayerStyleManifest) -> Result<Self, Self::Error> {
        let mut converted = Self {
            stroke: style.stroke.map(TryInto::try_into).transpose()?,
            strokes: style
                .strokes
                .into_iter()
                .map(TryInto::try_into)
                .collect::<Result<Vec<_>, _>>()?,
            shadows: style.shadows.into_iter().map(Into::into).collect(),
            fill: style.fill.map(Into::into),
            inner_shadows: style.inner_shadows.into_iter().map(Into::into).collect(),
            outer_glow: style.outer_glow.map(Into::into),
            inner_glow: style.inner_glow.map(Into::into),
            bevel: style.bevel.map(Into::into),
            satin: style.satin.map(Into::into),
        };
        converted.normalize_strokes();
        Ok(converted)
    }
}

impl From<TextData> for TextDataManifest {
    fn from(text: TextData) -> Self {
        let color: RgbaManifest = text.color.into();
        let max_width = Some(text.box_width);
        let box_width = Some(text.box_width);
        let box_height = Some(text.box_height);
        let overflow = Some(text.overflow.as_str().to_string());
        let italic = Some(text.italic);
        let kerning = Some(text.kerning);
        let baseline_shift = Some(text.baseline_shift);
        let horizontal_scale = Some(text.horizontal_scale);
        let vertical_scale = Some(text.vertical_scale);
        let underline = Some(text.underline);
        let strikethrough = Some(text.strikethrough);
        let space_before = Some(text.space_before);
        let space_after = Some(text.space_after);
        let first_line_indent = Some(text.first_line_indent);
        let start_indent = Some(text.start_indent);
        let end_indent = Some(text.end_indent);
        let hyphenation = Some(text.hyphenation);
        let direction = Some(text.direction.as_str().to_string());
        let origin = Some(text.origin.as_str().to_string());
        let point_origin = text.point_origin.map(Into::into);
        let character_runs = text
            .character_runs
            .into_iter()
            .map(|run| TextCharacterRunManifest {
                range: TextRangeManifest {
                    start: run.range.start,
                    length: run.range.length,
                },
                style: TextCharacterStyleManifest {
                    font_family: run.style.font_family,
                    font_size: run.style.font_size,
                    font_weight: run.style.font_weight,
                    italic: run.style.italic,
                    color: run.style.color.into(),
                    tracking: run.style.tracking,
                    kerning: run.style.kerning,
                    baseline_shift: run.style.baseline_shift,
                    horizontal_scale: run.style.horizontal_scale,
                    vertical_scale: run.style.vertical_scale,
                    ligatures: run.style.ligatures,
                    underline: run.style.underline,
                    strikethrough: run.style.strikethrough,
                },
            })
            .collect();
        let paragraph_runs = text
            .paragraph_runs
            .into_iter()
            .map(|run| TextParagraphRunManifest {
                range: TextRangeManifest {
                    start: run.range.start,
                    length: run.range.length,
                },
                style: TextParagraphStyleManifest {
                    align: run.style.align.as_str().to_string(),
                    line_height: run.style.line_height,
                    space_before: run.style.space_before,
                    space_after: run.style.space_after,
                    first_line_indent: run.style.first_line_indent,
                    start_indent: run.style.start_indent,
                    end_indent: run.style.end_indent,
                    hyphenation: run.style.hyphenation,
                    direction: run.style.direction.as_str().to_string(),
                },
            })
            .collect();
        Self {
            content: text.content,
            font_family: text.font_family,
            font_size: text.font_size,
            font_weight: text.font_weight,
            color,
            align: text.align.as_str().to_string(),
            tracking: text.tracking,
            line_height: text.line_height,
            ligatures: text.ligatures,
            position: text.position.into(),
            max_width,
            box_width,
            box_height,
            overflow,
            italic,
            kerning,
            baseline_shift,
            horizontal_scale,
            vertical_scale,
            underline,
            strikethrough,
            space_before,
            space_after,
            first_line_indent,
            start_indent,
            end_indent,
            hyphenation,
            direction,
            origin,
            point_origin,
            character_runs,
            paragraph_runs,
            path_layer_id: text.path_layer_id,
            path_offset: text.path_offset,
            path_flip: text.path_flip,
            path_spacing: text.path_spacing,
        }
    }
}

impl TryFrom<TextDataManifest> for TextData {
    type Error = IoError;

    fn try_from(text: TextDataManifest) -> Result<Self, Self::Error> {
        let align = TextAlign::parse(&text.align)
            .ok_or_else(|| corrupt(format!("alignement de texte inconnu : {}", text.align)))?;
        let overflow = match text.overflow.as_deref() {
            Some(value) => TextOverflow::parse(value)
                .ok_or_else(|| corrupt(format!("débordement de texte inconnu : {value}")))?,
            None => TextOverflow::Clip,
        };
        let direction = match text.direction.as_deref() {
            Some(value) => TextDirection::parse(value)
                .ok_or_else(|| corrupt(format!("direction de texte inconnue : {value}")))?,
            None => TextDirection::Ltr,
        };
        let legacy_max_width = text
            .max_width
            .filter(|value| value.is_finite() && *value > 0.0);
        let origin = match text.origin.as_deref() {
            Some(value) => TextOrigin::parse(value)
                .ok_or_else(|| corrupt(format!("origine de texte inconnue : {value}")))?,
            None if legacy_max_width.is_none() => TextOrigin::Point,
            None => TextOrigin::Paragraph,
        };
        let box_width = text
            .box_width
            .or(legacy_max_width)
            .filter(|value| value.is_finite() && *value > 0.0)
            .unwrap_or(DEFAULT_TEXT_BOX_WIDTH);
        let box_height = text
            .box_height
            .filter(|value| value.is_finite() && *value > 0.0)
            .unwrap_or(DEFAULT_TEXT_BOX_HEIGHT);
        let character_runs = text
            .character_runs
            .into_iter()
            .map(|run| TextCharacterRun {
                range: TextRange::new(run.range.start, run.range.length),
                style: TextCharacterStyle {
                    font_family: run.style.font_family,
                    font_size: run.style.font_size,
                    font_weight: run.style.font_weight,
                    italic: run.style.italic,
                    color: run.style.color.into(),
                    tracking: run.style.tracking,
                    kerning: run.style.kerning,
                    baseline_shift: run.style.baseline_shift,
                    horizontal_scale: run.style.horizontal_scale,
                    vertical_scale: run.style.vertical_scale,
                    ligatures: run.style.ligatures,
                    underline: run.style.underline,
                    strikethrough: run.style.strikethrough,
                },
            })
            .collect::<Vec<_>>();
        let mut paragraph_runs = Vec::with_capacity(text.paragraph_runs.len());
        for run in text.paragraph_runs {
            let run_align = TextAlign::parse(&run.style.align).ok_or_else(|| {
                corrupt(format!(
                    "alignement de paragraphe inconnu : {}",
                    run.style.align
                ))
            })?;
            let run_direction = TextDirection::parse(&run.style.direction).ok_or_else(|| {
                corrupt(format!(
                    "direction de paragraphe inconnue : {}",
                    run.style.direction
                ))
            })?;
            paragraph_runs.push(TextParagraphRun {
                range: TextRange::new(run.range.start, run.range.length),
                style: TextParagraphStyle {
                    align: run_align,
                    line_height: run.style.line_height,
                    space_before: run.style.space_before,
                    space_after: run.style.space_after,
                    first_line_indent: run.style.first_line_indent,
                    start_indent: run.style.start_indent,
                    end_indent: run.style.end_indent,
                    hyphenation: run.style.hyphenation,
                    direction: run_direction,
                },
            });
        }
        Ok(Self {
            content: text.content,
            position: text.position.into(),
            box_width,
            box_height,
            overflow,
            font_family: text.font_family,
            font_size: text.font_size,
            font_weight: text.font_weight,
            italic: text.italic.unwrap_or(false),
            color: text.color.into(),
            align,
            tracking: text.tracking,
            kerning: text.kerning.unwrap_or(0.0),
            baseline_shift: text.baseline_shift.unwrap_or(0.0),
            horizontal_scale: text.horizontal_scale.unwrap_or(1.0),
            vertical_scale: text.vertical_scale.unwrap_or(1.0),
            line_height: text.line_height,
            ligatures: text.ligatures,
            underline: text.underline.unwrap_or(false),
            strikethrough: text.strikethrough.unwrap_or(false),
            space_before: text.space_before.unwrap_or(0.0),
            space_after: text.space_after.unwrap_or(0.0),
            first_line_indent: text.first_line_indent.unwrap_or(0.0),
            start_indent: text.start_indent.unwrap_or(0.0),
            end_indent: text.end_indent.unwrap_or(0.0),
            hyphenation: text.hyphenation.unwrap_or(false),
            direction,
            origin,
            point_origin: text.point_origin.map(Into::into),
            character_runs,
            paragraph_runs,
            path_layer_id: text.path_layer_id,
            path_offset: text.path_offset,
            path_flip: text.path_flip,
            path_spacing: text.path_spacing,
        })
    }
}

impl From<&AppliedAdjustment> for AppliedAdjustmentManifest {
    fn from(applied: &AppliedAdjustment) -> Self {
        Self {
            instance_id: applied.instance_id.clone(),
            info: AdjustmentInfoManifest {
                id: applied.info.id.clone(),
                name: applied.info.name.clone(),
                category: applied.info.category.clone(),
                summary: applied.info.summary.clone(),
            },
            enabled: applied.enabled,
        }
    }
}

impl From<AppliedAdjustmentManifest> for AppliedAdjustment {
    fn from(applied: AppliedAdjustmentManifest) -> Self {
        Self {
            instance_id: applied.instance_id,
            info: AdjustmentInfo::new(
                applied.info.id,
                applied.info.name,
                applied.info.category,
                applied.info.summary,
            ),
            enabled: applied.enabled,
        }
    }
}

impl From<&ControlValue> for ControlValueManifest {
    fn from(value: &ControlValue) -> Self {
        match value {
            ControlValue::Number(number) => Self::Number { value: *number },
            ControlValue::Choice(choice) => Self::Choice {
                value: choice.clone(),
            },
        }
    }
}

impl From<&CropSpec> for CropManifest {
    fn from(crop: &CropSpec) -> Self {
        Self {
            x: crop.x,
            y: crop.y,
            width: crop.width,
            height: crop.height,
            angle_degrees: crop.angle_degrees,
        }
    }
}

impl From<CropManifest> for CropSpec {
    fn from(crop: CropManifest) -> Self {
        Self {
            x: crop.x,
            y: crop.y,
            width: crop.width,
            height: crop.height,
            angle_degrees: crop.angle_degrees,
        }
    }
}

impl From<Rgba8> for RgbaManifest {
    fn from(color: Rgba8) -> Self {
        Self {
            r: color.r,
            g: color.g,
            b: color.b,
            a: color.a,
        }
    }
}

impl From<RgbaManifest> for Rgba8 {
    fn from(color: RgbaManifest) -> Self {
        Self::new(color.r, color.g, color.b, color.a)
    }
}

// ---------------------------------------------------------------------------
// Erreurs typées
// ---------------------------------------------------------------------------

fn corrupt(message: impl Into<String>) -> IoError {
    IoError::new("corrupt_archive", message)
}

fn invalid_tile(message: impl Into<String>) -> IoError {
    IoError::new("invalid_tile", message)
}

fn invalid_archive(message: impl Into<String>) -> IoError {
    IoError::new("invalid_archive", message)
}

fn archive_too_large(message: impl Into<String>) -> IoError {
    IoError::new("archive_too_large", message)
}

fn corrupt_config(message: impl Into<String>) -> IoError {
    IoError::new("corrupt_config", message)
}

fn io_error(message: impl Into<String>) -> IoError {
    IoError::new("io_error", message)
}

fn is_archive_empty(archive: &SessionArchive) -> bool {
    archive.document.is_none()
        && archive.layers.is_empty()
        && archive.content.is_empty()
        && archive.selection.is_none()
        && archive.applied_adjustments.is_empty()
        && archive.controls.is_empty()
}

// ---------------------------------------------------------------------------
// Manifeste ↔ SessionArchive
// ---------------------------------------------------------------------------

fn build_manifest(archive: &SessionArchive) -> IoResult<Manifest> {
    let mut controls = Vec::new();
    for (key, value) in archive.controls.entries() {
        let Some((owner_id, control_id)) = key.split_once('/') else {
            return Err(invalid_archive(format!("clé de contrôle invalide : {key}")));
        };
        controls.push(ControlManifest {
            owner_id: owner_id.to_string(),
            control_id: control_id.to_string(),
            value: ControlValueManifest::from(value),
        });
    }
    Ok(Manifest {
        schema_version: IMGN_SCHEMA_VERSION.to_string(),
        canvas: archive.document.as_ref().map(CanvasManifest::from),
        source_width: archive.source_width,
        source_height: archive.source_height,
        layers: archive.layers.iter().map(LayerManifest::from).collect(),
        selected_layer: archive.selected_layer.clone(),
        applied_adjustments: archive
            .applied_adjustments
            .iter()
            .map(AppliedAdjustmentManifest::from)
            .collect(),
        controls,
        crop: archive.crop.as_ref().map(CropManifest::from),
        preview_bypass: archive.preview_bypass,
        has_selection: archive.selection.is_some(),
    })
}

fn parse_schema_version(schema: &str) -> IoResult<(u32, u32)> {
    let Some((major, minor)) = schema.split_once('.') else {
        return Err(corrupt(format!(
            "schema_version invalide (MAJOR.MINOR attendu) : {schema}"
        )));
    };
    if major.is_empty()
        || minor.is_empty()
        || !major.bytes().all(|byte| byte.is_ascii_digit())
        || !minor.bytes().all(|byte| byte.is_ascii_digit())
    {
        return Err(corrupt(format!(
            "schema_version invalide (MAJOR.MINOR attendu) : {schema}"
        )));
    }
    let major = major
        .parse::<u32>()
        .map_err(|_| corrupt(format!("schema_version hors limites : {schema}")))?;
    let minor = minor
        .parse::<u32>()
        .map_err(|_| corrupt(format!("schema_version hors limites : {schema}")))?;
    Ok((major, minor))
}

fn decode_manifest(text: &str) -> IoResult<Manifest> {
    let value: serde_json::Value = serde_json::from_str(text)
        .map_err(|error| corrupt(format!("manifeste JSON invalide : {error}")))?;
    let schema = value
        .get("schema_version")
        .and_then(serde_json::Value::as_str)
        .ok_or_else(|| corrupt("manifest.json : schema_version absent ou non textuel"))?;
    let (major, _minor) = parse_schema_version(schema)?;
    if major != 1 {
        return Err(IoError::new(
            "unsupported_schema",
            format!("Version de schéma .pixelity non supportée : {schema} (majeure attendue : 1)."),
        ));
    }
    let manifest: Manifest = serde_json::from_value(value)
        .map_err(|error| corrupt(format!("manifest.json invalide : {error}")))?;
    if let Some(canvas) = manifest.canvas.as_ref() {
        validate_archive_dimensions(canvas.width, canvas.height, "canvas du manifeste")?;
    }
    if manifest.source_width != 0 || manifest.source_height != 0 {
        validate_archive_dimensions(
            manifest.source_width,
            manifest.source_height,
            "dimensions source du manifeste",
        )?;
    }
    Ok(manifest)
}

fn validate_archive_dimensions(width: u32, height: u32, label: &str) -> IoResult<()> {
    if width == 0 || height == 0 {
        return Err(corrupt(format!(
            "{label} : dimensions nulles ({width}×{height})"
        )));
    }
    if width > MAX_ARCHIVE_DIMENSION || height > MAX_ARCHIVE_DIMENSION {
        return Err(archive_too_large(format!(
            "{label} : dimension {width}×{height} supérieure à {MAX_ARCHIVE_DIMENSION}"
        )));
    }
    let pixels = u64::from(width) * u64::from(height);
    if pixels > MAX_ARCHIVE_PIXELS {
        return Err(archive_too_large(format!(
            "{label} : {pixels} pixels supérieurs à la limite {MAX_ARCHIVE_PIXELS}"
        )));
    }
    Ok(())
}

/// Budget cumulé d'octets décompressés pour toute la lecture d'une archive.
struct ArchiveBudget {
    remaining: u64,
}

impl ArchiveBudget {
    fn new() -> Self {
        Self {
            remaining: MAX_ARCHIVE_UNCOMPRESSED_BYTES,
        }
    }

    fn consume(&mut self, bytes: u64, label: &str) -> IoResult<()> {
        if bytes > self.remaining {
            return Err(archive_too_large(format!(
                "taille décompressée de l'archive dépassée en lisant {label} (limite {MAX_ARCHIVE_UNCOMPRESSED_BYTES} octets)"
            )));
        }
        self.remaining -= bytes;
        Ok(())
    }
}

fn read_entry_bounded<R: Read + ?Sized>(
    entry: &mut zip::read::ZipFile<'_, R>,
    name: &str,
    max_bytes: usize,
    budget: &mut ArchiveBudget,
    error_for_io: fn(String) -> IoError,
) -> IoResult<Vec<u8>> {
    if entry.size() > max_bytes as u64 {
        return Err(archive_too_large(format!(
            "{name} : taille annoncée {} supérieure à la limite {max_bytes}",
            entry.size()
        )));
    }
    let mut bytes = Vec::new();
    entry
        .by_ref()
        .take(max_bytes as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| error_for_io(format!("{name} illisible : {error}")))?;
    if bytes.len() > max_bytes {
        return Err(archive_too_large(format!(
            "{name} : taille décompressée supérieure à la limite {max_bytes}"
        )));
    }
    budget.consume(bytes.len() as u64, name)?;
    Ok(bytes)
}

// ---------------------------------------------------------------------------
// Chemins sûrs dans le ZIP
// ---------------------------------------------------------------------------

fn is_safe_char(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_'
}

/// Encode un identifiant de calque en un segment de chemin ZIP sûr.
fn encode_segment(id: &str) -> String {
    let mut encoded = String::with_capacity(id.len());
    for &byte in id.as_bytes() {
        if is_safe_char(byte) {
            encoded.push(byte as char);
        } else {
            encoded.push('%');
            const HEX: &[u8; 16] = b"0123456789ABCDEF";
            encoded.push(HEX[(byte >> 4) as usize] as char);
            encoded.push(HEX[(byte & 0x0F) as usize] as char);
        }
    }
    encoded
}

fn hex_value(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        _ => None,
    }
}

/// Décode un segment de chemin ZIP ; refuse toute forme non canonique.
fn decode_segment(segment: &str) -> Option<String> {
    if segment.is_empty() {
        return None;
    }
    let bytes = segment.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        let byte = bytes[index];
        if is_safe_char(byte) {
            decoded.push(byte);
            index += 1;
        } else if byte == b'%' {
            if index + 2 >= bytes.len() {
                return None;
            }
            let high = hex_value(bytes[index + 1])?;
            let low = hex_value(bytes[index + 2])?;
            decoded.push((high << 4) | low);
            index += 3;
        } else {
            return None;
        }
    }
    let decoded = String::from_utf8(decoded).ok()?;
    if decoded.is_empty() || encode_segment(&decoded) != segment {
        return None;
    }
    Some(decoded)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum EntryNameKind {
    Manifest,
    LayerIndex,
    MaskIndex,
    SelectionIndex,
    Tile,
}

/// Valide un nom d'entrée ZIP et refuse tout chemin inattendu ou dangereux.
fn classify_entry(name: &str) -> IoResult<EntryNameKind> {
    if name == MANIFEST_NAME {
        return Ok(EntryNameKind::Manifest);
    }
    if name.contains('\\') || name.starts_with('/') || name.contains("..") || name.contains('\0') {
        return Err(corrupt(format!("chemin ZIP refusé : {name}")));
    }
    let parts: Vec<&str> = name.split('/').collect();
    match parts.as_slice() {
        ["layers", segment, file] | ["masks", segment, file] => {
            if decode_segment(segment).is_none() {
                return Err(corrupt(format!("segment de calque invalide : {name}")));
            }
            let is_layer = parts[0] == "layers";
            if *file == "tiles.json" {
                Ok(if is_layer {
                    EntryNameKind::LayerIndex
                } else {
                    EntryNameKind::MaskIndex
                })
            } else if parse_tile_file(file).is_some() {
                Ok(EntryNameKind::Tile)
            } else {
                Err(corrupt(format!("entrée ZIP inattendue : {name}")))
            }
        }
        ["selection", file] => {
            if *file == "tiles.json" {
                Ok(EntryNameKind::SelectionIndex)
            } else if parse_tile_file(file).is_some() {
                Ok(EntryNameKind::Tile)
            } else {
                Err(corrupt(format!("entrée ZIP inattendue : {name}")))
            }
        }
        _ => Err(corrupt(format!("chemin ZIP refusé : {name}"))),
    }
}

fn parse_tile_coord(value: &str) -> Option<i32> {
    if value.is_empty() {
        return None;
    }
    let (negative, digits) = match value.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, value),
    };
    if digits.is_empty() || !digits.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let parsed = value.parse::<i32>().ok()?;
    let canonical = if negative {
        format!("-{digits}")
    } else {
        digits.to_string()
    };
    if format!("{parsed}") != canonical {
        return None;
    }
    Some(parsed)
}

fn parse_tile_file(file: &str) -> Option<(i32, i32)> {
    let stem = file.strip_suffix(&format!(".{TILE_EXTENSION}"))?;
    let (x, y) = stem.split_once('_')?;
    let x = parse_tile_coord(x)?;
    let y = parse_tile_coord(y)?;
    if format!("{x}_{y}.{TILE_EXTENSION}") != file {
        return None;
    }
    Some((x, y))
}

// ---------------------------------------------------------------------------
// Écriture / lecture des grilles de tuiles
// ---------------------------------------------------------------------------

fn file_options() -> SimpleFileOptions {
    SimpleFileOptions::default()
        .compression_method(CompressionMethod::Deflated)
        .last_modified_time(DateTime::default())
}

fn write_zip_entry<W: Write + std::io::Seek>(
    zip: &mut ZipWriter<W>,
    name: &str,
    bytes: &[u8],
) -> IoResult<()> {
    zip.start_file(name, file_options())
        .map_err(|error| io_error(format!("écriture ZIP ({name}) : {error}")))?;
    zip.write_all(bytes)
        .map_err(|error| io_error(format!("écriture ZIP ({name}) : {error}")))
}

fn write_grid<W: Write + std::io::Seek>(
    zip: &mut ZipWriter<W>,
    prefix: &str,
    grid: &TileGrid,
) -> IoResult<()> {
    let unbounded = grid.is_unbounded();
    let mut tiles = Vec::new();
    for (id, tile) in grid.iter_tiles() {
        let x = if unbounded {
            id.signed_x()
        } else {
            id.x as i32
        };
        let y = if unbounded {
            id.signed_y()
        } else {
            id.y as i32
        };
        let path = format!("{prefix}/{x}_{y}.{TILE_EXTENSION}");
        tiles.push(TileRef {
            x,
            y,
            path: path.clone(),
        });
        write_zip_entry(zip, &path, tile.as_bytes())?;
    }
    let content_bounds = if unbounded {
        let rect = grid.content_rect();
        (!rect.is_empty()).then_some(GridBoundsManifest {
            x: rect.x,
            y: rect.y,
            width: rect.width,
            height: rect.height,
        })
    } else {
        None
    };
    let index = TilesIndex {
        width: if unbounded { 0 } else { grid.width() },
        height: if unbounded { 0 } else { grid.height() },
        unbounded,
        content_bounds,
        tiles,
    };
    let index_json = serde_json::to_vec_pretty(&index)
        .map_err(|error| invalid_archive(format!("index de tuiles non sérialisable : {error}")))?;
    write_zip_entry(zip, &format!("{prefix}/tiles.json"), &index_json)
}

fn read_grid(
    zip: &mut ZipArchive<Cursor<&[u8]>>,
    prefix: &str,
    budget: &mut ArchiveBudget,
) -> IoResult<Arc<TileGrid>> {
    let index_path = format!("{prefix}/tiles.json");
    let mut index_entry = zip
        .by_name(&index_path)
        .map_err(|_| corrupt(format!("index de tuiles manquant : {index_path}")))?;
    let index_bytes = read_entry_bounded(
        &mut index_entry,
        &index_path,
        MAX_INDEX_BYTES,
        budget,
        |message| corrupt(format!("index de tuiles illisible : {message}")),
    )?;
    drop(index_entry);
    let index_text = String::from_utf8(index_bytes).map_err(|error| {
        corrupt(format!(
            "index de tuiles non UTF-8 ({index_path}) : {error}"
        ))
    })?;
    let index: TilesIndex = serde_json::from_str(&index_text)
        .map_err(|error| corrupt(format!("index de tuiles invalide ({index_path}) : {error}")))?;
    if !index.unbounded {
        validate_archive_dimensions(index.width, index.height, &index_path)?;
    }
    if index.tiles.len() > MAX_ARCHIVE_ENTRIES {
        return Err(archive_too_large(format!(
            "{index_path} : {} tuiles annoncées, limite {MAX_ARCHIVE_ENTRIES}",
            index.tiles.len()
        )));
    }
    let mut grid = if index.unbounded {
        TileGrid::new_unbounded()
    } else {
        TileGrid::new(index.width, index.height)
    };
    let mut seen = HashSet::new();
    for tile_ref in index.tiles {
        if !index.unbounded
            && (tile_ref.x < 0
                || tile_ref.y < 0
                || tile_ref.x as u32 >= grid.tile_columns()
                || tile_ref.y as u32 >= grid.tile_rows())
        {
            return Err(invalid_tile(format!(
                "tuile hors grille ({}, {}) pour {}×{}",
                tile_ref.x, tile_ref.y, index.width, index.height
            )));
        }
        if !seen.insert((tile_ref.x, tile_ref.y)) {
            return Err(corrupt(format!(
                "tuile dupliquée ({}, {}) dans {index_path}",
                tile_ref.x, tile_ref.y
            )));
        }
        let expected = format!("{prefix}/{}_{}.{TILE_EXTENSION}", tile_ref.x, tile_ref.y);
        if tile_ref.path != expected {
            return Err(corrupt(format!(
                "chemin de tuile incohérent : {} (attendu {expected})",
                tile_ref.path
            )));
        }
        classify_entry(&expected)?;
        let mut entry = zip
            .by_name(&expected)
            .map_err(|_| corrupt(format!("tuile manquante : {expected}")))?;
        if entry.size() != TILE_BYTES as u64 {
            return Err(invalid_tile(format!(
                "taille de tuile incorrecte pour {expected} : {} octets (attendu {TILE_BYTES})",
                entry.size()
            )));
        }
        let mut bytes = Vec::with_capacity(TILE_BYTES);
        entry
            .by_ref()
            .take(TILE_BYTES as u64 + 1)
            .read_to_end(&mut bytes)
            .map_err(|error| corrupt(format!("tuile illisible ({expected}) : {error}")))?;
        if bytes.len() != TILE_BYTES {
            return Err(invalid_tile(format!(
                "taille de tuile incorrecte pour {expected} : {} octets (attendu {TILE_BYTES})",
                bytes.len()
            )));
        }
        budget.consume(bytes.len() as u64, &expected)?;
        let mut tile = Tile::transparent();
        tile.as_bytes_mut().copy_from_slice(&bytes);
        let id = if index.unbounded {
            TileId::from_signed(tile_ref.x, tile_ref.y)
        } else {
            TileId::new(tile_ref.x as u32, tile_ref.y as u32)
        };
        grid.set_tile(id, Arc::new(tile));
    }
    if index.unbounded {
        if let Some(bounds) = index.content_bounds {
            if bounds.width > 0 && bounds.height > 0 {
                grid.set_content_bounds(Some(Rect::new(
                    bounds.x,
                    bounds.y,
                    bounds.width,
                    bounds.height,
                )));
            }
        }
    }
    Ok(Arc::new(grid))
}

// ---------------------------------------------------------------------------
// API publique
// ---------------------------------------------------------------------------

/// Sérialise une archive de session en octets `.pixelity` (schéma `.imgn` 1.0).
pub fn write_archive(archive: &SessionArchive) -> IoResult<Vec<u8>> {
    if is_archive_empty(archive) {
        return Err(IoError::new(
            "empty_archive",
            "Archive vide : aucun document ni contenu à enregistrer.",
        ));
    }
    let manifest = build_manifest(archive)?;
    let manifest_json = serde_json::to_vec_pretty(&manifest)
        .map_err(|error| invalid_archive(format!("manifeste non sérialisable : {error}")))?;

    let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
    write_zip_entry(&mut writer, MANIFEST_NAME, &manifest_json)?;

    for (id, grid) in archive.content.rasters() {
        let encoded = checked_segment(id)?;
        write_grid(&mut writer, &format!("layers/{encoded}"), grid)?;
    }
    for (id, grid) in archive.content.masks() {
        let encoded = checked_segment(id)?;
        write_grid(&mut writer, &format!("masks/{encoded}"), grid)?;
    }
    if let Some(selection) = &archive.selection {
        write_grid(&mut writer, "selection", selection)?;
    }

    let cursor = writer
        .finish()
        .map_err(|error| io_error(format!("finalisation ZIP impossible : {error}")))?;
    Ok(cursor.into_inner())
}

fn checked_segment(id: &str) -> IoResult<String> {
    let encoded = encode_segment(id);
    if encoded.is_empty() {
        return Err(invalid_archive("identifiant de calque vide"));
    }
    if decode_segment(&encoded).as_deref() != Some(id) {
        return Err(invalid_archive(format!(
            "identifiant de calque non encodable : {id:?}"
        )));
    }
    Ok(encoded)
}

/// Relit une archive de session depuis des octets `.pixelity` / `.imgn`.
pub fn read_archive(bytes: &[u8]) -> IoResult<SessionArchive> {
    if bytes.is_empty() {
        return Err(IoError::new(
            "empty_archive",
            "Archive vide : aucun octet à lire.",
        ));
    }
    let mut zip = ZipArchive::new(Cursor::new(bytes))
        .map_err(|error| corrupt(format!("conteneur ZIP illisible : {error}")))?;
    // RUSTSEC-2026-0548 : refuse les en-têtes locaux qui divergent du
    // répertoire central (noms/tailles/CRC/méthode/flags).
    zip.validate_header_consistency()
        .map_err(|error| corrupt(format!("en-têtes ZIP incohérents : {error}")))?;

    if zip.len() > MAX_ARCHIVE_ENTRIES {
        return Err(archive_too_large(format!(
            "archive ZIP : {} entrées, limite {MAX_ARCHIVE_ENTRIES}",
            zip.len()
        )));
    }

    // Valide tous les noms d'entrées et repère les index de grilles.
    let mut names = HashSet::new();
    let mut layer_ids: BTreeMap<String, String> = BTreeMap::new();
    let mut mask_ids: BTreeMap<String, String> = BTreeMap::new();
    let mut has_selection_index = false;
    for index in 0..zip.len() {
        let entry = zip
            .by_index(index)
            .map_err(|error| corrupt(format!("entrée ZIP illisible : {error}")))?;
        let name = entry
            .name()
            .map_err(|error| corrupt(format!("nom d'entrée ZIP invalide : {error}")))?
            .to_string();
        drop(entry);
        classify_entry(&name)?;
        if !names.insert(name.clone()) {
            return Err(corrupt(format!("entrée ZIP dupliquée : {name}")));
        }
        let parts: Vec<&str> = name.split('/').collect();
        match parts.as_slice() {
            ["layers", segment, "tiles.json"] => {
                let id = decode_segment(segment)
                    .ok_or_else(|| corrupt(format!("segment de calque invalide : {name}")))?;
                layer_ids.insert(id, (*segment).to_string());
            }
            ["masks", segment, "tiles.json"] => {
                let id = decode_segment(segment)
                    .ok_or_else(|| corrupt(format!("segment de calque invalide : {name}")))?;
                mask_ids.insert(id, (*segment).to_string());
            }
            ["selection", "tiles.json"] => has_selection_index = true,
            _ => {}
        }
    }
    if !names.contains(MANIFEST_NAME) {
        return Err(corrupt("manifest.json absent de l'archive"));
    }

    let mut budget = ArchiveBudget::new();
    let mut manifest_entry = zip
        .by_name(MANIFEST_NAME)
        .map_err(|_| corrupt("manifest.json absent de l'archive"))?;
    let manifest_bytes = read_entry_bounded(
        &mut manifest_entry,
        MANIFEST_NAME,
        MAX_MANIFEST_BYTES,
        &mut budget,
        |message| corrupt(format!("manifest.json illisible : {message}")),
    )?;
    drop(manifest_entry);
    let manifest_text = String::from_utf8(manifest_bytes)
        .map_err(|error| corrupt(format!("manifest.json non UTF-8 : {error}")))?;
    let manifest = decode_manifest(&manifest_text)?;

    if manifest.has_selection && !has_selection_index {
        return Err(corrupt(
            "sélection annoncée mais index selection/tiles.json absent",
        ));
    }
    if !manifest.has_selection && has_selection_index {
        return Err(corrupt(
            "index selection/tiles.json présent sans sélection annoncée",
        ));
    }

    let layers: Vec<Layer> = manifest
        .layers
        .into_iter()
        .map(Layer::try_from)
        .collect::<IoResult<Vec<_>>>()?;
    let applied_adjustments: Vec<AppliedAdjustment> = manifest
        .applied_adjustments
        .into_iter()
        .map(AppliedAdjustment::from)
        .collect();

    let mut controls = ControlStore::new();
    for control in manifest.controls {
        if control.owner_id.is_empty() || control.control_id.is_empty() {
            return Err(corrupt("contrôle avec propriétaire ou identifiant vide"));
        }
        match control.value {
            ControlValueManifest::Number { value } => {
                controls.set_number(&control.owner_id, &control.control_id, value);
            }
            ControlValueManifest::Choice { value } => {
                controls.set_choice(&control.owner_id, &control.control_id, value);
            }
        }
    }

    let mut content = ContentMap::new();
    for (id, encoded) in layer_ids {
        let grid = read_grid(&mut zip, &format!("layers/{encoded}"), &mut budget)?;
        content.set_raster(id, grid);
    }
    for (id, encoded) in mask_ids {
        let grid = read_grid(&mut zip, &format!("masks/{encoded}"), &mut budget)?;
        content.set_mask(id, grid);
    }
    let selection = if manifest.has_selection {
        Some(read_grid(&mut zip, "selection", &mut budget)?)
    } else {
        None
    };

    let archive = SessionArchive {
        schema_version: 1,
        document: manifest.canvas.map(Document::from),
        layers,
        selected_layer: manifest.selected_layer,
        content,
        applied_adjustments,
        controls,
        source_width: manifest.source_width,
        source_height: manifest.source_height,
        crop: manifest.crop.map(CropSpec::from),
        selection,
        preview_bypass: manifest.preview_bypass,
    };
    if is_archive_empty(&archive) {
        return Err(IoError::new(
            "empty_archive",
            "Archive vide : aucun document ni contenu.",
        ));
    }
    Ok(archive)
}

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

fn unique_temp_path(parent: &Path, file_name: &std::ffi::OsStr) -> PathBuf {
    let sequence = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    let pid = std::process::id();
    let mut name = std::ffi::OsString::from(".");
    name.push(file_name);
    name.push(format!(".{pid}.{sequence}.tmp"));
    parent.join(name)
}

/// Écrit des octets de façon atomique (temporaire unique + fsync + rename).
fn write_file_atomic(path: &Path, bytes: &[u8]) -> IoResult<()> {
    let file_name = path.file_name().ok_or_else(|| {
        io_error(format!(
            "Chemin de fichier invalide (nom absent) : {}",
            path.display()
        ))
    })?;
    let parent = match path.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent,
        _ => Path::new("."),
    };
    fs::create_dir_all(parent).map_err(|error| {
        io_error(format!(
            "Création du répertoire {} impossible : {error}",
            parent.display()
        ))
    })?;

    let mut created = None;
    let mut last_error = None;
    for _ in 0..64 {
        let candidate = unique_temp_path(parent, file_name);
        match OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&candidate)
        {
            Ok(file) => {
                created = Some((candidate, file));
                break;
            }
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
                last_error = Some(error);
                continue;
            }
            Err(error) => {
                return Err(io_error(format!(
                    "Création du fichier temporaire {} impossible : {error}",
                    candidate.display()
                )));
            }
        }
    }
    let Some((temp_path, mut temp_file)) = created else {
        return Err(io_error(format!(
            "Impossible de créer un fichier temporaire dans {} : {}",
            parent.display(),
            last_error.map_or_else(|| "collision".to_string(), |error| error.to_string())
        )));
    };

    let write_result = temp_file
        .write_all(bytes)
        .map_err(|error| {
            io_error(format!(
                "Écriture de {} impossible : {error}",
                temp_path.display()
            ))
        })
        .and_then(|()| {
            temp_file.sync_all().map_err(|error| {
                io_error(format!(
                    "Synchronisation de {} impossible : {error}",
                    temp_path.display()
                ))
            })
        });
    drop(temp_file);
    if let Err(error) = write_result {
        let _ = fs::remove_file(&temp_path);
        return Err(error);
    }
    if let Err(error) = fs::rename(&temp_path, path) {
        let _ = fs::remove_file(&temp_path);
        return Err(io_error(format!(
            "Renommage de {} vers {} impossible : {error}",
            temp_path.display(),
            path.display()
        )));
    }
    Ok(())
}

/// Écrit un fichier `.pixelity` (ou `.imgn` legacy) de façon atomique (temporaire + fsync + rename).
pub fn write_archive_file(path: &Path, archive: &SessionArchive) -> IoResult<()> {
    let bytes = write_archive(archive)?;
    write_file_atomic(path, &bytes)
}

/// Encode les préférences persistantes en JSON UTF-8 déterministe.
pub fn encode_preferences(preferences: &PersistedPreferences) -> IoResult<Vec<u8>> {
    let manifest = PreferencesManifest::from(preferences);
    serde_json::to_vec_pretty(&manifest)
        .map_err(|error| invalid_archive(format!("préférences non sérialisables : {error}")))
}

/// Décode un fichier de préférences JSON.
///
/// Rétrocompatible : les champs absents (ancien fichier) prennent leur valeur
/// par défaut et les champs inconnus sont ignorés.
pub fn decode_preferences(bytes: &[u8]) -> IoResult<PersistedPreferences> {
    if bytes.len() > MAX_CONFIG_BYTES {
        return Err(IoError::new(
            "config_too_large",
            format!(
                "Fichier de préférences de {} octets supérieur à la limite {MAX_CONFIG_BYTES}.",
                bytes.len()
            ),
        ));
    }
    let text = std::str::from_utf8(bytes)
        .map_err(|error| corrupt_config(format!("Préférences non UTF-8 : {error}")))?;
    let value: serde_json::Value = serde_json::from_str(text)
        .map_err(|error| corrupt_config(format!("Préférences JSON invalides : {error}")))?;
    if !value.is_object() {
        return Err(corrupt_config(
            "Préférences JSON invalides : objet JSON attendu.",
        ));
    }
    let manifest: PreferencesManifest = serde_json::from_value(value)
        .map_err(|error| corrupt_config(format!("Préférences JSON invalides : {error}")))?;
    Ok(PersistedPreferences::from(manifest))
}

/// Écrit les préférences persistantes de façon atomique.
pub fn write_preferences_file(path: &Path, preferences: &PersistedPreferences) -> IoResult<()> {
    let bytes = encode_preferences(preferences)?;
    write_file_atomic(path, &bytes)
}

/// Lit un fichier de préférences ; un fichier absent renvoie `Ok(None)`.
pub fn read_preferences_file(path: &Path) -> IoResult<Option<PersistedPreferences>> {
    let bytes = match fs::read(path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => {
            return Err(io_error(format!(
                "Lecture des préférences {} impossible : {error}",
                path.display()
            )));
        }
    };
    decode_preferences(&bytes).map(Some)
}

/// Lit un fichier `.pixelity` / `.imgn`.
pub fn read_archive_file(path: &Path) -> IoResult<SessionArchive> {
    let bytes = fs::read(path).map_err(|error| {
        io_error(format!(
            "Lecture de l'archive {} impossible : {error}",
            path.display()
        ))
    })?;
    read_archive(&bytes)
}
