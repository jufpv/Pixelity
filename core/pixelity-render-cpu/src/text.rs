//! Façonnage et rasterisation de texte (M7), délégués à l'adaptateur CPU.
//!
//! Contrat public consommé par le moteur de rendu (tuiles texte), le pont FFI
//! (conversion texte → contour) et les tests de référence.
//!
//! # Conventions de rendu
//!
//! - `TextData::position` est le **coin haut-gauche** du bloc texte. La ligne
//!   de base de la première ligne est placée à `position.y + ascent` (ascent
//!   de la police primaire pour `font_size`), puis chaque ligne visuelle est
//!   décalée de `font_size * line_height` pixels.
//! - Le retour à la ligne coupe aux frontières de mots dans la largeur
//!   `box_width` (`cosmic-text`, `Wrap::Word`) ; les `\n` explicites créent
//!   des lignes. Le texte sur tracé reste linéaire.
//! - L'alignement `Center`/`Right` s'appuie sur la largeur de la boîte texte.
//!   `Justify` étire les espaces des lignes non dernières d'un paragraphe
//!   jusqu'à `box_width` (comportement de `cosmic-text`).
//! - Avec `TextOverflow::Clip` (défaut), la rasterisation découpe le texte aux
//!   limites `[position, position + (box_width, box_height)]` sans déformer les
//!   glyphes ; `TextOverflow::Visible` laisse le contenu déborder.
//! - Le `tracking` est ajouté à l'avance de chaque glyphe par `cosmic-text`
//!   (en em, donc `tracking * font_size` pixels). Les ligatures `liga`/`clig`
//!   sont désactivées quand `ligatures == false`.
//! - La graisse est transmise à `cosmic-text` (sélection de la meilleure face
//!   `fontdb`) et à `swash` via l'axe variable `wght` quand la police en
//!   possède un. Une famille inconnue retombe sur `Inter`.
//! - Texte sur tracé : les glyphes sont façonnés sur une ligne, puis placés à
//!   partir de `path_offset * longueur` (fraction `[0, 1]`) le long du tracé.
//!   `path_flip` inverse le sens de parcours (départ depuis la fin du tracé).
//!   Chaque glyphe est tourné selon la tangente au point d'ancrage ;
//!   `path_spacing` ajoute `path_spacing * font_size` pixels entre glyphes (le
//!   tracking est déjà inclus dans l'avance). Les glyphes qui dépassent la
//!   longueur restante sont tronqués.
//! - Les contours (`text_to_path`) et la rasterisation par tuiles partagent
//!   exactement les mêmes contours de glyphes (unités police mises à l'échelle
//!   en pixels, transformation translation/rotation) ; la rasterisation passe
//!   par `tiny-skia` avec anti-aliasing et stocke des pixels RGBA8 droits
//!   (non prémultipliés).

use cosmic_text::fontdb::{Family as DbFamily, Query, Stretch, Style};
use cosmic_text::{
    Align, Attrs, Buffer, Color, Family, FeatureTag, FontFeatures, FontSystem, Metrics, Shaping,
    UnderlineStyle, Weight, Wrap,
};
use pixelity_core::{
    PathNode, Rect, Rgba8, Subpath, TextAlign, TextCharacterStyle, TextData, TextOverflow, Tile,
    TileGrid, TileId, Vec2, VectorPath, TILE_SIZE,
};
use std::sync::Arc;

use swash::scale::outline::Outline;
use swash::scale::ScaleContext;
use swash::zeno::{Command, PathData as _, Point};
use swash::Tag;
use tiny_skia::{FillRule, Paint, PathBuilder, Pixmap, Transform};

pub use crate::fonts::FontRegistry;

/// Erreur typée du moteur texte.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TextError {
    /// Code stable (`font_not_found`, `shaping_failed`…).
    pub code: String,
    /// Message affichable.
    pub message: String,
}

impl TextError {
    /// Construit une erreur.
    pub fn new(code: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            code: code.into(),
            message: message.into(),
        }
    }
}

/// Glyphe positionné dans le repère du document.
#[derive(Clone, Debug)]
struct PlacedGlyph {
    font_id: cosmic_text::fontdb::ID,
    glyph_id: u16,
    weight: u16,
    font_size: f32,
    /// Origine (point de départ de la ligne de base) en coordonnées document.
    x: f32,
    y: f32,
    /// Rotation en radians (repère écran, y vers le bas).
    angle: f32,
    /// Échelle horizontale des glyphes.
    horizontal_scale: f32,
    /// Échelle verticale des glyphes.
    vertical_scale: f32,
    /// Couleur du glyphe (style de base ou style de caractère de plage).
    color: Rgba8,
}

/// Résultat du façonnage (avant extraction des contours).
#[derive(Clone, Debug, Default)]
struct TextLayout {
    glyphs: Vec<PlacedGlyph>,
}

/// Contours d'une couleur de texte et boîte englobante géométrique.
struct ColoredPath {
    color: Rgba8,
    path: VectorPath,
}

/// Contours vectoriels du texte (groupés par couleur) et bornes.
struct Geometry {
    paths: Vec<ColoredPath>,
    bounds: Option<BoundsF>,
}

