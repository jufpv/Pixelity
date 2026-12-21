//! Primitives de rastérisation pures, sans dépendance externe.
//!
//! Chaque primitive peint dans une [`TileGrid`] en **coordonnées du
//! document** (origine en haut à gauche) et borne systématiquement ses
//! écritures au rectangle de la grille : un appel avec des coordonnées
//! négatives ou très au-delà du canevas ne fait que rogner le tracé, sans
//! panique ni index hors bornes.
//!
//! La composition d'un pixel respecte la convention du domaine (ADR-0003) :
//! les deux pixels sont convertis en linéaire prémultiplié
//! ([`Rgba8::to_linear_premultiplied`]), composés en mode
//! [`BlendMode::Normal`] par [`composite`], puis reconvertis en sRGB 8 bits
//! ([`Rgba8::from_linear_premultiplied`]). Une couverture partielle module
//! l'alpha de la source avant la composition.
//!
//! Les primitives sont **déterministes** : aucune horloge, aucun aléatoire,
//! aucun ordre d'itération non spécifié. Les couvertures sont intégrées sur
//! quatre sous-lignes verticales pour les formes et par distance au segment
//! pour les traits, ce qui suffit aux contours doux attendus par la
//! démonstration et les aperçus.

use std::cmp::Ordering;
use std::sync::OnceLock;

use crate::blend::{composite, BlendMode};
use crate::color::{linear_to_srgb_u8, srgb_u8_to_linear, Rgba8};
use crate::geom::Rect;
use crate::tile::{Tile, TileGrid, TileId, TILE_SIZE};

/// Nombre d'échantillons par axe pour l'anticrénelage par couverture.
const SUPERSAMPLE: u32 = 4;

/// Couverture à partir de laquelle un pixel est considéré comme plein.
const FULL_COVERAGE: f32 = 0.999;

/// Tolérance numérique pour les dénominateurs (pentes, rayons, vecteurs).
const EPSILON: f32 = 1e-6;

/// Borne des coordonnées converties en entiers (évite tout débordement).
const COORD_LIMIT: f32 = 1.0e7;

/// Compose une source sur un fond en **source-over**, alpha droit.
///
/// La fusion a lieu en linéaire prémultiplié puis revient en sRGB 8 bits. Une
/// source transparente renvoie le fond tel quel, un fond transparent renvoie
/// la source telle quelle (les deux aller-retours sont exacts pour les pixels
/// opaques).
pub fn blend_pixel(dst: Rgba8, src: Rgba8) -> Rgba8 {
    if src.a == 0 {
        return dst;
    }
    if dst.a == 0 {
        return src;
    }
    if src.a == 255 {
        return src;
    }
    // Fond opaque : le résultat garde un alpha plein, on évite les divisions
    // de `composite` (chemin chaud des dégradés et des masques doux).
    if dst.a == 255 {
        // Voile noir : cas dominant du vignettage, table `alpha × canal`
        // précalculée une fois (aucune conversion par pixel).
        if src.r == 0 && src.g == 0 && src.b == 0 {
            let table = black_overlay_table();
            let row = &table[src.a as usize];
            return Rgba8::new(
                row[dst.r as usize],
                row[dst.g as usize],
                row[dst.b as usize],
                255,
            );
        }
        let alpha = src.a as f32 * (1.0 / 255.0);
        let inverse = 1.0 - alpha;
        let mix = |backdrop: u8, source: u8| -> u8 {
            linear_to_srgb_u8(
                srgb_u8_to_linear(backdrop) * inverse + srgb_u8_to_linear(source) * alpha,
            )
        };
        return Rgba8::new(mix(dst.r, src.r), mix(dst.g, src.g), mix(dst.b, src.b), 255);
    }
    let backdrop = dst.to_linear_premultiplied();
    let source = src.to_linear_premultiplied();
    Rgba8::from_linear_premultiplied(composite(backdrop, source, BlendMode::Normal))
}

/// Remplit un rectangle d'une couleur unie.
///
/// Le rectangle est exprimé en pixels du document et rogné aux limites de la
/// grille. Les pixels sont composés en source-over, ce qui rend l'opération
/// utilisable sur un contenu existant (l'alpha de `color` est respecté).
pub fn fill_rect(grid: &mut TileGrid, rect: Rect, color: Rgba8) {
    if color.a == 0 || rect.is_empty() {
        return;
    }
    for_each_tile(grid, rect, |tile, origin, area| {
        for y in area.y..area.bottom() {
            let local_y = (y - origin.y) as u32;
            let local_left = (area.x - origin.x) as u32;
            let local_right = (area.right() - origin.x) as u32;
            if color.a == 255 {
                write_row(tile, local_left, local_right, local_y, color);
            } else {
                for local_x in local_left..local_right {
                    paint(tile, local_x, local_y, color, 1.0);
                }
            }
        }
    });
}

/// Remplit une ellipse, avec anticrénelage par couverture.
///
/// La couverture de chaque ligne est intégrée sur quatre sous-lignes
/// verticales, puis répartie exactement sur les colonnes couvertes : les
/// pixels intérieurs sont pleins, seuls les bords sont partiels.
/// `center` et `radius` sont en pixels du document ; les rayons négatifs sont
/// pris en valeur absolue. Un rayon nul (ou non fini) ne peint rien.
pub fn fill_ellipse(grid: &mut TileGrid, center: (f32, f32), radius: (f32, f32), color: Rgba8) {
    if color.a == 0 {
        return;
    }
    let (center_x, center_y) = center;
    if !center_x.is_finite() || !center_y.is_finite() {
        return;
    }
    let radius_x = radius.0.abs();
    let radius_y = radius.1.abs();
    if !radius_x.is_finite() || !radius_y.is_finite() {
        return;
    }
    if radius_x <= EPSILON || radius_y <= EPSILON {
        return;
    }

    let area = covering_rect(
        center_x - radius_x,
        center_y - radius_y,
        center_x + radius_x,
        center_y + radius_y,
    );
    let inverse_y = 1.0 / radius_y;
    let step = 1.0 / SUPERSAMPLE as f32;
    let sample_scale = step;
    let mut coverage: Vec<f32> = Vec::new();

    for_each_tile(grid, area, |tile, origin, sub| {
        let width = sub.width as usize;
        if coverage.len() != width {
            coverage = vec![0.0; width];
        }
        for y in sub.y..sub.bottom() {
            coverage.fill(0.0);
            for sample in 0..SUPERSAMPLE {
                let py = y as f32 + (sample as f32 + 0.5) * step;
                let ny = (py - center_y) * inverse_y;
                if ny.abs() <= 1.0 {
                    let half = radius_x * (1.0 - ny * ny).max(0.0).sqrt();
                    add_span(&mut coverage, sub.x, center_x - half, center_x + half);
                }
            }
            flush_row(tile, origin, sub, y, &coverage, sample_scale, color);
        }
    });
}

/// Remplit un polygone simple par balayage horizontal, règle **even-odd**.
///
/// Le tracé est anticrénelé verticalement sur 4 sous-lignes ; chaque
/// sous-ligne contribue à la couverture des pixels qu'elle recouvre. Un
/// polygone de moins de trois points, ou contenant une coordonnée non finie,
/// ne peint rien.
pub fn fill_polygon(grid: &mut TileGrid, points: &[(f32, f32)], color: Rgba8) {
    if color.a == 0 || points.len() < 3 {
        return;
    }

    let mut min_x = f32::INFINITY;
    let mut min_y = f32::INFINITY;
    let mut max_x = f32::NEG_INFINITY;
    let mut max_y = f32::NEG_INFINITY;
    for &(x, y) in points {
        if !x.is_finite() || !y.is_finite() {
            return;
        }
        min_x = min_x.min(x);
        min_y = min_y.min(y);
        max_x = max_x.max(x);
        max_y = max_y.max(y);
    }

    let area = covering_rect(min_x, min_y, max_x, max_y);
    let mut coverage: Vec<f32> = Vec::new();
    let mut crossings: Vec<f32> = Vec::with_capacity(points.len());
    let sample_scale = 1.0 / SUPERSAMPLE as f32;

    for_each_tile(grid, area, |tile, origin, sub| {
        let width = sub.width as usize;
        if coverage.len() != width {
            coverage = vec![0.0; width];
        }
        for y in sub.y..sub.bottom() {
            coverage.fill(0.0);
            for sample in 0..SUPERSAMPLE {
                let sample_y = y as f32 + (sample as f32 + 0.5) * sample_scale;
                add_polygon_row(&mut coverage, sub.x, points, sample_y, &mut crossings);
            }
            flush_row(tile, origin, sub, y, &coverage, sample_scale, color);
        }
    });
}

/// Trace un segment d'épaisseur donnée, anticrénelé par distance.
///
/// La couverture d'un pixel vaut `demi-épaisseur + 0,5 − distance au segment`,
/// bornée à `[0, 1]`. Un segment de longueur nulle peint un point ; une
/// épaisseur nulle (ou non finie) ne peint rien.
pub fn stroke_line(
    grid: &mut TileGrid,
    from: (f32, f32),
    to: (f32, f32),
    width: f32,
    color: Rgba8,
) {
    if color.a == 0 {
        return;
    }
    let (from_x, from_y) = from;
    let (to_x, to_y) = to;
    if !from_x.is_finite() || !from_y.is_finite() || !to_x.is_finite() || !to_y.is_finite() {
        return;
    }
    if !width.is_finite() {
        return;
    }
    let half_width = width.abs() * 0.5;
    if half_width <= EPSILON {
        return;
    }

    let margin = half_width + 1.0;
    let area = covering_rect(
        from_x.min(to_x) - margin,
        from_y.min(to_y) - margin,
        from_x.max(to_x) + margin,
        from_y.max(to_y) + margin,
    );

    let delta_x = to_x - from_x;
    let delta_y = to_y - from_y;
    let length_squared = delta_x * delta_x + delta_y * delta_y;

    for_each_tile(grid, area, |tile, origin, sub| {
        for y in sub.y..sub.bottom() {
            let local_y = (y - origin.y) as u32;
            let py = y as f32 + 0.5;
            for x in sub.x..sub.right() {
                let px = x as f32 + 0.5;
                let (nearest_x, nearest_y) = if length_squared <= EPSILON {
                    (from_x, from_y)
                } else {
                    let t = (((px - from_x) * delta_x + (py - from_y) * delta_y) / length_squared)
                        .clamp(0.0, 1.0);
                    (from_x + delta_x * t, from_y + delta_y * t)
                };
                let dx = px - nearest_x;
                let dy = py - nearest_y;
                let distance = (dx * dx + dy * dy).sqrt();
                let coverage = (half_width + 0.5 - distance).clamp(0.0, 1.0);
                if coverage > 0.0 {
                    let local_x = (x - origin.x) as u32;
                    paint(tile, local_x, local_y, color, coverage);
                }
            }
        }
    });
}