/// Boîte englobante flottante.
#[derive(Clone, Copy, Debug)]
struct BoundsF {
    min_x: f32,
    min_y: f32,
    max_x: f32,
    max_y: f32,
}

impl BoundsF {
    fn point(x: f32, y: f32) -> Self {
        Self {
            min_x: x,
            min_y: y,
            max_x: x,
            max_y: y,
        }
    }

    fn include(&mut self, x: f32, y: f32) {
        self.min_x = self.min_x.min(x);
        self.min_y = self.min_y.min(y);
        self.max_x = self.max_x.max(x);
        self.max_y = self.max_y.max(y);
    }
}

/// Rastérise la tuile `tile` d'un calque texte.
///
/// `path` est le tracé cible pour un texte sur tracé (`None` = texte libre).
/// Retourne `None` si la tuile ne contient aucun pixel de texte.
pub fn rasterize_text_tile(
    text: &TextData,
    path: Option<&VectorPath>,
    tile: TileId,
    doc_width: u32,
    doc_height: u32,
    fonts: &FontRegistry,
) -> Option<Tile> {
    if doc_width == 0 || doc_height == 0 {
        return None;
    }
    let geometry = build_geometry(text, path, fonts).ok()?;
    rasterize_geometry_tile(&geometry, text, path, tile, doc_width, doc_height)
}

/// Rastérise en une seule passe tous les glyphes d'un calque texte dans une
/// grille de tuiles document.
///
/// Le façonnage et l'extraction des contours sont effectués une seule fois,
/// puis réutilisés pour chaque tuile recouverte : c'est le chemin utilisé par
/// les caches d'assets CPU/GPU pour éviter de re-façonner le texte à chaque
/// tuile lors d'un redimensionnement interactif.
pub fn rasterize_text_grid(
    text: &TextData,
    path: Option<&VectorPath>,
    doc_width: u32,
    doc_height: u32,
    fonts: &FontRegistry,
) -> TileGrid {
    let mut grid = TileGrid::new(doc_width, doc_height);
    if doc_width == 0 || doc_height == 0 {
        return grid;
    }
    let Ok(geometry) = build_geometry(text, path, fonts) else {
        return grid;
    };
    let bounds = geometry_rect(&geometry);
    if bounds.is_empty() {
        return grid;
    }
    let expanded = bounds.clip(doc_width, doc_height);
    if expanded.is_empty() {
        return grid;
    }
    let first_x = expanded.x.div_euclid(TILE_SIZE as i32).max(0) as u32;
    let first_y = expanded.y.div_euclid(TILE_SIZE as i32).max(0) as u32;
    let last_x = (expanded.right() - 1).div_euclid(TILE_SIZE as i32).max(0) as u32;
    let last_y = (expanded.bottom() - 1).div_euclid(TILE_SIZE as i32).max(0) as u32;
    for tile_y in first_y..=last_y {
        for tile_x in first_x..=last_x {
            let id = TileId::new(tile_x, tile_y);
            if let Some(tile) =
                rasterize_geometry_tile(&geometry, text, path, id, doc_width, doc_height)
            {
                grid.set_tile(id, Arc::new(tile));
            }
        }
    }
    grid
}

fn rasterize_geometry_tile(
    geometry: &Geometry,
    text: &TextData,
    path: Option<&VectorPath>,
    tile: TileId,
    doc_width: u32,
    doc_height: u32,
) -> Option<Tile> {
    let origin_x = u64::from(tile.x) * u64::from(TILE_SIZE);
    let origin_y = u64::from(tile.y) * u64::from(TILE_SIZE);
    if origin_x >= u64::from(doc_width) || origin_y >= u64::from(doc_height) {
        return None;
    }
    let bounds = geometry.bounds?;
    let left = origin_x as f32;
    let top = origin_y as f32;
    let right = left + TILE_SIZE as f32;
    let bottom = top + TILE_SIZE as f32;
    if bounds.max_x + 1.0 < left
        || bounds.min_x - 1.0 > right
        || bounds.max_y + 1.0 < top
        || bounds.min_y - 1.0 > bottom
    {
        return None;
    }
    // Le retour à la ligne (mot ou glyphe) garantit que le texte tient dans la
    // largeur ; le débordement géré par la boîte est vertical. On ne coupe donc
    // jamais horizontalement les glyphes (italiques, crénage, débord de mot).
    let clip = if path.is_none() && text.overflow == TextOverflow::Clip {
        let box_y0 = text.position.y.floor() as i32;
        let box_y1 = (text.position.y + text.box_height.max(1.0)).ceil() as i32;
        Some(Rect::new(
            0,
            box_y0,
            doc_width.min(i32::MAX as u32) as i32,
            (box_y1 - box_y0).max(0),
        ))
    } else {
        None
    };

    let mut pixmap = Pixmap::new(TILE_SIZE, TILE_SIZE)?;
    for colored in &geometry.paths {
        let Some(skia_path) = build_skia_path(&colored.path, left, top) else {
            continue;
        };
        let mut paint = Paint::default();
        paint.set_color_rgba8(
            colored.color.r,
            colored.color.g,
            colored.color.b,
            colored.color.a,
        );
        paint.anti_alias = true;
        pixmap.fill_path(
            &skia_path,
            &paint,
            FillRule::Winding,
            Transform::identity(),
            None,
        );
    }

    let premul = pixmap.data();
    let mut tile_out = Tile::transparent();
    let dst = tile_out.as_bytes_mut();
    let mut has_ink = false;
    let tile_size = TILE_SIZE as usize;
    for y in 0..tile_size {
        let global_y = origin_y + y as u64;
        if global_y >= u64::from(doc_height) {
            continue;
        }
        for x in 0..tile_size {
            let global_x = origin_x + x as u64;
            if global_x >= u64::from(doc_width) {
                continue;
            }
            let src_idx = (y * tile_size + x) * 4;
            let alpha = premul[src_idx + 3];
            if alpha == 0 {
                continue;
            }
            if let Some(clip) = clip {
                if !clip.contains(global_x as i32, global_y as i32) {
                    continue;
                }
            }
            let dst_idx = src_idx;
            if alpha == 255 {
                dst[dst_idx] = premul[src_idx];
                dst[dst_idx + 1] = premul[src_idx + 1];
                dst[dst_idx + 2] = premul[src_idx + 2];
            } else {
                let a = u32::from(alpha);
                for channel in 0..3 {
                    let value = (u32::from(premul[src_idx + channel]) * 255 + a / 2) / a;
                    dst[dst_idx + channel] = value.min(255) as u8;
                }
            }
            dst[dst_idx + 3] = alpha;
            has_ink = true;
        }
    }

    has_ink.then_some(tile_out)
}