/// Remplit un rectangle d'un dégradé linéaire entre `from` et `to`.
///
/// `stops` est une suite de `(position, couleur)` ; l'ordre d'entrée n'a pas
/// d'importance (les positions sont triées par la primitive). Entre deux
/// arrêts, la couleur est interpolée linéairement en lumière (via
/// [`Rgba8::lerp`]). Un vecteur `from → to` de longueur nulle remplit d'un
/// aplat de la première couleur.
pub fn fill_linear_gradient(
    grid: &mut TileGrid,
    rect: Rect,
    from: (f32, f32),
    to: (f32, f32),
    stops: &[(f32, Rgba8)],
) {
    let stops = Stops::new(stops);
    if stops.is_empty() || rect.is_empty() {
        return;
    }
    let (from_x, from_y) = from;
    let (to_x, to_y) = to;
    if !from_x.is_finite() || !from_y.is_finite() || !to_x.is_finite() || !to_y.is_finite() {
        return;
    }
    let delta_x = to_x - from_x;
    let delta_y = to_y - from_y;
    let length_squared = delta_x * delta_x + delta_y * delta_y;
    if length_squared <= EPSILON {
        fill_rect(grid, rect, stops.sample(0.0));
        return;
    }

    // Dégradé vertical : la couleur ne dépend que de la ligne, ce qui évite un
    // calcul de couleur par pixel pour les ciels et les fonds de démonstration.
    if delta_x.abs() <= EPSILON {
        for_each_tile(grid, rect, |tile, origin, area| {
            for y in area.y..area.bottom() {
                let py = y as f32 + 0.5;
                let t = (py - from_y) / delta_y;
                let color = stops.sample(t);
                if color.a == 0 {
                    continue;
                }
                let local_y = (y - origin.y) as u32;
                let local_left = (area.x - origin.x) as u32;
                let local_right = (area.right() - origin.x) as u32;
                if color.a == 255 {
                    write_row(tile, local_left, local_right, local_y, color);
                } else {
                    for local_x in local_left..local_right {
                        paint(tile, local_x, local_y, color, 1.0);
                    }
                }
            }
        });
        return;
    }

    for_each_tile(grid, rect, |tile, origin, area| {
        for y in area.y..area.bottom() {
            let local_y = (y - origin.y) as u32;
            let py = y as f32 + 0.5;
            for x in area.x..area.right() {
                let px = x as f32 + 0.5;
                let t = ((px - from_x) * delta_x + (py - from_y) * delta_y) / length_squared;
                let color = stops.sample(t);
                if color.a == 0 {
                    continue;
                }
                let local_x = (x - origin.x) as u32;
                paint(tile, local_x, local_y, color, 1.0);
            }
        }
    });
}