/// Convertit le texte formaté en contour vectoriel (TYP-06).
///
/// Le contour ne porte pas de couleur (elle reste dans [`TextData`]).
pub fn text_to_path(
    text: &TextData,
    path: Option<&VectorPath>,
    fonts: &FontRegistry,
) -> Result<VectorPath, TextError> {
    build_geometry(text, path, fonts).map(|geometry| {
        let mut combined = VectorPath::new();
        for colored in geometry.paths {
            combined.subpaths.extend(colored.path.subpaths);
        }
        combined
    })
}

/// Boîte englobante du bloc texte dans le repère du document.
///
/// La boîte est calculée à partir des contours réels des glyphes et élargie
/// d'une marge de 2 pixels pour l'anti-aliasing. Retourne [`Rect::empty`] si
/// le texte est vide (ou ne produit aucun contour).
pub fn text_bounds(text: &TextData, path: Option<&VectorPath>, fonts: &FontRegistry) -> Rect {
    match build_geometry(text, path, fonts) {
        Ok(geometry) => geometry_rect(&geometry),
        Err(_) => Rect::empty(),
    }
}

fn geometry_rect(geometry: &Geometry) -> Rect {
    let Some(bounds) = geometry.bounds else {
        return Rect::empty();
    };
    let x = (bounds.min_x - 2.0).floor() as i32;
    let y = (bounds.min_y - 2.0).floor() as i32;
    let right = (bounds.max_x + 2.0).ceil() as i32;
    let bottom = (bounds.max_y + 2.0).ceil() as i32;
    Rect::new(x, y, (right - x).max(0), (bottom - y).max(0))
}

/// Indique si le registre embarque bien des polices (diagnostic/tests).
pub fn bundled_font_count() -> usize {
    FontRegistry::bundled().count()
}

// ---------------------------------------------------------------------------
// Façonnage / positionnement
// ---------------------------------------------------------------------------

fn style_attrs<'a>(
    style: &TextCharacterStyle,
    family: &'a str,
    line_height_em: f32,
    metadata: usize,
) -> Attrs<'a> {
    let font_size = if style.font_size.is_finite() && style.font_size > 0.0 {
        style.font_size
    } else {
        48.0
    };
    let weight = Weight(style.font_weight.clamp(100, 900) as u16);
    let line_height = font_size * line_height_em;
    let tracking = if style.tracking.is_finite() {
        style.tracking
    } else {
        0.0
    };
    let kerning = if style.kerning.is_finite() {
        style.kerning
    } else {
        0.0
    };
    let mut features = FontFeatures::new();
    if !style.ligatures {
        features.disable(FeatureTag::STANDARD_LIGATURES);
        features.disable(FeatureTag::CONTEXTUAL_LIGATURES);
    }
    let mut attrs = Attrs::new()
        .family(Family::Name(family))
        .weight(weight)
        .style(if style.italic {
            Style::Italic
        } else {
            Style::Normal
        })
        .metrics(Metrics::new(font_size, line_height))
        .color(Color::rgba(
            style.color.r,
            style.color.g,
            style.color.b,
            style.color.a,
        ))
        .letter_spacing(tracking + kerning)
        .font_features(features)
        .metadata(metadata)
        .underline(if style.underline {
            UnderlineStyle::Single
        } else {
            UnderlineStyle::None
        });
    if style.strikethrough {
        attrs = attrs.strikethrough();
    }
    attrs
}

fn utf16_to_byte(content: &str, utf16_index: u32) -> usize {
    let mut units = 0u32;
    for (byte, ch) in content.char_indices() {
        if units >= utf16_index {
            return byte;
        }
        units += ch.len_utf16() as u32;
    }
    content.len()
}

fn shape_text(
    text: &TextData,
    path: Option<&VectorPath>,
    fonts: &FontRegistry,
    font_system: &mut FontSystem,
) -> Result<TextLayout, TextError> {
    let base_style = text.base_character_style();
    let font_size = base_style.font_size;
    if !font_size.is_finite() || font_size <= 0.0 {
        return Err(TextError::new(
            "invalid_font_size",
            "Le corps de police doit être un nombre fini strictement positif.",
        ));
    }
    if text.content.is_empty() {
        return Ok(TextLayout::default());
    }
    if fonts.count() == 0 {
        return Err(TextError::new(
            "shaping_failed",
            "Aucune police n'est chargée dans le registre.",
        ));
    }

    let line_height_em = if text.line_height.is_finite() && text.line_height > 0.0 {
        text.line_height
    } else {
        1.2
    };
    let line_height = font_size * line_height_em;
    let (ascent, _descent) = primary_metrics(
        font_system,
        &fonts.resolve_actual(&base_style.font_family),
        Weight(base_style.font_weight.clamp(100, 900) as u16),
        font_size,
    );

    let mut buffer = Buffer::new(font_system, Metrics::new(font_size, line_height));
    // Mode unique de Pixelity : une boîte texte délimitée revient toujours à
    // la ligne sur sa largeur disponible. Le texte sur tracé reste linéaire.
    let wrap_width = if path.is_some() {
        None
    } else {
        Some(if text.box_width.is_finite() && text.box_width > 0.0 {
            text.box_width
        } else {
            pixelity_core::text::DEFAULT_TEXT_BOX_WIDTH
        })
    };
    if wrap_width.is_some() {
        buffer.set_wrap(Wrap::WordOrGlyph);
    } else {
        buffer.set_wrap(Wrap::None);
    }
    buffer.set_size(wrap_width, None);

    let align = if path.is_some() {
        Align::Left
    } else {
        match text.align {
            TextAlign::Left => Align::Left,
            TextAlign::Center => Align::Center,
            TextAlign::Right => Align::Right,
            TextAlign::Justify => Align::Justified,
        }
    };

    // Palette de styles : index 0 = style de base, puis les plages de style.
    let mut styles = vec![base_style.clone()];
    styles.extend(text.character_runs.iter().map(|run| run.style.clone()));
    let normalized_content = text.content.replace(['\n', '\r'], " ");
    let shaped_path = path.is_some();

    if shaped_path || text.character_runs.is_empty() {
        let family = fonts.resolve_actual(&base_style.font_family);
        let attrs = style_attrs(&base_style, &family, line_height_em, 0);
        buffer.set_text(
            if shaped_path {
                normalized_content.as_str()
            } else {
                text.content.as_str()
            },
            &attrs,
            Shaping::Advanced,
            Some(align),
        );
    } else {
        let content = text.content.as_str();
        let total_utf16 = content.encode_utf16().count() as u32;
        let mut boundaries = vec![0usize, content.len()];
        for run in &text.character_runs {
            let start = utf16_to_byte(content, run.range.start.min(total_utf16));
            let end = utf16_to_byte(content, run.range.end().min(total_utf16));
            if start < end {
                boundaries.push(start);
                boundaries.push(end);
            }
        }
        boundaries.sort_unstable();
        boundaries.dedup();
        let mut segments: Vec<(usize, usize, usize)> = Vec::new();
        for pair in boundaries.windows(2) {
            let start = pair[0];
            let end = pair[1];
            if start >= end {
                continue;
            }
            let utf16_pos = content[..start].encode_utf16().count() as u32;
            let style_index = text
                .character_runs
                .iter()
                .enumerate()
                .rev()
                .find(|(_, run)| run.range.start <= utf16_pos && utf16_pos < run.range.end())
                .map_or(0, |(index, _)| index + 1);
            segments.push((start, end, style_index));
        }
        let families: Vec<String> = styles
            .iter()
            .map(|style| fonts.resolve_actual(&style.font_family))
            .collect();
        let default_attrs = style_attrs(&styles[0], &families[0], line_height_em, 0);
        let spans: Vec<(&str, Attrs)> = segments
            .iter()
            .map(|&(start, end, style_index)| {
                (
                    &content[start..end],
                    style_attrs(
                        &styles[style_index],
                        &families[style_index],
                        line_height_em,
                        style_index,
                    ),
                )
            })
            .collect();
        buffer.set_rich_text(spans, &default_attrs, Shaping::Advanced, Some(align));
    }
    buffer.shape_until_scroll(font_system, false);

    if let Some(path) = path {
        let arc = PathArc::new(path).ok_or_else(|| {
            TextError::new(
                "invalid_path",
                "Le tracé cible est vide ou de longueur nulle.",
            )
        })?;
        let shaped = buffer
            .layout_runs()
            .flat_map(|run| {
                run.glyphs.iter().map(|glyph| {
                    (
                        glyph.font_id,
                        glyph.glyph_id,
                        glyph.font_weight.0,
                        glyph.font_size,
                        glyph.w,
                    )
                })
            })
            .collect::<Vec<_>>();
        if shaped.is_empty() && normalized_content.chars().any(|ch| !ch.is_whitespace()) {
            return Err(TextError::new(
                "shaping_failed",
                format!(
                    "Aucun glyphe produit pour la famille « {} ».",
                    fonts.resolve_actual(&base_style.font_family)
                ),
            ));
        }
        let offset = text.path_offset_clamped();
        let spacing = if text.path_spacing.is_finite() {
            text.path_spacing * font_size
        } else {
            0.0
        };
        let mut distance = offset * arc.total;
        let mut glyphs = Vec::new();
        for (font_id, glyph_id, glyph_weight, glyph_size, advance) in shaped {
            if distance < -0.001 || distance + advance > arc.total + 0.01 {
                break;
            }
            if let Some((point, tangent)) = arc.sample_effective(distance, text.path_flip) {
                glyphs.push(PlacedGlyph {
                    font_id,
                    glyph_id,
                    weight: glyph_weight,
                    font_size: glyph_size,
                    x: point.x,
                    y: point.y,
                    angle: tangent.y.atan2(tangent.x),
                    horizontal_scale: horizontal_scale(text),
                    vertical_scale: vertical_scale(text),
                    color: text.color,
                });
            }
            distance += advance + spacing;
        }
        Ok(TextLayout { glyphs })
    } else {
        let mut glyphs = Vec::new();
        for (line_index, run) in buffer.layout_runs().enumerate() {
            let baseline = text.position.y + ascent + line_index as f32 * line_height;
            for glyph in run.glyphs {
                let style = styles.get(glyph.metadata).unwrap_or(&styles[0]);
                let x = text.position.x + glyph.x + glyph.x_offset * glyph.font_size;
                let baseline_shift = if style.baseline_shift.is_finite() {
                    style.baseline_shift
                } else {
                    0.0
                };
                let y = baseline + glyph.y - glyph.y_offset * glyph.font_size + baseline_shift;
                glyphs.push(PlacedGlyph {
                    font_id: glyph.font_id,
                    glyph_id: glyph.glyph_id,
                    weight: glyph.font_weight.0,
                    font_size: glyph.font_size,
                    x,
                    y,
                    angle: 0.0,
                    horizontal_scale: positive_or_one(style.horizontal_scale),
                    vertical_scale: positive_or_one(style.vertical_scale),
                    color: style.color,
                });
            }
        }
        if glyphs.is_empty() && text.content.chars().any(|ch| !ch.is_whitespace()) {
            return Err(TextError::new(
                "shaping_failed",
                format!(
                    "Aucun glyphe produit pour la famille « {} ».",
                    fonts.resolve_actual(&base_style.font_family)
                ),
            ));
        }
        Ok(TextLayout { glyphs })
    }
}