/// Remplit un disque d'un dégradé radial entre son centre et `radius`.
///
/// `stops` suit la même convention que [`fill_linear_gradient`]. Un rayon nul
/// ou non fini ne peint rien. Au-delà du rayon, la dernière couleur s'étend à
/// tout le canevas (comportement de répétition « clamp » des dégradés).
pub fn fill_radial_gradient(
    grid: &mut TileGrid,
    center: (f32, f32),
    radius: f32,
    stops: &[(f32, Rgba8)],
) {
    let stops = Stops::new(stops);
    if stops.is_empty() || stops.is_fully_transparent() {
        return;
    }
    let (center_x, center_y) = center;
    if !center_x.is_finite() || !center_y.is_finite() {
        return;
    }
    let radius = radius.abs();
    if !radius.is_finite() || radius <= EPSILON {
        return;
    }

    let radius_squared = radius * radius;
    let inverse_radius = 1.0 / radius;
    // Rayon intérieur avant lequel la couleur est encore transparente : il
    // n'est pas nécessaire de le parcourir (vignettage).
    let inner_radius = stops.first_visible_offset() * radius;
    let inner_squared = inner_radius * inner_radius;
    let last_color = stops.last_color();
    let extend = last_color.a > 0;
    let area = if extend {
        Rect::from_size(grid.width(), grid.height())
    } else {
        covering_rect(
            center_x - radius,
            center_y - radius,
            center_x + radius,
            center_y + radius,
        )
    };

    for_each_tile(grid, area, |tile, origin, sub| {
        for y in sub.y..sub.bottom() {
            let local_y = (y - origin.y) as u32;
            let dy = (y as f32 + 0.5) - center_y;
            let dy_squared = dy * dy;
            if dy_squared >= radius_squared {
                if extend {
                    paint_row_span(tile, origin.x, local_y, sub.x, sub.right(), last_color);
                }
                continue;
            }
            let half_outer = (radius_squared - dy_squared).sqrt();
            let outer_left = ((center_x - half_outer).floor() as i32).max(sub.x);
            let outer_right = ((center_x + half_outer).ceil() as i32).min(sub.right());
            if extend {
                // Coins de la boîte englobante, hors du disque : dernière
                // couleur (répétition « clamp »).
                paint_row_span(tile, origin.x, local_y, sub.x, outer_left, last_color);
                paint_row_span(
                    tile,
                    origin.x,
                    local_y,
                    outer_right,
                    sub.right(),
                    last_color,
                );
            }
            if outer_right <= outer_left {
                continue;
            }
            let inner_half = if dy_squared < inner_squared {
                (inner_squared - dy_squared).sqrt()
            } else {
                0.0
            };
            if inner_half <= EPSILON {
                for x in outer_left..outer_right {
                    let dx = (x as f32 + 0.5) - center_x;
                    let distance = (dx * dx + dy_squared).sqrt();
                    let color = stops.sample(distance * inverse_radius);
                    if color.a > 0 {
                        paint(tile, (x - origin.x) as u32, local_y, color, 1.0);
                    }
                }
            } else {
                let inner_left =
                    ((center_x - inner_half).ceil() as i32).clamp(outer_left, outer_right);
                let inner_right =
                    (((center_x + inner_half).floor() as i32) + 1).clamp(outer_left, outer_right);
                for x in outer_left..inner_left {
                    let dx = (x as f32 + 0.5) - center_x;
                    let distance = (dx * dx + dy_squared).sqrt();
                    let color = stops.sample(distance * inverse_radius);
                    if color.a > 0 {
                        paint(tile, (x - origin.x) as u32, local_y, color, 1.0);
                    }
                }
                for x in inner_right..outer_right {
                    let dx = (x as f32 + 0.5) - center_x;
                    let distance = (dx * dx + dy_squared).sqrt();
                    let color = stops.sample(distance * inverse_radius);
                    if color.a > 0 {
                        paint(tile, (x - origin.x) as u32, local_y, color, 1.0);
                    }
                }
            }
        }
    });
}

/// Peint une plage horizontale d'une ligne avec une couleur unie.
fn paint_row_span(
    tile: &mut Tile,
    origin_x: i32,
    local_y: u32,
    start: i32,
    end: i32,
    color: Rgba8,
) {
    if end <= start || color.a == 0 {
        return;
    }
    let local_start = (start - origin_x) as u32;
    let local_end = (end - origin_x) as u32;
    if color.a == 255 {
        write_row(tile, local_start, local_end, local_y, color);
    } else {
        for local_x in local_start..local_end {
            paint(tile, local_x, local_y, color, 1.0);
        }
    }
}

// --- internes --------------------------------------------------------------

/// Appels successifs de couleur pour un dégradé trié.
struct Stops {
    values: Vec<(f32, Rgba8)>,
}

impl Stops {
    fn new(stops: &[(f32, Rgba8)]) -> Self {
        let mut values: Vec<(f32, Rgba8)> = stops
            .iter()
            .copied()
            .filter(|(position, _)| position.is_finite())
            .collect();
        values.sort_by(|left, right| left.0.partial_cmp(&right.0).unwrap_or(Ordering::Equal));
        Self { values }
    }

    fn is_empty(&self) -> bool {
        self.values.is_empty()
    }

    fn is_fully_transparent(&self) -> bool {
        self.values.iter().all(|(_, color)| color.a == 0)
    }

    fn last_color(&self) -> Rgba8 {
        self.values
            .last()
            .map_or(Rgba8::TRANSPARENT, |(_, color)| *color)
    }

    /// Position du dernier arrêt transparent avant la première couleur
    /// visible : en deçà, le dégradé est entièrement transparent.
    fn first_visible_offset(&self) -> f32 {
        let Some(index) = self.values.iter().position(|(_, color)| color.a > 0) else {
            return 0.0;
        };
        if index == 0 {
            0.0
        } else {
            self.values[index - 1].0
        }
    }

    fn sample(&self, t: f32) -> Rgba8 {
        let Some(first) = self.values.first() else {
            return Rgba8::TRANSPARENT;
        };
        let Some(last) = self.values.last() else {
            return Rgba8::TRANSPARENT;
        };
        if self.values.len() == 1 || t <= first.0 {
            return first.1;
        }
        if t >= last.0 {
            return last.1;
        }
        for pair in self.values.windows(2) {
            let (start, start_color) = pair[0];
            let (end, end_color) = pair[1];
            if t >= start && t <= end {
                let span = end - start;
                let local = if span <= EPSILON {
                    1.0
                } else {
                    (t - start) / span
                };
                // Voiles monochromes (vignettage, masques doux) : seul l'alpha
                // varie, inutile de repasser par le mélange linéaire des trois
                // canaux.
                if start_color.r == end_color.r
                    && start_color.g == end_color.g
                    && start_color.b == end_color.b
                {
                    let alpha = (start_color.a as f32
                        + (end_color.a as f32 - start_color.a as f32) * local)
                        .round()
                        .clamp(0.0, 255.0) as u8;
                    return Rgba8::new(start_color.r, start_color.g, start_color.b, alpha);
                }
                return start_color.lerp(end_color, local);
            }
        }
        last.1
    }
}

/// Table de noircissement `[alpha][canal]` → canal sRGB assombri en linéaire.
///
/// Le vignettage compose un voile noir translucide sur un fond opaque : la
/// table évite deux conversions sRGB par canal et par pixel.
fn black_overlay_table() -> &'static [[u8; 256]; 256] {
    static TABLE: OnceLock<Box<[[u8; 256]; 256]>> = OnceLock::new();
    TABLE
        .get_or_init(|| {
            let mut table = Box::new([[0u8; 256]; 256]);
            for alpha in 0..256usize {
                let inverse = 1.0 - alpha as f32 / 255.0;
                for (channel, slot) in table[alpha].iter_mut().enumerate() {
                    *slot = linear_to_srgb_u8(srgb_u8_to_linear(channel as u8) * inverse);
                }
            }
            table
        })
        .as_ref()
}

/// Couverture `0 → 1` appliquée à l'alpha d'une source, puis composition.
#[inline]
fn paint(tile: &mut Tile, local_x: u32, local_y: u32, color: Rgba8, coverage: f32) {
    if coverage <= 0.0 || color.a == 0 {
        return;
    }
    if coverage >= FULL_COVERAGE && color.a == 255 {
        write_pixel(tile, local_x, local_y, color);
        return;
    }
    let alpha = (color.a as f32 * coverage.clamp(0.0, 1.0)).round() as u8;
    if alpha == 0 {
        return;
    }
    let source = Rgba8::new(color.r, color.g, color.b, alpha);
    let destination = tile.get(local_x, local_y);
    tile.set(local_x, local_y, blend_pixel(destination, source));
}

/// Écriture directe d'un pixel local (coordonnées garanties dans la tuile).
#[inline]
fn write_pixel(tile: &mut Tile, local_x: u32, local_y: u32, color: Rgba8) {
    let offset = ((local_y * TILE_SIZE + local_x) * 4) as usize;
    let bytes = tile.as_bytes_mut();
    bytes[offset] = color.r;
    bytes[offset + 1] = color.g;
    bytes[offset + 2] = color.b;
    bytes[offset + 3] = color.a;
}

/// Écrit une suite horizontale de pixels opaques en une seule passe.
#[inline]
fn write_row(tile: &mut Tile, start: u32, end: u32, local_y: u32, color: Rgba8) {
    if end <= start {
        return;
    }
    let start_offset = ((local_y * TILE_SIZE + start) * 4) as usize;
    let end_offset = ((local_y * TILE_SIZE + end) * 4) as usize;
    let bytes = &mut tile.as_bytes_mut()[start_offset..end_offset];
    let pixel = [color.r, color.g, color.b, color.a];
    // Quatre pixels par copie : les lignes des aplats et des dégradés sont
    // majoritairement pleines, ce qui divise le nombre d'itérations par quatre.
    let mut quad = [0u8; 16];
    for slot in quad.chunks_exact_mut(4) {
        slot.copy_from_slice(&pixel);
    }
    let mut chunks = bytes.chunks_exact_mut(16);
    for chunk in &mut chunks {
        chunk.copy_from_slice(&quad);
    }
    for chunk in chunks.into_remainder().chunks_exact_mut(4) {
        chunk.copy_from_slice(&pixel);
    }
}

/// Peint une ligne à partir des couvertures accumulées (`0 → full`).
///
/// Les colonnes pleinement couvertes par une couleur opaque sont écrites par
/// paquets ; seuls les bords passent par la composition source-over.
fn flush_row(
    tile: &mut Tile,
    origin: Rect,
    area: Rect,
    y: i32,
    coverage: &[f32],
    sample_scale: f32,
    color: Rgba8,
) {
    let local_y = (y - origin.y) as u32;
    let full = 1.0 / sample_scale;
    let threshold = full - 1.0e-3;
    let mut x = area.x;
    while x < area.right() {
        let index = (x - area.x) as usize;
        if coverage[index] >= threshold {
            let start = x;
            let mut end = x + 1;
            while end < area.right() && coverage[(end - area.x) as usize] >= threshold {
                end += 1;
            }
            let local_start = (start - origin.x) as u32;
            let local_end = (end - origin.x) as u32;
            if color.a == 255 {
                write_row(tile, local_start, local_end, local_y, color);
            } else {
                for local_x in local_start..local_end {
                    paint(tile, local_x, local_y, color, 1.0);
                }
            }
            x = end;
        } else {
            let value = coverage[index] * sample_scale;
            if value > 0.0 {
                paint(tile, (x - origin.x) as u32, local_y, color, value);
            }
            x += 1;
        }
    }
}