fn positive_or_one(value: f32) -> f32 {
    if value.is_finite() && value > 0.0 {
        value
    } else {
        1.0
    }
}

fn horizontal_scale(text: &TextData) -> f32 {
    positive_or_one(text.horizontal_scale)
}

fn vertical_scale(text: &TextData) -> f32 {
    positive_or_one(text.vertical_scale)
}

/// Métriques d'ascension/descente de la police primaire, en pixels.
fn primary_metrics(
    font_system: &mut FontSystem,
    family: &str,
    weight: Weight,
    font_size: f32,
) -> (f32, f32) {
    let query = Query {
        families: &[DbFamily::Name(family)],
        weight,
        stretch: Stretch::Normal,
        style: Style::Normal,
    };
    let id = font_system.db().query(&query);
    if let Some(id) = id {
        if let Some(font) = font_system.get_font(id, weight) {
            let swash_font = font.as_swash();
            let vars = swash_font.variations();
            let wght_tag = Tag::from_be_bytes(*b"wght");
            let coords = if let Some(variation) = vars.find_by_tag(wght_tag) {
                vars.normalized_coords([(
                    wght_tag,
                    (weight.0 as f32).clamp(variation.min_value(), variation.max_value()),
                )])
                .collect::<Vec<_>>()
            } else {
                Vec::new()
            };
            let metrics = swash_font.metrics(&coords);
            let upem = f32::from(metrics.units_per_em).max(1.0);
            let scale = font_size / upem;
            return (metrics.ascent * scale, metrics.descent * scale);
        }
    }
    (font_size * 0.8, font_size * 0.2)
}

// ---------------------------------------------------------------------------
// Tracé : échantillonnage par longueur d'arc
// ---------------------------------------------------------------------------

/// Polyligne aplatie avec abscisses curvilignes cumulées.
struct PathArc {
    points: Vec<Vec2>,
    cumulative: Vec<f32>,
    total: f32,
}