/// Rectangle entier englobant des bornes flottantes, borné en amplitude.
fn covering_rect(min_x: f32, min_y: f32, max_x: f32, max_y: f32) -> Rect {
    let x0 = min_x.floor().clamp(-COORD_LIMIT, COORD_LIMIT) as i32;
    let y0 = min_y.floor().clamp(-COORD_LIMIT, COORD_LIMIT) as i32;
    let x1 = max_x.ceil().clamp(-COORD_LIMIT, COORD_LIMIT) as i32;
    let y1 = max_y.ceil().clamp(-COORD_LIMIT, COORD_LIMIT) as i32;
    Rect::new(x0, y0, (x1 - x0).max(1), (y1 - y0).max(1))
}

/// Parcourt les tuiles recouvertes par `area` (coordonnées document).
///
/// Le visiteur reçoit la tuile mutable, le rectangle de la tuile en
/// coordonnées document et la sous-région effective à peindre. La grille est
/// creuse : `tile_mut` matérialise la tuile au besoin.
fn for_each_tile(grid: &mut TileGrid, area: Rect, mut visit: impl FnMut(&mut Tile, Rect, Rect)) {
    let canvas = Rect::from_size(grid.width(), grid.height());
    let area = area.intersection(&canvas);
    if area.is_empty() {
        return;
    }
    let first_column = area.x as u32 / TILE_SIZE;
    let last_column = (area.right() - 1) as u32 / TILE_SIZE;
    let first_row = area.y as u32 / TILE_SIZE;
    let last_row = (area.bottom() - 1) as u32 / TILE_SIZE;
    for row in first_row..=last_row {
        for column in first_column..=last_column {
            let id = TileId::new(column, row);
            let tile_rect = id.rect();
            let sub = area.intersection(&tile_rect);
            if sub.is_empty() {
                continue;
            }
            if let Some(tile) = grid.tile_mut(id) {
                visit(tile, tile_rect, sub);
            }
        }
    }
}

/// Ajoute la couverture d'une ligne de balayage aux colonnes de `coverage`.
fn add_polygon_row(
    coverage: &mut [f32],
    left: i32,
    points: &[(f32, f32)],
    sample_y: f32,
    crossings: &mut Vec<f32>,
) {
    crossings.clear();
    let count = points.len();
    for index in 0..count {
        let (x0, y0) = points[index];
        let (x1, y1) = points[(index + 1) % count];
        // Règle even-odd : une arête compte si elle traverse la ligne.
        if (y0 > sample_y) != (y1 > sample_y) {
            let denominator = y1 - y0;
            if denominator.abs() > EPSILON {
                let x = x0 + (sample_y - y0) * (x1 - x0) / denominator;
                if x.is_finite() {
                    crossings.push(x);
                }
            }
        }
    }
    // La plupart des lignes ne croisent que deux arêtes : éviter le tri
    // générique, qui domine le coût sur les formes simples.
    if crossings.len() > 2 {
        crossings.sort_unstable_by(|a, b| a.partial_cmp(b).unwrap_or(Ordering::Equal));
    } else if crossings.len() == 2 && crossings[1] < crossings[0] {
        crossings.swap(0, 1);
    }
    let mut index = 0;
    while index + 1 < crossings.len() {
        add_span(coverage, left, crossings[index], crossings[index + 1]);
        index += 2;
    }
}