impl PathArc {
    fn new(path: &VectorPath) -> Option<Self> {
        let mut points: Vec<Vec2> = Vec::new();
        let mut cumulative: Vec<f32> = Vec::new();
        let mut total = 0.0f32;

        for subpath in &path.subpaths {
            let nodes = &subpath.nodes;
            if nodes.is_empty() {
                continue;
            }
            if points.is_empty() {
                points.push(nodes[0].point);
                cumulative.push(0.0);
            } else {
                // Nouveau sous-tracé : discontinuité sans longueur d'arc.
                points.push(nodes[0].point);
                cumulative.push(total);
            }
            if nodes.len() < 2 {
                continue;
            }
            let segment_count = if subpath.closed {
                nodes.len()
            } else {
                nodes.len() - 1
            };
            for i in 0..segment_count {
                let a = &nodes[i];
                let b = &nodes[(i + 1) % nodes.len()];
                let has_curve = a.out_handle.is_some() || b.in_handle.is_some();
                if !has_curve {
                    push_polyline_point(&mut points, &mut cumulative, &mut total, b.point);
                    continue;
                }
                let p0 = a.point;
                let p1 = a.point.add(a.out_handle.unwrap_or_default());
                let p2 = b.point.add(b.in_handle.unwrap_or_default());
                let p3 = b.point;
                const STEPS: usize = 32;
                for step in 1..=STEPS {
                    let t = step as f32 / STEPS as f32;
                    let point = cubic_eval(p0, p1, p2, p3, t);
                    push_polyline_point(&mut points, &mut cumulative, &mut total, point);
                }
            }
        }

        if points.len() < 2 || total <= 1e-6 {
            return None;
        }
        Some(Self {
            points,
            cumulative,
            total,
        })
    }

    /// Échantillonne point et tangente à la distance `distance` ; `flip`
    /// inverse le sens de parcours.
    fn sample_effective(&self, distance: f32, flip: bool) -> Option<(Vec2, Vec2)> {
        let arc_distance = if flip {
            self.total - distance
        } else {
            distance
        };
        let (point, mut tangent) = self.sample(arc_distance)?;
        if flip {
            tangent = tangent.scale(-1.0);
        }
        Some((point, tangent))
    }

    fn sample(&self, distance: f32) -> Option<(Vec2, Vec2)> {
        let segment_count = self.points.len() - 1;
        if segment_count == 0 || self.total <= 1e-6 {
            return None;
        }
        let d = distance.clamp(0.0, self.total);
        let end_index = self.cumulative.partition_point(|&c| c <= d);
        let mut seg = end_index.saturating_sub(1).min(segment_count - 1);
        while seg > 0 && self.cumulative[seg + 1] - self.cumulative[seg] <= 1e-6 {
            seg -= 1;
        }
        if self.cumulative[seg + 1] - self.cumulative[seg] <= 1e-6 {
            // Dernier segment de longueur nulle (doublon final) : recule.
            let mut index = seg;
            while index > 0 && self.cumulative[index] - self.cumulative[index - 1] <= 1e-6 {
                index -= 1;
            }
            if index == 0 || self.cumulative[index] - self.cumulative[index - 1] <= 1e-6 {
                return None;
            }
            seg = index - 1;
        }
        let p0 = self.points[seg];
        let p1 = self.points[seg + 1];
        let start = self.cumulative[seg];
        let length = self.cumulative[seg + 1] - start;
        if length <= 1e-6 {
            return None;
        }
        let t = ((d - start) / length).clamp(0.0, 1.0);
        let point = p0.lerp(p1, t);
        let delta = p1.sub(p0);
        let tangent = if delta.length() > 1e-6 {
            delta.scale(1.0 / delta.length())
        } else {
            Vec2::new(1.0, 0.0)
        };
        Some((point, tangent))
    }
}

fn push_polyline_point(
    points: &mut Vec<Vec2>,
    cumulative: &mut Vec<f32>,
    total: &mut f32,
    point: Vec2,
) {
    if let Some(&last) = points.last() {
        let delta = point.sub(last);
        let length = delta.length();
        if length <= 1e-5 {
            return;
        }
        *total += length;
    }
    points.push(point);
    cumulative.push(*total);
}

fn cubic_eval(p0: Vec2, p1: Vec2, p2: Vec2, p3: Vec2, t: f32) -> Vec2 {
    let mt = 1.0 - t;
    let a = mt * mt * mt;
    let b = 3.0 * mt * mt * t;
    let c = 3.0 * mt * t * t;
    let d = t * t * t;
    Vec2::new(
        a * p0.x + b * p1.x + c * p2.x + d * p3.x,
        a * p0.y + b * p1.y + c * p2.y + d * p3.y,
    )
}

// ---------------------------------------------------------------------------
// Contours vectoriels
// ---------------------------------------------------------------------------

fn build_geometry(
    text: &TextData,
    path: Option<&VectorPath>,
    fonts: &FontRegistry,
) -> Result<Geometry, TextError> {
    fonts.with_font_system(|font_system| {
        let layout = shape_text(text, path, fonts, font_system)?;
        if layout.glyphs.is_empty() {
            return Ok(Geometry {
                paths: Vec::new(),
                bounds: None,
            });
        }
        let mut scale_context = ScaleContext::new();
        let mut paths: Vec<ColoredPath> = Vec::new();
        let mut bounds: Option<BoundsF> = None;
        for glyph in &layout.glyphs {
            let Some(outline) = glyph_outline(font_system, &mut scale_context, glyph) else {
                continue;
            };
            let index = paths
                .iter()
                .position(|colored| colored.color == glyph.color)
                .unwrap_or_else(|| {
                    paths.push(ColoredPath {
                        color: glyph.color,
                        path: VectorPath::new(),
                    });
                    paths.len() - 1
                });
            append_outline(&mut paths[index].path, &outline, glyph);
            // Les bornes sont calculées à la fin sur l'ensemble des tracés.
        }
        for colored in &paths {
            if let Some(local) = tight_bounds(&colored.path) {
                if let Some(existing) = bounds.as_mut() {
                    existing.min_x = existing.min_x.min(local.min_x);
                    existing.min_y = existing.min_y.min(local.min_y);
                    existing.max_x = existing.max_x.max(local.max_x);
                    existing.max_y = existing.max_y.max(local.max_y);
                } else {
                    bounds = Some(local);
                }
            }
        }
        Ok(Geometry { paths, bounds })
    })
}

fn glyph_outline(
    font_system: &mut FontSystem,
    context: &mut ScaleContext,
    glyph: &PlacedGlyph,
) -> Option<Outline> {
    let font = font_system.get_font(glyph.font_id, Weight(glyph.weight))?;
    let wght_tag = Tag::from_be_bytes(*b"wght");
    let variable = font.as_swash().variations().find_by_tag(wght_tag);
    let mut builder = context
        .builder(font.as_swash())
        .size(glyph.font_size)
        .hint(false);
    if let Some(variation) = variable {
        let value = (glyph.weight as f32).clamp(variation.min_value(), variation.max_value());
        builder = builder.normalized_coords(
            font.as_swash()
                .variations()
                .normalized_coords([(wght_tag, value)]),
        );
    }
    let mut scaler = builder.build();
    scaler.scale_outline(glyph.glyph_id)
}

fn append_outline(out: &mut VectorPath, outline: &Outline, glyph: &PlacedGlyph) {
    let cos = glyph.angle.cos();
    let sin = glyph.angle.sin();
    let map = |p: Point| -> Vec2 {
        // `swash`/`skrifa` fournissent des coordonnées y vers le haut.
        let local_x = p.x * glyph.horizontal_scale;
        let local_y = -p.y * glyph.vertical_scale;
        Vec2::new(
            glyph.x + local_x * cos - local_y * sin,
            glyph.y + local_x * sin + local_y * cos,
        )
    };

    let mut current: Vec<PathNode> = Vec::new();
    let mut closed = false;

    let flush = |out: &mut VectorPath, current: &mut Vec<PathNode>, closed: bool| {
        if current.len() >= 2 {
            if closed {
                close_nodes(current);
            }
            mark_smooth(current);
            out.subpaths.push(Subpath {
                nodes: std::mem::take(current),
                closed,
            });
        } else {
            current.clear();
        }
    };

    for command in outline.path().commands() {
        match command {
            Command::MoveTo(p) => {
                if !current.is_empty() {
                    flush(out, &mut current, closed);
                }
                closed = false;
                current.push(PathNode::corner(map(p)));
            }
            Command::LineTo(p) => {
                if current.is_empty() {
                    continue;
                }
                current.push(PathNode::corner(map(p)));
            }
            Command::QuadTo(control, p) => {
                let Some(last) = current.last() else {
                    continue;
                };
                let p0 = last.point;
                let c = map(control);
                let p1 = map(p);
                let c1 = p0.lerp(c, 2.0 / 3.0);
                let c2 = p1.lerp(c, 2.0 / 3.0);
                push_cubic(&mut current, c1, c2, p1);
            }
            Command::CurveTo(c1, c2, p) => {
                if current.is_empty() {
                    continue;
                }
                push_cubic(&mut current, map(c1), map(c2), map(p));
            }
            Command::Close => {
                if !current.is_empty() {
                    flush(out, &mut current, true);
                }
                closed = false;
            }
        }
    }
    if !current.is_empty() {
        flush(out, &mut current, closed);
    }
}

fn push_cubic(nodes: &mut Vec<PathNode>, c1: Vec2, c2: Vec2, p: Vec2) {
    if let Some(last) = nodes.last_mut() {
        let handle = c1.sub(last.point);
        if handle.length() > 1e-5 {
            last.out_handle = Some(handle);
        }
    }
    let in_handle = c2.sub(p);
    nodes.push(PathNode {
        point: p,
        in_handle: (in_handle.length() > 1e-5).then_some(in_handle),
        out_handle: None,
        smooth: false,
    });
}

fn close_nodes(nodes: &mut Vec<PathNode>) {
    if nodes.len() < 2 {
        return;
    }
    let first = nodes[0].point;
    let last = nodes[nodes.len() - 1].point;
    if first.sub(last).length() <= 1e-3 {
        let last_node = nodes.pop().expect("non vide");
        if nodes[0].in_handle.is_none() {
            nodes[0].in_handle = last_node.in_handle;
        }
    }
}

fn mark_smooth(nodes: &mut [PathNode]) {
    for node in nodes.iter_mut() {
        if let (Some(in_h), Some(out_h)) = (node.in_handle, node.out_handle) {
            let cross = in_h.x * out_h.y - in_h.y * out_h.x;
            let dot = in_h.x * out_h.x + in_h.y * out_h.y;
            let scale = (in_h.length() * out_h.length()).max(1.0);
            node.smooth = cross.abs() <= 1e-3 * scale && dot < 0.0;
        } else {
            node.smooth = false;
        }
    }
}

// ---------------------------------------------------------------------------
// Bornes géométriques précises
// ---------------------------------------------------------------------------