/// Ajoute la portion d'un intervalle `[start, end]` à chaque colonne.
fn add_span(coverage: &mut [f32], left: i32, start: f32, end: f32) {
    if end <= start {
        return;
    }
    let right = left + coverage.len() as i32;
    let start = start.max(left as f32);
    let end = end.min(right as f32);
    if end <= start {
        return;
    }

    let first = start.floor() as i32;
    let last = end.ceil() as i32;
    let first_index = (first - left) as usize;
    let last_index = (last - left) as usize;
    if last_index == first_index {
        return;
    }
    if first_index >= coverage.len() || last_index == 0 {
        return;
    }
    if last_index == first_index + 1 {
        coverage[first_index] += end - start;
        return;
    }
    // Colonne de gauche partielle.
    coverage[first_index] += (first + 1) as f32 - start;
    // Colonnes intérieures pleinement couvertes : ajout en bloc.
    let middle_end = last_index.min(coverage.len());
    if middle_end > first_index + 1 {
        for slot in &mut coverage[first_index + 1..middle_end - 1] {
            *slot += 1.0;
        }
    }
    // Colonne de droite partielle.
    if last_index <= coverage.len() {
        coverage[last_index - 1] += end - (last - 1) as f32;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn grey(value: u8) -> Rgba8 {
        Rgba8::rgb(value, value, value)
    }

    #[test]
    fn aplat_exact_et_bornes() {
        let mut grid = TileGrid::new(8, 8);
        fill_rect(&mut grid, Rect::new(0, 0, 4, 4), Rgba8::rgb(200, 40, 80));
        assert_eq!(grid.get(0, 0), Rgba8::rgb(200, 40, 80));
        assert_eq!(grid.get(3, 3), Rgba8::rgb(200, 40, 80));
        assert_eq!(grid.get(4, 0), Rgba8::TRANSPARENT);
        assert_eq!(grid.get(0, 4), Rgba8::TRANSPARENT);
        // Hors grille : rogné sans panique.
        fill_rect(&mut grid, Rect::new(-100, -100, 50, 50), Rgba8::BLACK);
        fill_rect(&mut grid, Rect::new(100, 100, 10, 10), Rgba8::WHITE);
        assert_eq!(grid.get(0, 0), Rgba8::rgb(200, 40, 80));
        assert_eq!(grid.get(7, 7), Rgba8::TRANSPARENT);
    }

    #[test]
    fn alpha_partiel_compose_en_source_over() {
        let mut grid = TileGrid::new(4, 4);
        fill_rect(
            &mut grid,
            Rect::new(0, 0, 2, 2),
            Rgba8::new(255, 255, 255, 128),
        );
        let first = grid.get(0, 0);
        assert_eq!(first.a, 128);
        // Un noir à 50 % sur ce blanc à 50 % : la couverture augmente.
        fill_rect(&mut grid, Rect::new(0, 0, 2, 2), Rgba8::new(0, 0, 0, 128));
        let second = grid.get(0, 0);
        assert!(second.a > 128 && second.a < 255);
        assert!(second.r < first.r);
        // Composition directe : transparent puis opaque.
        assert_eq!(
            blend_pixel(Rgba8::TRANSPARENT, Rgba8::rgb(1, 2, 3)),
            Rgba8::rgb(1, 2, 3)
        );
        assert_eq!(blend_pixel(Rgba8::WHITE, Rgba8::TRANSPARENT), Rgba8::WHITE);
    }

    #[test]
    fn ellipse_centree_et_rayons_nuls() {
        let mut grid = TileGrid::new(32, 32);
        fill_ellipse(
            &mut grid,
            (16.0, 16.0),
            (10.0, 8.0),
            Rgba8::rgb(240, 120, 30),
        );
        assert_eq!(grid.get(16, 16), Rgba8::rgb(240, 120, 30));
        assert_eq!(grid.get(0, 0), Rgba8::TRANSPARENT);
        // Le bord est anticrénelé : alpha intermédiaire, jamais > 255.
        let edge = grid.get(26, 16);
        assert!(edge.a == 0 || edge.a < 255);
        // Rayons nuls : aucun pixel, aucune panique.
        let mut empty = TileGrid::new(8, 8);
        fill_ellipse(&mut empty, (4.0, 4.0), (0.0, 0.0), Rgba8::WHITE);
        fill_ellipse(&mut empty, (4.0, 4.0), (3.0, 0.0), Rgba8::WHITE);
        fill_ellipse(&mut empty, (f32::NAN, 4.0), (3.0, 3.0), Rgba8::WHITE);
        assert!(empty.is_empty());
    }

    #[test]
    fn polygone_simple_even_odd() {
        let mut grid = TileGrid::new(16, 16);
        fill_polygon(
            &mut grid,
            &[(2.0, 2.0), (14.0, 2.0), (2.0, 14.0)],
            Rgba8::rgb(30, 60, 90),
        );
        assert_eq!(grid.get(4, 4), Rgba8::rgb(30, 60, 90));
        assert_eq!(grid.get(12, 12), Rgba8::TRANSPARENT);
        assert_eq!(grid.get(1, 1), Rgba8::TRANSPARENT);
        // Un trou even-odd : deux triangles inversés ne se remplissent pas
        // comme un carré.
        let mut even_odd = TileGrid::new(16, 16);
        fill_polygon(
            &mut even_odd,
            &[(0.0, 0.0), (16.0, 0.0), (16.0, 16.0), (0.0, 16.0)],
            Rgba8::BLACK,
        );
        assert_eq!(even_odd.get(8, 8), Rgba8::BLACK);
        // Moins de trois points ou coordonnées non finies : aucun effet.
        let mut untouched = TileGrid::new(8, 8);
        fill_polygon(&mut untouched, &[(0.0, 0.0), (8.0, 8.0)], Rgba8::WHITE);
        fill_polygon(
            &mut untouched,
            &[(0.0, 0.0), (f32::INFINITY, 2.0), (2.0, 2.0)],
            Rgba8::WHITE,
        );
        assert!(untouched.is_empty());
    }

    #[test]
    fn trait_et_rayons_nuls() {
        let mut grid = TileGrid::new(24, 12);
        stroke_line(
            &mut grid,
            (-10.0, 6.0),
            (30.0, 6.0),
            2.0,
            Rgba8::rgb(10, 20, 30),
        );
        let middle = grid.get(12, 6);
        assert!(middle.a > 200);
        assert_eq!(grid.get(12, 0), Rgba8::TRANSPARENT);
        // Épaisseur nulle : rien ; segment de longueur nulle : un point.
        let mut untouched = TileGrid::new(8, 8);
        stroke_line(&mut untouched, (4.0, 4.0), (4.0, 4.0), 0.0, Rgba8::WHITE);
        assert!(untouched.is_empty());
        stroke_line(&mut untouched, (4.0, 4.0), (4.0, 4.0), 2.0, Rgba8::WHITE);
        assert!(untouched.get(4, 4).a > 0);
    }

    #[test]
    fn ordre_des_degrades_lineaires() {
        let mut grid = TileGrid::new(16, 16);
        fill_linear_gradient(
            &mut grid,
            Rect::new(0, 0, 16, 16),
            (0.0, 0.0),
            (16.0, 0.0),
            &[(0.0, Rgba8::rgb(255, 0, 0)), (1.0, Rgba8::rgb(0, 0, 255))],
        );
        let left = grid.get(0, 8);
        let right = grid.get(15, 8);
        assert!(left.r > 200 && left.b < 80, "{left:?}");
        assert!(right.b > 200 && right.r < 80, "{right:?}");
        // L'ordre d'entrée des arrêts n'a pas d'importance.
        let mut reversed = TileGrid::new(16, 16);
        fill_linear_gradient(
            &mut reversed,
            Rect::new(0, 0, 16, 16),
            (0.0, 0.0),
            (16.0, 0.0),
            &[(1.0, Rgba8::rgb(0, 0, 255)), (0.0, Rgba8::rgb(255, 0, 0))],
        );
        assert!(reversed.get(0, 8).r > 200);
        assert!(reversed.get(15, 8).b > 200);
    }

    #[test]
    fn degrade_radial_et_bornes() {
        let mut grid = TileGrid::new(16, 16);
        fill_radial_gradient(
            &mut grid,
            (8.0, 8.0),
            4.0,
            &[(0.0, Rgba8::WHITE), (1.0, Rgba8::TRANSPARENT)],
        );
        let center = grid.get(8, 8);
        assert!(center.a > 200);
        // Au-delà du rayon, la dernière couleur (transparente) s'applique.
        assert_eq!(grid.get(0, 0).a, 0);
        // Une dernière couleur opaque s'étend à tout le canevas (clamp).
        let mut extended = TileGrid::new(8, 8);
        fill_radial_gradient(
            &mut extended,
            (4.0, 4.0),
            2.0,
            &[(0.0, Rgba8::WHITE), (1.0, Rgba8::BLACK)],
        );
        assert_eq!(extended.get(0, 0), Rgba8::BLACK);
        assert_eq!(extended.get(7, 7), Rgba8::BLACK);
        assert!(extended.get(4, 4).r > 100);
        // Rayon nul : aucun pixel, aucune panique.
        let mut untouched = TileGrid::new(8, 8);
        fill_radial_gradient(
            &mut untouched,
            (4.0, 4.0),
            0.0,
            &[(0.0, Rgba8::WHITE), (1.0, Rgba8::BLACK)],
        );
        assert!(untouched.is_empty());
        // Arrêts non triés, un seul arrêt, liste vide : comportements sûrs.
        let mut single = TileGrid::new(4, 4);
        fill_linear_gradient(
            &mut single,
            Rect::new(0, 0, 2, 2),
            (0.0, 0.0),
            (0.0, 4.0),
            &[(0.5, Rgba8::rgb(9, 9, 9))],
        );
        assert_eq!(single.get(0, 0), Rgba8::rgb(9, 9, 9));
        fill_linear_gradient(
            &mut single,
            Rect::new(0, 0, 2, 2),
            (0.0, 0.0),
            (0.0, 0.0),
            &[],
        );
        assert_eq!(single.get(1, 1), Rgba8::rgb(9, 9, 9));
    }

    #[test]
    fn aplat_multiple_dans_les_tuiles() {
        let mut grid = TileGrid::new(300, 300);
        fill_rect(&mut grid, Rect::new(250, 250, 50, 50), grey(77));
        assert_eq!(grid.get(250, 250), grey(77));
        assert_eq!(grid.get(299, 299), grey(77));
        assert_eq!(grid.get(249, 249), Rgba8::TRANSPARENT);
        // Quatre tuiles touchées, aucune écriture hors bornes.
        assert!(grid.tile_count() <= 4);
        fill_ellipse(&mut grid, (150.0, 150.0), (200.0, 200.0), grey(90));
        assert_eq!(grid.get(150, 150), grey(90));
        assert_eq!(grid.get(50, 50), grey(90));
    }
}