fn include_point(bounds: &mut Option<BoundsF>, point: Vec2) {
    if let Some(existing) = bounds.as_mut() {
        existing.include(point.x, point.y);
    } else {
        *bounds = Some(BoundsF::point(point.x, point.y));
    }
}

fn tight_bounds(path: &VectorPath) -> Option<BoundsF> {
    let mut bounds: Option<BoundsF> = None;
    for subpath in &path.subpaths {
        let nodes = &subpath.nodes;
        if nodes.is_empty() {
            continue;
        }
        for node in nodes {
            include_point(&mut bounds, node.point);
        }
        if nodes.len() < 2 {
            continue;
        }
        let segment_count = if subpath.closed {
            nodes.len()
        } else {
            nodes.len() - 1
        };
        for i in 0..segment_count {
            let a = &nodes[i];
            let b = &nodes[(i + 1) % nodes.len()];
            let c1 = a.out_handle.map(|h| a.point.add(h));
            let c2 = b.in_handle.map(|h| b.point.add(h));
            if c1.is_none() && c2.is_none() {
                include_point(&mut bounds, b.point);
                continue;
            }
            let p0 = a.point;
            let p1 = c1.unwrap_or(p0);
            let p2 = c2.unwrap_or(b.point);
            let p3 = b.point;
            for (x, y) in cubic_extrema(p0, p1, p2, p3) {
                include_point(&mut bounds, Vec2::new(x, y));
            }
        }
    }
    bounds
}

fn cubic_extrema(p0: Vec2, p1: Vec2, p2: Vec2, p3: Vec2) -> Vec<(f32, f32)> {
    let mut results = Vec::new();
    let ts_x = cubic_roots_axis(p0.x, p1.x, p2.x, p3.x);
    let ts_y = cubic_roots_axis(p0.y, p1.y, p2.y, p3.y);
    for t in ts_x {
        let point = cubic_eval(p0, p1, p2, p3, t);
        results.push((point.x, point.y));
    }
    for t in ts_y {
        let point = cubic_eval(p0, p1, p2, p3, t);
        results.push((point.x, point.y));
    }
    // Les extrémités sont déjà incluses via les ancres.
    results
}

fn cubic_roots_axis(p0: f32, p1: f32, p2: f32, p3: f32) -> Vec<f32> {
    let a = p3 - 3.0 * p2 + 3.0 * p1 - p0;
    let b = 2.0 * (p2 - 2.0 * p1 + p0);
    let c = p1 - p0;
    let mut roots = Vec::new();
    if a.abs() < 1e-9 {
        if b.abs() > 1e-9 {
            let t = -c / b;
            if t > 0.0 && t < 1.0 {
                roots.push(t);
            }
        }
        return roots;
    }
    let discriminant = b * b - 4.0 * a * c;
    if discriminant < 0.0 {
        return roots;
    }
    let sqrt = discriminant.sqrt();
    for t in [(-b + sqrt) / (2.0 * a), (-b - sqrt) / (2.0 * a)] {
        if t > 0.0 && t < 1.0 {
            roots.push(t);
        }
    }
    roots
}

// ---------------------------------------------------------------------------
// Rasterisation tiny-skia
// ---------------------------------------------------------------------------

fn build_skia_path(path: &VectorPath, offset_x: f32, offset_y: f32) -> Option<tiny_skia::Path> {
    let mut builder = PathBuilder::new();
    let mut any = false;
    for subpath in &path.subpaths {
        let nodes = &subpath.nodes;
        if nodes.len() < 2 {
            continue;
        }
        let first = nodes[0].point;
        builder.move_to(first.x - offset_x, first.y - offset_y);
        any = true;
        let segment_count = if subpath.closed {
            nodes.len()
        } else {
            nodes.len() - 1
        };
        for i in 0..segment_count {
            let a = &nodes[i];
            let b = &nodes[(i + 1) % nodes.len()];
            let c1 = a.out_handle.map(|h| a.point.add(h));
            let c2 = b.in_handle.map(|h| b.point.add(h));
            match (c1, c2) {
                (Some(c1), Some(c2)) => {
                    builder.cubic_to(
                        c1.x - offset_x,
                        c1.y - offset_y,
                        c2.x - offset_x,
                        c2.y - offset_y,
                        b.point.x - offset_x,
                        b.point.y - offset_y,
                    );
                }
                (Some(c1), None) => {
                    builder.cubic_to(
                        c1.x - offset_x,
                        c1.y - offset_y,
                        b.point.x - offset_x,
                        b.point.y - offset_y,
                        b.point.x - offset_x,
                        b.point.y - offset_y,
                    );
                }
                (None, Some(c2)) => {
                    builder.cubic_to(
                        a.point.x - offset_x,
                        a.point.y - offset_y,
                        c2.x - offset_x,
                        c2.y - offset_y,
                        b.point.x - offset_x,
                        b.point.y - offset_y,
                    );
                }
                (None, None) => {
                    builder.line_to(b.point.x - offset_x, b.point.y - offset_y);
                }
            }
        }
        if subpath.closed {
            builder.close();
        }
    }
    if !any {
        return None;
    }
    builder.finish()
}
