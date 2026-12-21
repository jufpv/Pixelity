//! Sélections : masques de couverture, formes géométriques et opérations.
//!
//! Un masque de sélection est une [`TileGrid`] aux dimensions du document dont
//! la couverture de chaque pixel est portée par le canal `r` (`0..=255`), avec
//! `r = g = b = v` et `a = 255` lorsque `v > 0` ; une tuile absente vaut une
//! couverture nulle. Ce format est directement compatible avec les masques
//! bitmap du moteur (le compositeur lit `.r`) et avec `ContentMap::set_mask`.
//!
//! Toutes les opérations sont pures, déterministes (aucune horloge, aucun
//! aléatoire) et ne paniquent jamais sur des coordonnées hors bornes ou des
//! dimensions nulles.

use std::collections::{BTreeMap, VecDeque};

use crate::color::Rgba8;
use crate::geom::Rect;
use crate::tile::TileGrid;
use crate::vector::Vec2;

/// Nombre d'échantillons par axe pour l'anticrénelage des formes.
const SUPERSAMPLE: u32 = 4;

/// Tolérance numérique pour les dénominateurs et les comparaisons flottantes.
const EPSILON: f32 = 1e-6;

/// Mode de combinaison d'une nouvelle forme avec une sélection existante.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SelectionMode {
    /// Remplace entièrement la sélection précédente.
    Replace,
    /// Ajoute la forme à la sélection (union).
    Add,
    /// Retire la forme de la sélection.
    Subtract,
    /// Conserve l'intersection avec la forme.
    Intersect,
}

impl SelectionMode {
    /// Depuis le libellé français du catalogue UI (`"Nouveau"`, `"Ajouter"`,
    /// `"Soustraire"`, `"Intersection"`), insensible à la casse et aux accents
    /// simples ; toute valeur inconnue donne [`SelectionMode::Replace`].
    pub fn parse(label: &str) -> Self {
        let normalized: String = label
            .trim()
            .to_lowercase()
            .chars()
            .map(strip_simple_accent)
            .filter(|c| !c.is_whitespace() && *c != '-' && *c != '_')
            .collect();
        match normalized.as_str() {
            "ajouter" | "add" => Self::Add,
            "soustraire" | "subtract" => Self::Subtract,
            "intersection" | "intersect" | "intersecter" => Self::Intersect,
            _ => Self::Replace,
        }
    }
}

/// Résumé statistique d'un masque de sélection.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SelectionSummary {
    /// Plus petit rectangle contenant les pixels de couverture non nulle
    /// (`Rect::empty()` si le masque est vide).
    pub bounds: Rect,
    /// Nombre de pixels de couverture non nulle.
    pub non_zero: u64,
    /// Somme des couvertures divisée par 255 puis par l'aire du canevas,
    /// dans `[0, 1]` (`0` si l'une des dimensions est nulle).
    pub covered: f64,
}

/// Normalise une lettre accentuée simple vers son équivalent ASCII.
fn strip_simple_accent(c: char) -> char {
    match c {
        'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' => 'a',
        'ç' => 'c',
        'è' | 'é' | 'ê' | 'ë' => 'e',
        'ì' | 'í' | 'î' | 'ï' => 'i',
        'ñ' => 'n',
        'ò' | 'ó' | 'ô' | 'õ' | 'ö' => 'o',
        'ù' | 'ú' | 'û' | 'ü' => 'u',
        'ý' | 'ÿ' => 'y',
        other => other,
    }
}

/// Lit la couverture d'un pixel ; hors bornes ou tuile absente vaut `0`.
#[inline]
fn get_coverage(mask: &TileGrid, x: i32, y: i32) -> u8 {
    if x < 0 || y < 0 || x >= mask.width() as i32 || y >= mask.height() as i32 {
        return 0;
    }
    mask.get(x, y).r
}

/// Écrit la couverture d'un pixel ; hors bornes, sans effet.
#[cfg(test)]
#[inline]
fn set_coverage(mask: &mut TileGrid, x: i32, y: i32, value: u8) {
    if x < 0 || y < 0 || x >= mask.width() as i32 || y >= mask.height() as i32 {
        return;
    }
    if value == 0 {
        if mask.get(x, y).r != 0 {
            mask.set(x, y, Rgba8::TRANSPARENT);
        }
    } else {
        mask.set(x, y, Rgba8::new(value, value, value, 255));
    }
}

/// Pixel RGBA correspondant à une couverture (transparent si nul).
#[inline]
fn coverage_pixel(value: u8) -> Rgba8 {
    if value == 0 {
        Rgba8::TRANSPARENT
    } else {
        Rgba8::new(value, value, value, 255)
    }
}

/// Extrait la couverture du canevas dans un tampon dense `width × height`.
fn coverage_buffer(mask: &TileGrid) -> Vec<u8> {
    let width = mask.width();
    let height = mask.height();
    let w = width as usize;
    let h = height as usize;
    let total = w.saturating_mul(h);
    let mut buffer = vec![0u8; total];
    if width == 0 || height == 0 {
        return buffer;
    }
    let document = Rect::from_size(width, height);
    for (id, tile) in mask.iter_tiles() {
        let tile_rect = id.rect();
        let area = tile_rect.intersection(&document);
        if area.is_empty() {
            continue;
        }
        let origin_x = tile_rect.x;
        let origin_y = tile_rect.y;
        for y in area.y..area.bottom() {
            let local_y = (y - origin_y) as u32;
            for x in area.x..area.right() {
                let local_x = (x - origin_x) as u32;
                let value = tile.get(local_x, local_y).r;
                if value > 0 {
                    buffer[y as usize * w + x as usize] = value;
                }
            }
        }
    }
    buffer
}

/// Construit une grille à partir d'un tampon dense de couvertures.
fn grid_from_buffer(width: u32, height: u32, buffer: &[u8]) -> TileGrid {
    let w = width as usize;
    TileGrid::from_fn(width, height, |x, y| {
        let value = buffer
            .get(y as usize * w + x as usize)
            .copied()
            .unwrap_or(0);
        coverage_pixel(value)
    })
}

/// Rectangle de sélection, rogné au document.
///
/// Le rectangle étant entier et aligné sur la grille de pixels, le résultat
/// est pixel-exact : les pixels `x..right`, `y..bottom` valent `255` et le
/// bord extérieur `0`. `antialias` est conservé dans la signature pour
/// l'homogénéité de l'API mais n'a aucun effet sur un rectangle entier.
pub fn from_rect(width: u32, height: u32, rect: Rect, _antialias: bool) -> TileGrid {
    let clipped = rect.clip(width, height);
    if clipped.is_empty() || width == 0 || height == 0 {
        return TileGrid::new(width, height);
    }
    TileGrid::from_fn(width, height, |x, y| {
        let inside = clipped.contains(x as i32, y as i32);
        coverage_pixel(if inside { 255 } else { 0 })
    })
}

/// Ellipse inscrite dans `rect`, rognée au document.
///
/// Les demi-axes valent `rect.width / 2` et `rect.height / 2`, centrés sur le
/// centre du rectangle. Sans anticrénelage (`antialias = false`), un pixel est
/// sélectionné (`255`) si son centre est à l'intérieur ou sur l'ellipse. Avec
/// anticrénelage, la couverture est le nombre de sous-échantillons d'une
/// grille déterministe `4 × 4` situés dans l'ellipse, converti en `0..=255`.
pub fn from_ellipse(width: u32, height: u32, rect: Rect, antialias: bool) -> TileGrid {
    let clipped = rect.clip(width, height);
    if clipped.is_empty() || rect.width <= 0 || rect.height <= 0 || width == 0 || height == 0 {
        return TileGrid::new(width, height);
    }
    let center_x = rect.x as f32 + rect.width as f32 * 0.5;
    let center_y = rect.y as f32 + rect.height as f32 * 0.5;
    let radius_x = rect.width as f32 * 0.5;
    let radius_y = rect.height as f32 * 0.5;
    let inverse_x = 1.0 / radius_x;
    let inverse_y = 1.0 / radius_y;
    let inside = |px: f32, py: f32| -> bool {
        let dx = (px - center_x) * inverse_x;
        let dy = (py - center_y) * inverse_y;
        dx * dx + dy * dy <= 1.0 + EPSILON
    };
    let step = 1.0 / SUPERSAMPLE as f32;
    TileGrid::from_fn(width, height, |x, y| {
        if !clipped.contains(x as i32, y as i32) {
            return Rgba8::TRANSPARENT;
        }
        let value = if antialias {
            let mut hits = 0u32;
            for sample_y in 0..SUPERSAMPLE {
                let py = y as f32 + (sample_y as f32 + 0.5) * step;
                for sample_x in 0..SUPERSAMPLE {
                    let px = x as f32 + (sample_x as f32 + 0.5) * step;
                    if inside(px, py) {
                        hits += 1;
                    }
                }
            }
            let samples = (SUPERSAMPLE * SUPERSAMPLE) as f32;
            (hits as f32 * 255.0 / samples).round() as u8
        } else {
            let px = x as f32 + 0.5;
            let py = y as f32 + 0.5;
            if inside(px, py) {
                255
            } else {
                0
            }
        };
        coverage_pixel(value)
    })
}

/// Lasso libre : polygone fermé implicite, éventuellement lissé.
///
/// `smooth` est borné dans `[0, 10]` : chaque passe de lissage Chaikin
/// (coupe de coins fermée, `3/4 · P + 1/4 · Q`) est appliquée
/// `ceil(smooth / 2)` fois (donc `0` passe si `smooth <= 0`, au plus `5`
/// passes). Moins de trois points, des coordonnées non finies ou des
/// dimensions nulles donnent une sélection vide. La rastérisation est la même
/// que celle de [`from_polygon`] ; les coordonnées hors canevas sont rognées.
pub fn from_lasso(
    width: u32,
    height: u32,
    points: &[(f32, f32)],
    smooth: f32,
    antialias: bool,
) -> TileGrid {
    if width == 0 || height == 0 || points.len() < 3 {
        return TileGrid::new(width, height);
    }
    if points
        .iter()
        .any(|&(x, y)| !x.is_finite() || !y.is_finite())
    {
        return TileGrid::new(width, height);
    }
    let smooth = if smooth.is_finite() {
        smooth.clamp(0.0, 10.0)
    } else {
        0.0
    };
    if smooth <= 0.0 {
        return from_polygon(width, height, points, antialias);
    }
    let passes = (smooth * 0.5).ceil() as usize;
    let mut current = points.to_vec();
    for _ in 0..passes {
        if current.len().saturating_mul(2) > 65_536 {
            break;
        }
        current = chaikin_closed(&current);
    }
    from_polygon(width, height, &current, antialias)
}

/// Une passe de lissage Chaikin sur un polygone fermé.
fn chaikin_closed(points: &[(f32, f32)]) -> Vec<(f32, f32)> {
    let count = points.len();
    let mut result = Vec::with_capacity(count * 2);
    for index in 0..count {
        let (x0, y0) = points[index];
        let (x1, y1) = points[(index + 1) % count];
        result.push((0.75 * x0 + 0.25 * x1, 0.75 * y0 + 0.25 * y1));
        result.push((0.25 * x0 + 0.75 * x1, 0.25 * y0 + 0.75 * y1));
    }
    result
}

/// Lasso polygonal sans lissage (règle de remplissage pair-impair).
///
/// La rastérisation est déterministe et rognée au document. Sans
/// anticrénelage, un pixel vaut `255` si son centre est à l'intérieur du
/// polygone ; avec anticrénelage, la couverture est intégrée sur quatre
/// sous-lignes verticales avec recouvrement horizontal exact, puis convertie
/// en `0..=255`. Moins de trois points ou une coordonnée non finie produisent
/// une sélection vide.
pub fn from_polygon(width: u32, height: u32, points: &[(f32, f32)], antialias: bool) -> TileGrid {
    if width == 0 || height == 0 || points.len() < 3 {
        return TileGrid::new(width, height);
    }
    if points
        .iter()
        .any(|&(x, y)| !x.is_finite() || !y.is_finite())
    {
        return TileGrid::new(width, height);
    }
    let Some(total) = (width as usize).checked_mul(height as usize) else {
        return TileGrid::new(width, height);
    };
    let mut min_y = f32::INFINITY;
    let mut max_y = f32::NEG_INFINITY;
    for &(_, y) in points {
        min_y = min_y.min(y);
        max_y = max_y.max(y);
    }
    let start_y = min_y.clamp(0.0, height as f32).floor() as i64;
    let end_y = max_y.clamp(0.0, height as f32).ceil() as i64;
    if end_y <= start_y {
        return TileGrid::new(width, height);
    }

    let w = width as usize;
    let mut buffer = vec![0u8; total];
    let mut row_coverage: Vec<f32> = Vec::new();
    let mut crossings: Vec<f32> = Vec::with_capacity(points.len());
    let sample_scale = 1.0 / SUPERSAMPLE as f32;

    for y in start_y.max(0)..end_y.min(height as i64) {
        let row_start = y as usize * w;
        if antialias {
            if row_coverage.len() != w {
                row_coverage = vec![0.0; w];
            } else {
                row_coverage.fill(0.0);
            }
            for sample in 0..SUPERSAMPLE {
                let sample_y = y as f32 + (sample as f32 + 0.5) * sample_scale;
                collect_crossings(points, sample_y, &mut crossings);
                for pair in crossings.chunks_exact(2) {
                    add_span_coverage(&mut row_coverage, pair[0], pair[1], width);
                }
            }
            for (x, value) in row_coverage.iter().enumerate() {
                let coverage = (value * sample_scale).clamp(0.0, 1.0);
                if coverage > 0.0 {
                    buffer[row_start + x] = (coverage * 255.0).round() as u8;
                }
            }
        } else {
            let sample_y = y as f32 + 0.5;
            collect_crossings(points, sample_y, &mut crossings);
            for pair in crossings.chunks_exact(2) {
                let start = pair[0].max(0.0);
                let end = pair[1].min(width as f32);
                if end <= start {
                    continue;
                }
                let left = ((start - 0.5).ceil() as i64).max(0);
                let right = ((end - 0.5).ceil() as i64).min(width as i64);
                for x in left..right {
                    let px = x as f32 + 0.5;
                    if px >= start && px < end {
                        buffer[row_start + x as usize] = 255;
                    }
                }
            }
        }
    }
    grid_from_buffer(width, height, &buffer)
}

/// Intersections d'un balayage horizontal avec les arêtes du polygone (pair-impair).
fn collect_crossings(points: &[(f32, f32)], sample_y: f32, crossings: &mut Vec<f32>) {
    crossings.clear();
    let count = points.len();
    for index in 0..count {
        let (x0, y0) = points[index];
        let (x1, y1) = points[(index + 1) % count];
        if (y0 > sample_y) != (y1 > sample_y) {
            let denominator = y1 - y0;
            let x = x0 + (sample_y - y0) * (x1 - x0) / denominator;
            if x.is_finite() {
                crossings.push(x);
            }
        }
    }
    crossings.sort_unstable_by(|left, right| {
        left.partial_cmp(right).unwrap_or(std::cmp::Ordering::Equal)
    });
}

/// Ajoute le recouvrement horizontal d'un intervalle `[start, end]` aux pixels.
fn add_span_coverage(coverage: &mut [f32], start: f32, end: f32, width: u32) {
    if end <= start {
        return;
    }
    let width_f = width as f32;
    let start = start.max(0.0);
    let end = end.min(width_f);
    if end <= start {
        return;
    }
    let first = start.floor() as i64;
    let last = end.ceil() as i64;
    for x in first.max(0)..last.min(width as i64) {
        let pixel_start = x as f32;
        let pixel_end = pixel_start + 1.0;
        let overlap = end.min(pixel_end) - start.max(pixel_start);
        if overlap > 0.0 {
            coverage[x as usize] += overlap;
        }
    }
}

/// Distance colorimétrique normalisée en pourcentage (`0..=100`).
///
/// Formule : `100 × sqrt((dr² + dg² + db² + da²)) / (255 × 2)`, où les écarts
/// sont pris canal par canal entre deux [`Rgba8`]. Une couleur identique vaut
/// `0`, le noir opaque et le blanc opaque sont distants de
/// `100 × sqrt(3) / 2 ≈ 86,6`.
pub fn color_distance_percent(a: Rgba8, b: Rgba8) -> f32 {
    let dr = a.r as f32 - b.r as f32;
    let dg = a.g as f32 - b.g as f32;
    let db = a.b as f32 - b.b as f32;
    let da = a.a as f32 - b.a as f32;
    let squared = dr * dr + dg * dg + db * db + da * da;
    squared.sqrt() * (100.0 / 510.0)
}

/// Borne une valeur en pourcentage dans `[0, 100]` (non finie => `0`).
fn clamp_percent(value: f32) -> f32 {
    if value.is_finite() {
        value.clamp(0.0, 100.0)
    } else {
        0.0
    }
}

/// Baguette magique : sélectionne les pixels proches de la couleur du germe.
///
/// Le canevas fait `width × height` ; les couleurs sont lues dans `source`
/// (transparent hors de la grille source). La distance est la distance
/// euclidienne RGBA normalisée décrite par [`color_distance_percent`] ; un
/// pixel est retenu si sa distance au germe est inférieure ou égale à
/// `tolerance` (pourcentage borné dans `[0, 100]`). Si `contiguous` est vrai,
/// le remplissage est un flood-fill 4-connexe depuis `seed` ; sinon tous les
/// pixels du canevas sous le seuil sont retenus. Un germe hors canevas donne
/// une sélection vide. Les pixels retenus valent `255`, les autres `0`.
pub fn from_magic_wand(
    source: &TileGrid,
    width: u32,
    height: u32,
    seed: (i32, i32),
    tolerance: f32,
    contiguous: bool,
) -> TileGrid {
    if width == 0 || height == 0 {
        return TileGrid::new(width, height);
    }
    let tolerance = clamp_percent(tolerance);
    let seed_in_bounds =
        seed.0 >= 0 && seed.1 >= 0 && (seed.0 as u32) < width && (seed.1 as u32) < height;
    if contiguous && !seed_in_bounds {
        return TileGrid::new(width, height);
    }
    let seed_color = source.get(seed.0, seed.1);
    let matches =
        |color: Rgba8| -> bool { color_distance_percent(color, seed_color) <= tolerance + 1e-6 };

    if !contiguous {
        return TileGrid::from_fn(width, height, |x, y| {
            let color = source.get(x as i32, y as i32);
            coverage_pixel(if matches(color) { 255 } else { 0 })
        });
    }

    let Some(total) = (width as usize).checked_mul(height as usize) else {
        return TileGrid::new(width, height);
    };
    let w = width as usize;
    let h = height as usize;
    let mut selected = vec![0u8; total];
    let mut visited = vec![false; total];
    let mut queue: VecDeque<(i32, i32)> = VecDeque::new();
    queue.push_back(seed);
    while let Some((x, y)) = queue.pop_front() {
        if x < 0 || y < 0 || x >= width as i32 || y >= height as i32 {
            continue;
        }
        let index = y as usize * w + x as usize;
        if visited[index] {
            continue;
        }
        visited[index] = true;
        if !matches(source.get(x, y)) {
            continue;
        }
        selected[index] = 255;
        queue.push_back((x + 1, y));
        queue.push_back((x - 1, y));
        queue.push_back((x, y + 1));
        queue.push_back((x, y - 1));
    }
    if selected.len() != w * h {
        return TileGrid::new(width, height);
    }
    grid_from_buffer(width, height, &selected)
}

/// Sélection par plage de couleurs globale autour de `target`.
///
/// La distance utilise la même formule normalisée que [`from_magic_wand`]
/// (`0..=100`). `range` et `smoothness` sont bornés dans `[0, 100]`. Un pixel
/// dont la distance est `<= range` vaut `255` ; au-delà, la couverture décroît
/// linéairement sur la largeur `smoothness` (`255 × (1 − (d − range) /
/// smoothness)`) puis vaut `0`. Si `smoothness` est nul, le seuil est dur.
pub fn from_color_range(
    width: u32,
    height: u32,
    source: &TileGrid,
    target: Rgba8,
    range: f32,
    smoothness: f32,
) -> TileGrid {
    if width == 0 || height == 0 {
        return TileGrid::new(width, height);
    }
    let range = clamp_percent(range);
    let smoothness = clamp_percent(smoothness);
    TileGrid::from_fn(width, height, |x, y| {
        let color = source.get(x as i32, y as i32);
        let distance = color_distance_percent(color, target);
        let value = if distance <= range {
            255
        } else if smoothness <= 0.0 {
            0
        } else {
            let t = (1.0 - (distance - range) / smoothness).clamp(0.0, 1.0);
            (t * 255.0).round() as u8
        };
        coverage_pixel(value)
    })
}

/// Combine une forme avec une sélection existante selon `mode`.
///
/// La grille résultat a les dimensions de `shape`. `Replace` clone `shape` ;
/// `Add` prend le maximum ; `Subtract` calcule `base × (1 − shape / 255)`
/// arrondi ; `Intersect` prend le minimum. Sans `base`, `Replace` et `Add`
/// donnent `shape`, tandis que `Subtract` et `Intersect` donnent une
/// sélection vide. Une base de dimensions différentes est lue bornée (hors
/// bornes = couverture nulle).
pub fn combine(base: Option<&TileGrid>, shape: &TileGrid, mode: SelectionMode) -> TileGrid {
    if matches!(mode, SelectionMode::Replace) {
        return shape.clone();
    }
    if base.is_none() {
        if matches!(mode, SelectionMode::Add) {
            return shape.clone();
        }
        return TileGrid::new(shape.width(), shape.height());
    }
    let base = base.expect("base vérifiée non nulle");
    TileGrid::from_fn(shape.width(), shape.height(), |x, y| {
        let x = x as i32;
        let y = y as i32;
        let source = get_coverage(shape, x, y) as f32;
        let backdrop = get_coverage(base, x, y) as f32;
        let value = match mode {
            SelectionMode::Replace => source,
            SelectionMode::Add => source.max(backdrop),
            SelectionMode::Subtract => (backdrop * (1.0 - source / 255.0)).round(),
            SelectionMode::Intersect => source.min(backdrop),
        };
        coverage_pixel(value.clamp(0.0, 255.0) as u8)
    })
}

/// Contours fermés de la sélection, en coordonnées document.
///
/// Trace les frontières entre les pixels couverts (seuil `>= 128`) et les
/// pixels non couverts, en suivant les arêtes de la grille de pixels. Chaque
/// contour est simplifié des points colinéaires intermédiaires : un rectangle
/// produit exactement quatre sommets, une union de rectangles suit la forme
/// réelle de l'union (et non sa boîte englobante), les trous sont des contours
/// distincts. Les contours sont ordonnés de façon déterministe et ne
/// contiennent pas de point de fermeture dupliqué.
pub fn outline(mask: &TileGrid) -> Vec<Vec<Vec2>> {
    let summary = summary(mask);
    if summary.bounds.is_empty() {
        return Vec::new();
    }
    outline_in_bounds(mask, summary.bounds)
}

/// Variante de [`outline`] limitée à une boîte déjà connue (par exemple celle
/// du résumé), pour éviter un second balayage complet du canevas.
pub fn outline_in_bounds(mask: &TileGrid, bounds: Rect) -> Vec<Vec<Vec2>> {
    let clipped = bounds.clip(mask.width(), mask.height());
    if clipped.is_empty() {
        return Vec::new();
    }
    let x0 = clipped.x;
    let y0 = clipped.y;
    let w = clipped.width as usize;
    let h = clipped.height as usize;
    let mut inside = vec![false; w * h];
    for j in 0..h {
        for i in 0..w {
            inside[j * w + i] = mask.get(x0 + i as i32, y0 + j as i32).r >= 128;
        }
    }
    let at = |i: isize, j: isize| -> bool {
        if i < 0 || j < 0 || i >= w as isize || j >= h as isize {
            return false;
        }
        inside[j as usize * w + i as usize]
    };
    let mut edges: BTreeMap<(i32, i32), Vec<(i32, i32)>> = BTreeMap::new();
    let mut add_edge = |from: (i32, i32), to: (i32, i32)| {
        edges.entry(from).or_default().push(to);
    };
    for j in 0..h {
        for i in 0..w {
            if !inside[j * w + i] {
                continue;
            }
            let x = x0 + i as i32;
            let y = y0 + j as i32;
            let ii = i as isize;
            let jj = j as isize;
            if !at(ii, jj - 1) {
                add_edge((x, y), (x + 1, y));
            }
            if !at(ii + 1, jj) {
                add_edge((x + 1, y), (x + 1, y + 1));
            }
            if !at(ii, jj + 1) {
                add_edge((x + 1, y + 1), (x, y + 1));
            }
            if !at(ii - 1, jj) {
                add_edge((x, y + 1), (x, y));
            }
        }
    }

    let mut contours = Vec::new();
    while !edges.is_empty() {
        let start = *edges.keys().next().expect("carte non vide");
        let mut current = edges
            .get_mut(&start)
            .and_then(|ends| ends.pop())
            .expect("arête sortante");
        if edges.get(&start).is_some_and(Vec::is_empty) {
            edges.remove(&start);
        }
        let mut loop_points = vec![start];
        let limit = w.saturating_mul(h).saturating_mul(4).saturating_add(16);
        let mut guard = 0usize;
        while current != start && guard < limit {
            guard += 1;
            loop_points.push(current);
            let Some(ends) = edges.get_mut(&current) else {
                break;
            };
            let next = ends.pop().expect("arête sortante");
            if ends.is_empty() {
                edges.remove(&current);
            }
            current = next;
        }
        if loop_points.len() < 3 {
            continue;
        }
        // Supprime les sommets intermédiaires alignés (arêtes de pixels
        // successives dans la même direction).
        let n = loop_points.len();
        let mut simplified = Vec::with_capacity(n);
        for i in 0..n {
            let prev = loop_points[(i + n - 1) % n];
            let point = loop_points[i];
            let next = loop_points[(i + 1) % n];
            let cross = i64::from(point.0 - prev.0) * i64::from(next.1 - point.1)
                - i64::from(point.1 - prev.1) * i64::from(next.0 - point.0);
            if cross != 0 {
                simplified.push(point);
            }
        }
        if simplified.len() >= 3 {
            contours.push(
                simplified
                    .into_iter()
                    .map(|(x, y)| Vec2::new(x as f32, y as f32))
                    .collect(),
            );
        }
    }
    contours
}

/// Inverse une sélection sur tout le canevas de `mask`.
///
/// Chaque pixel du canevas reçoit `255 − couverture` ; les régions
/// transparentes (y compris les tuiles absentes) deviennent donc `255`. Un
/// masque entièrement sélectionné donne une grille vide.
pub fn invert(mask: &TileGrid) -> TileGrid {
    TileGrid::from_fn(mask.width(), mask.height(), |x, y| {
        let value = 255 - get_coverage(mask, x as i32, y as i32);
        coverage_pixel(value)
    })
}

/// Flou gaussien séparable du masque (adoucissement des contours).
///
/// `sigma = radius / 2` ; le noyau gaussien est tronqué à `3 · sigma` pixels
/// (au moins `1`, au plus la plus grande dimension du canevas) et normalisé.
/// Les valeurs hors canevas valent `0` (pas de débordement ni de
/// renormalisation aux bords, donc les bords s'estompent). `radius <= 0` ou
/// non fini renvoie une copie de `mask`. Les passes horizontale puis
/// verticale sont déterministes et travaillent en `f64`.
pub fn feather(mask: &TileGrid, radius: f32) -> TileGrid {
    if !radius.is_finite() || radius <= 0.0 {
        return mask.clone();
    }
    let width = mask.width();
    let height = mask.height();
    if width == 0 || height == 0 {
        return TileGrid::new(width, height);
    }
    let w = width as usize;
    let h = height as usize;
    let sigma = (radius * 0.5) as f64;
    let cap = width.max(height) as i64;
    let kernel_radius = (((sigma * 3.0).ceil() as i64).max(1)).min(cap) as usize;
    let mut weights = Vec::with_capacity(kernel_radius * 2 + 1);
    let mut weight_sum = 0.0f64;
    for offset in -(kernel_radius as i64)..=(kernel_radius as i64) {
        let distance = offset as f64;
        let weight = if sigma <= 0.0 {
            if offset == 0 {
                1.0
            } else {
                0.0
            }
        } else {
            (-(distance * distance) / (2.0 * sigma * sigma)).exp()
        };
        weights.push(weight);
        weight_sum += weight;
    }
    if weight_sum > 0.0 {
        for weight in &mut weights {
            *weight /= weight_sum;
        }
    }

    let source = coverage_buffer(mask);
    let mut source_f = vec![0.0f64; w * h];
    for (slot, value) in source_f.iter_mut().zip(source.iter()) {
        *slot = *value as f64;
    }
    let mut horizontal = vec![0.0f64; w * h];
    for y in 0..h {
        for x in 0..w {
            let mut sum = 0.0f64;
            for (index, weight) in weights.iter().enumerate() {
                let sx = x as isize + index as isize - kernel_radius as isize;
                if sx >= 0 && (sx as usize) < w {
                    sum += source_f[y * w + sx as usize] * weight;
                }
            }
            horizontal[y * w + x] = sum;
        }
    }
    let mut output = vec![0u8; w * h];
    for y in 0..h {
        for x in 0..w {
            let mut sum = 0.0f64;
            for (index, weight) in weights.iter().enumerate() {
                let sy = y as isize + index as isize - kernel_radius as isize;
                if sy >= 0 && (sy as usize) < h {
                    sum += horizontal[sy as usize * w + x] * weight;
                }
            }
            output[y * w + x] = sum.round().clamp(0.0, 255.0) as u8;
        }
    }
    grid_from_buffer(width, height, &output)
}

/// Offsets entiers du disque euclidien de rayon `radius` (`dx² + dy² <= r²`).
fn disk_offsets(radius: i32) -> Vec<(i32, i32)> {
    let r = radius.max(0) as i64;
    let limit = r * r;
    let mut offsets = Vec::new();
    for dy in -r..=r {
        for dx in -r..=r {
            if dx * dx + dy * dy <= limit {
                offsets.push((dx as i32, dy as i32));
            }
        }
    }
    offsets
}

/// Vrai si le rayon couvre le canevas entier depuis n'importe quel pixel.
fn radius_covers_canvas(width: u32, height: u32, radius: i32) -> bool {
    let dx = width.saturating_sub(1) as f64;
    let dy = height.saturating_sub(1) as f64;
    radius as f64 >= (dx * dx + dy * dy).sqrt()
}

/// Dilate le masque de `radius` pixels selon un disque euclidien.
///
/// Chaque pixel reçoit le maximum de couverture dans le disque centré sur lui
/// (rayon entier, `dx² + dy² <= radius²`). Sur un masque binaire, le résultat
/// reste binaire (`0`/`255`) ; sur un masque doux, la couverture maximale se
/// propage dans le disque. Les voisins hors canevas sont neutres (`0`) et
/// aucune écriture ne déborde de la grille. `radius <= 0` renvoie une copie.
pub fn grow(mask: &TileGrid, radius: i32) -> TileGrid {
    if radius <= 0 {
        return mask.clone();
    }
    let width = mask.width();
    let height = mask.height();
    if width == 0 || height == 0 {
        return mask.clone();
    }
    let source = coverage_buffer(mask);
    let w = width as usize;
    let h = height as usize;
    let mut output = vec![0u8; w * h];
    if radius_covers_canvas(width, height, radius) {
        let best = source.iter().copied().max().unwrap_or(0);
        output.fill(best);
        return grid_from_buffer(width, height, &output);
    }
    let offsets = disk_offsets(radius);
    for y in 0..h {
        for x in 0..w {
            let mut best = 0u8;
            for &(dx, dy) in &offsets {
                let nx = x as i32 + dx;
                let ny = y as i32 + dy;
                if nx < 0 || ny < 0 || nx >= width as i32 || ny >= height as i32 {
                    continue;
                }
                let value = source[ny as usize * w + nx as usize];
                if value > best {
                    best = value;
                    if best == 255 {
                        break;
                    }
                }
            }
            output[y * w + x] = best;
        }
    }
    grid_from_buffer(width, height, &output)
}

/// Érode le masque de `radius` pixels selon un disque euclidien.
///
/// Chaque pixel reçoit le minimum de couverture dans le disque centré sur lui
/// (sur un masque doux, propage donc le minimum), dual de [`grow`]. Les
/// voisins hors canevas sont neutres (`255`) : une sélection pleine restant
/// pleine après érosion, `shrink(grow(m))` retrouve les formes convexes
/// simples sans perte aux bords du canevas. Aucune écriture ne déborde de la
/// grille. `radius <= 0` renvoie une copie.
pub fn shrink(mask: &TileGrid, radius: i32) -> TileGrid {
    if radius <= 0 {
        return mask.clone();
    }
    let width = mask.width();
    let height = mask.height();
    if width == 0 || height == 0 {
        return mask.clone();
    }
    let source = coverage_buffer(mask);
    let w = width as usize;
    let h = height as usize;
    let mut output = vec![0u8; w * h];
    if radius_covers_canvas(width, height, radius) {
        let worst = source.iter().copied().min().unwrap_or(0);
        output.fill(worst);
        return grid_from_buffer(width, height, &output);
    }
    let offsets = disk_offsets(radius);
    for y in 0..h {
        for x in 0..w {
            let mut best = 255u8;
            for &(dx, dy) in &offsets {
                let nx = x as i32 + dx;
                let ny = y as i32 + dy;
                if nx < 0 || ny < 0 || nx >= width as i32 || ny >= height as i32 {
                    continue;
                }
                let value = source[ny as usize * w + nx as usize];
                if value < best {
                    best = value;
                    if best == 0 {
                        break;
                    }
                }
            }
            output[y * w + x] = best;
        }
    }
    grid_from_buffer(width, height, &output)
}

/// Plus petit rectangle englobant les pixels de couverture non nulle.
///
/// Renvoie `None` si aucune couverture n'est positive, sinon un rectangle
/// entier `(x, y, width, height)` inclus dans le canevas.
pub fn bounds(mask: &TileGrid) -> Option<Rect> {
    let width = mask.width();
    let height = mask.height();
    if width == 0 || height == 0 {
        return None;
    }
    let buffer = coverage_buffer(mask);
    let w = width as usize;
    let mut min_x = u32::MAX;
    let mut min_y = u32::MAX;
    let mut max_x = 0u32;
    let mut max_y = 0u32;
    let mut found = false;
    for y in 0..height {
        let row = &buffer[y as usize * w..(y as usize + 1) * w];
        for (x, &value) in row.iter().enumerate() {
            if value > 0 {
                let x = x as u32;
                found = true;
                min_x = min_x.min(x);
                min_y = min_y.min(y);
                max_x = max_x.max(x);
                max_y = max_y.max(y);
            }
        }
    }
    if !found {
        None
    } else {
        Some(Rect::new(
            min_x as i32,
            min_y as i32,
            (max_x - min_x + 1) as i32,
            (max_y - min_y + 1) as i32,
        ))
    }
}

/// Résumé statistique du masque (bornes, pixels non nuls, couverture totale).
pub fn summary(mask: &TileGrid) -> SelectionSummary {
    let width = mask.width();
    let height = mask.height();
    if width == 0 || height == 0 {
        return SelectionSummary {
            bounds: Rect::empty(),
            non_zero: 0,
            covered: 0.0,
        };
    }
    let buffer = coverage_buffer(mask);
    let w = width as usize;
    let mut min_x = u32::MAX;
    let mut min_y = u32::MAX;
    let mut max_x = 0u32;
    let mut max_y = 0u32;
    let mut found = false;
    let mut non_zero = 0u64;
    let mut coverage_sum = 0u64;
    for y in 0..height {
        let row = &buffer[y as usize * w..(y as usize + 1) * w];
        for (x, &value) in row.iter().enumerate() {
            if value > 0 {
                let x = x as u32;
                found = true;
                non_zero += 1;
                coverage_sum += value as u64;
                min_x = min_x.min(x);
                min_y = min_y.min(y);
                max_x = max_x.max(x);
                max_y = max_y.max(y);
            }
        }
    }
    let bounds = if found {
        Rect::new(
            min_x as i32,
            min_y as i32,
            (max_x - min_x + 1) as i32,
            (max_y - min_y + 1) as i32,
        )
    } else {
        Rect::empty()
    };
    let area = width as f64 * height as f64;
    let covered = if area > 0.0 {
        (coverage_sum as f64 / 255.0 / area).clamp(0.0, 1.0)
    } else {
        0.0
    };
    SelectionSummary {
        bounds,
        non_zero,
        covered,
    }
}

/// Lit la couverture d'un pixel ; hors bornes, vaut `0`.
pub fn coverage(mask: &TileGrid, x: i32, y: i32) -> u8 {
    get_coverage(mask, x, y)
}

/// Vrai si aucune couverture n'est positive dans le masque.
pub fn is_empty(mask: &TileGrid) -> bool {
    let width = mask.width();
    let height = mask.height();
    if width == 0 || height == 0 {
        return true;
    }
    let document = Rect::from_size(width, height);
    for (id, tile) in mask.iter_tiles() {
        let tile_rect = id.rect();
        let area = tile_rect.intersection(&document);
        if area.is_empty() {
            continue;
        }
        for y in area.y..area.bottom() {
            let local_y = (y - tile_rect.y) as u32;
            for x in area.x..area.right() {
                let local_x = (x - tile_rect.x) as u32;
                if tile.get(local_x, local_y).r > 0 {
                    return false;
                }
            }
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::color::Rgba8;

    fn rect_mask(width: u32, height: u32, rect: Rect) -> TileGrid {
        from_rect(width, height, rect, false)
    }

    fn count_non_zero(mask: &TileGrid) -> u64 {
        summary(mask).non_zero
    }

    #[test]
    fn modes_de_selection_depuis_le_catalogue() {
        assert_eq!(SelectionMode::parse("Nouveau"), SelectionMode::Replace);
        assert_eq!(SelectionMode::parse("nouveau"), SelectionMode::Replace);
        assert_eq!(SelectionMode::parse("Ajouter"), SelectionMode::Add);
        assert_eq!(SelectionMode::parse("AJOUTER"), SelectionMode::Add);
        assert_eq!(SelectionMode::parse("Soustraire"), SelectionMode::Subtract);
        assert_eq!(SelectionMode::parse("soustraire"), SelectionMode::Subtract);
        assert_eq!(
            SelectionMode::parse("Intersection"),
            SelectionMode::Intersect
        );
        assert_eq!(
            SelectionMode::parse("INTERSECTION"),
            SelectionMode::Intersect
        );
        assert_eq!(SelectionMode::parse("inconnu"), SelectionMode::Replace);
        assert_eq!(SelectionMode::parse(""), SelectionMode::Replace);
    }

    #[test]
    fn rectangle_exact_et_rognage() {
        let mask = rect_mask(16, 12, Rect::new(2, 3, 5, 4));
        assert_eq!((mask.width(), mask.height()), (16, 12));
        for y in 0..12 {
            for x in 0..16 {
                let expected = if (2..7).contains(&x) && (3..7).contains(&y) {
                    255
                } else {
                    0
                };
                assert_eq!(coverage(&mask, x, y), expected, "pixel ({x},{y})");
            }
        }
        let pixel = mask.get(2, 3);
        assert_eq!(pixel, Rgba8::new(255, 255, 255, 255));
        assert_eq!(mask.get(1, 3).a, 0);
        // Rognage à gauche et en haut.
        let clipped = rect_mask(10, 10, Rect::new(-3, -2, 6, 5));
        assert_eq!(summary(&clipped).non_zero, 9);
        assert_eq!(bounds(&clipped), Some(Rect::new(0, 0, 3, 3)));
        // Rognage à droite et en bas ; rectangle hors canevas => vide.
        let clipped2 = rect_mask(10, 10, Rect::new(8, 7, 10, 10));
        assert_eq!(bounds(&clipped2), Some(Rect::new(8, 7, 2, 3)));
        assert!(is_empty(&rect_mask(10, 10, Rect::new(20, 20, 5, 5))));
        // L'anticrénelage n'a aucun effet sur un rectangle aligné.
        assert_eq!(
            from_rect(16, 12, Rect::new(2, 3, 5, 4), true),
            from_rect(16, 12, Rect::new(2, 3, 5, 4), false)
        );
    }

    #[test]
    fn ellipse_centre_bords_symetrie_et_anticrenelage() {
        let hard = from_ellipse(20, 20, Rect::new(0, 0, 20, 20), false);
        assert_eq!(coverage(&hard, 10, 10), 255);
        assert_eq!(coverage(&hard, 0, 0), 0);
        assert_eq!(coverage(&hard, 19, 19), 0);
        // Le centre vertical supérieur appartient à l'ellipse (demi-axe 10).
        assert_eq!(coverage(&hard, 10, 0), 255);
        for y in 0..20 {
            for x in 0..20 {
                let value = coverage(&hard, x, y);
                assert!(value == 0 || value == 255);
                assert_eq!(value, coverage(&hard, 19 - x, y), "symétrie x ({x},{y})");
                assert_eq!(value, coverage(&hard, x, 19 - y), "symétrie y ({x},{y})");
            }
        }
        // Ellipse non carrée : plus large que haute.
        let wide = from_ellipse(32, 16, Rect::new(0, 0, 32, 16), false);
        assert_eq!(coverage(&wide, 16, 8), 255);
        // Le milieu des lignes centrales touche presque les bords gauche/droit.
        assert_eq!(coverage(&wide, 0, 8), 255);
        assert_eq!(coverage(&wide, 0, 0), 0);
        assert_eq!(coverage(&wide, 15, 0), 255);
        assert_eq!(coverage(&wide, 15, 15), 255);
        assert_eq!(coverage(&wide, 0, 15), 0);
        assert!(
            count_non_zero(&wide)
                > count_non_zero(&from_ellipse(16, 16, Rect::new(0, 0, 16, 16), false))
        );

        let smooth = from_ellipse(20, 20, Rect::new(0, 0, 20, 20), true);
        assert_eq!(coverage(&smooth, 10, 10), 255);
        assert_eq!(coverage(&smooth, 0, 0), 0);
        let mut has_partial = false;
        for y in 0..20 {
            for x in 0..20 {
                let value = coverage(&smooth, x, y);
                if value > 0 && value < 255 {
                    has_partial = true;
                }
                assert_eq!(value, coverage(&smooth, 19 - x, y));
                assert_eq!(value, coverage(&smooth, x, 19 - y));
            }
        }
        assert!(has_partial, "les bords doivent être anticrénelés");
        // Un rectangle de taille nulle ou décalé reste vide/rogné.
        assert!(is_empty(&from_ellipse(10, 10, Rect::new(0, 0, 0, 0), true)));
        let offset = from_ellipse(20, 20, Rect::new(5, 5, 10, 10), false);
        assert_eq!(coverage(&offset, 10, 10), 255);
        assert_eq!(coverage(&offset, 5, 5), 0);
        assert_eq!(
            count_non_zero(&offset),
            count_non_zero(&from_ellipse(10, 10, Rect::new(0, 0, 10, 10), false))
        );
    }

    #[test]
    fn polygone_triangle_et_bords() {
        let points = [(2.0, 2.0), (14.0, 2.0), (2.0, 14.0)];
        let hard = from_polygon(16, 16, &points, false);
        assert_eq!(coverage(&hard, 4, 4), 255);
        assert_eq!(coverage(&hard, 3, 3), 255);
        assert_eq!(coverage(&hard, 12, 12), 0);
        assert_eq!(coverage(&hard, 1, 1), 0);
        assert_eq!(coverage(&hard, 14, 2), 0);
        for y in 0..16 {
            for x in 0..16 {
                let value = coverage(&hard, x, y);
                assert!(value == 0 || value == 255);
            }
        }
        // Un triangle rectangle occupe environ la moitié du carré 12×12.
        let nonzero = summary(&hard).non_zero as f64;
        assert!((60.0..=85.0).contains(&nonzero), "aire={nonzero}");

        let smooth = from_polygon(16, 16, &points, true);
        assert_eq!(coverage(&smooth, 5, 5), 255);
        assert_eq!(coverage(&smooth, 12, 12), 0);
        let mut has_partial = false;
        for y in 0..16 {
            for x in 0..16 {
                let value = coverage(&smooth, x, y);
                if value > 0 && value < 255 {
                    has_partial = true;
                }
            }
        }
        assert!(has_partial, "l'hypoténuse doit être anticrénelée");
        // Le centre de gravité est dans les deux versions.
        assert_eq!(coverage(&smooth, 5, 5), 255);
        // Moins de trois points ou coordonnées non finies => vide.
        assert!(is_empty(&from_polygon(16, 16, &[], true)));
        assert!(is_empty(&from_polygon(
            16,
            16,
            &[(0.0, 0.0), (4.0, 4.0)],
            true
        )));
        assert!(is_empty(&from_polygon(
            16,
            16,
            &[(0.0, 0.0), (f32::NAN, 2.0), (2.0, 2.0)],
            true
        )));
        // Coordonnées très hors bornes : rognage sans panique.
        let huge = from_polygon(
            8,
            8,
            &[
                (-1000.0, -1000.0),
                (1000.0, -1000.0),
                (1000.0, 1000.0),
                (-1000.0, 1000.0),
            ],
            false,
        );
        assert_eq!(summary(&huge).non_zero, 64);
    }

    #[test]
    fn lasso_lissage_et_determinisme() {
        let square = [(4.0, 4.0), (28.0, 4.0), (28.0, 28.0), (4.0, 28.0)];
        let raw = from_lasso(32, 32, &square, 0.0, false);
        let polygon = from_polygon(32, 32, &square, false);
        assert_eq!(raw, polygon);
        assert_eq!(coverage(&raw, 4, 4), 255);
        assert_eq!(coverage(&raw, 27, 27), 255);
        assert_eq!(coverage(&raw, 3, 3), 0);

        let smoothed = from_lasso(32, 32, &square, 6.0, true);
        let smoothed_again = from_lasso(32, 32, &square, 6.0, true);
        assert_eq!(smoothed, smoothed_again, "déterminisme du lissage");
        assert_ne!(smoothed, from_lasso(32, 32, &square, 0.0, true));
        // Les coins coupés sont adoucis : le coin du carré brut n'est plus plein.
        let raw_aa = from_lasso(32, 32, &square, 0.0, true);
        assert!(coverage(&smoothed, 4, 4) < coverage(&raw_aa, 4, 4));
        // Le centre reste sélectionné.
        assert_eq!(coverage(&smoothed, 16, 16), 255);
        // Le lissage est borné : 50 équivaut à 10.
        assert_eq!(
            from_lasso(32, 32, &square, 50.0, true),
            from_lasso(32, 32, &square, 10.0, true)
        );
        // Points vides ou trop peu nombreux => vide.
        assert!(is_empty(&from_lasso(16, 16, &[], 4.0, true)));
        assert!(is_empty(&from_lasso(
            16,
            16,
            &[(1.0, 1.0), (8.0, 8.0)],
            4.0,
            true
        )));
        // Un lasso hors canevas est rogné.
        let outside = from_lasso(
            8,
            8,
            &[(-10.0, -10.0), (20.0, -10.0), (20.0, 20.0), (-10.0, 20.0)],
            2.0,
            false,
        );
        assert!(!is_empty(&outside));
    }

    #[test]
    fn baguette_magique_contigue_globale_et_tolerance() {
        let mut source = TileGrid::new(8, 4);
        for y in 0..4 {
            for x in 0..8 {
                let color = if x < 4 {
                    Rgba8::rgb(255, 0, 0)
                } else {
                    Rgba8::rgb(0, 0, 255)
                };
                source.set(x, y, color);
            }
        }
        // Pixel rouge isolé dans la zone bleue (non connecté au germe).
        source.set(7, 3, Rgba8::rgb(255, 0, 0));

        let contiguous = from_magic_wand(&source, 8, 4, (0, 0), 0.0, true);
        assert_eq!(summary(&contiguous).non_zero, 16);
        for y in 0..4 {
            for x in 0..8 {
                let expected = if x < 4 { 255 } else { 0 };
                assert_eq!(coverage(&contiguous, x, y), expected);
            }
        }
        // Non contigu : inclut aussi le pixel isolé.
        let global = from_magic_wand(&source, 8, 4, (0, 0), 0.0, false);
        assert_eq!(summary(&global).non_zero, 17);
        assert_eq!(coverage(&global, 7, 3), 255);
        // Tolérance 100 : tout le canevas, même en contigu depuis le rouge.
        let all = from_magic_wand(&source, 8, 4, (0, 0), 100.0, true);
        assert_eq!(summary(&all).non_zero, 32);
        // Germe hors bornes => vide.
        assert!(is_empty(&from_magic_wand(
            &source,
            8,
            4,
            (-1, 0),
            100.0,
            true
        )));
        assert!(is_empty(&from_magic_wand(
            &source,
            8,
            4,
            (8, 0),
            100.0,
            true
        )));
        // Source plus petite que le canevas : le reste est transparent.
        let mut small = TileGrid::new(4, 2);
        for y in 0..2 {
            for x in 0..4 {
                small.set(x, y, Rgba8::rgb(10, 20, 30));
            }
        }
        let limited = from_magic_wand(&small, 8, 4, (0, 0), 0.0, true);
        assert_eq!(summary(&limited).non_zero, 8);
        assert_eq!(coverage(&limited, 4, 0), 0);
        assert_eq!(coverage(&limited, 0, 2), 0);
        // Tolérance intermédiaire : le bleu (distance ~89 %) est exclu à 50 %.
        let partial = from_magic_wand(&source, 8, 4, (0, 0), 50.0, false);
        assert_eq!(coverage(&partial, 0, 0), 255);
        assert_eq!(coverage(&partial, 7, 0), 0);
    }

    #[test]
    fn plage_de_couleurs_et_transition_douce() {
        let target = Rgba8::rgb(128, 128, 128);
        let mut source = TileGrid::new(5, 1);
        let values = [128u8, 130, 140, 200, 255];
        for (x, &value) in values.iter().enumerate() {
            source.set(x as i32, 0, Rgba8::rgb(value, value, value));
        }
        // Plage nulle, sans transition : seul le pixel exact est sélectionné.
        let exact = from_color_range(5, 1, &source, target, 0.0, 0.0);
        assert_eq!(coverage(&exact, 0, 0), 255);
        for x in 1..5 {
            assert_eq!(coverage(&exact, x, 0), 0);
        }
        // Plage nulle avec transition : décroissance douce, non monotone.
        let soft = from_color_range(5, 1, &source, target, 0.0, 20.0);
        assert_eq!(coverage(&soft, 0, 0), 255);
        let mut previous = 255u8;
        let mut has_partial = false;
        for x in 1..5 {
            let value = coverage(&soft, x, 0);
            assert!(value <= previous, "décroissance à x={x}");
            if value > 0 && value < 255 {
                has_partial = true;
            }
            previous = value;
        }
        assert!(has_partial, "zone de transition attendue");
        assert_eq!(coverage(&soft, 4, 0), 0);
        // Plage 100 : tout est retenu, y compris les transparences.
        let all = from_color_range(5, 1, &source, target, 100.0, 5.0);
        assert_eq!(summary(&all).non_zero, 5);
        // Plage intermédiaire : selon le seuil, le gris 140 est inclus ou non.
        let mid = from_color_range(5, 1, &source, target, 10.0, 0.0);
        assert_eq!(coverage(&mid, 1, 0), 255);
        assert_eq!(coverage(&mid, 2, 0), 255);
        let narrow = from_color_range(5, 1, &source, target, 2.0, 0.0);
        assert_eq!(coverage(&narrow, 1, 0), 255);
        assert_eq!(coverage(&narrow, 2, 0), 0);
    }

    #[test]
    fn combinaison_des_modes() {
        let base = rect_mask(10, 10, Rect::new(0, 0, 5, 5));
        let shape = rect_mask(10, 10, Rect::new(3, 3, 5, 5));

        let replaced = combine(Some(&base), &shape, SelectionMode::Replace);
        assert_eq!(replaced, shape);
        assert_eq!(coverage(&replaced, 0, 0), 0);
        assert_eq!(coverage(&replaced, 3, 3), 255);

        let added = combine(Some(&base), &shape, SelectionMode::Add);
        assert_eq!(summary(&added).non_zero, 25 + 25 - 4);
        assert_eq!(coverage(&added, 0, 0), 255);
        assert_eq!(coverage(&added, 7, 7), 255);
        assert_eq!(coverage(&added, 8, 8), 0);

        let subtracted = combine(Some(&base), &shape, SelectionMode::Subtract);
        assert_eq!(coverage(&subtracted, 0, 0), 255);
        assert_eq!(coverage(&subtracted, 2, 2), 255);
        assert_eq!(coverage(&subtracted, 3, 3), 0);
        assert_eq!(coverage(&subtracted, 4, 4), 0);
        assert_eq!(coverage(&subtracted, 7, 7), 0);

        let intersected = combine(Some(&base), &shape, SelectionMode::Intersect);
        assert_eq!(summary(&intersected).non_zero, 4);
        assert_eq!(bounds(&intersected), Some(Rect::new(3, 3, 2, 2)));

        // Combinaison douce : base * (1 - shape/255) arrondi.
        let mut soft_base = TileGrid::new(4, 1);
        let mut soft_shape = TileGrid::new(4, 1);
        soft_base.set(0, 0, Rgba8::new(200, 200, 200, 255));
        soft_shape.set(0, 0, Rgba8::new(100, 100, 100, 255));
        soft_base.set(1, 0, Rgba8::new(255, 255, 255, 255));
        soft_shape.set(1, 0, Rgba8::new(128, 128, 128, 255));
        let soft = combine(Some(&soft_base), &soft_shape, SelectionMode::Subtract);
        assert_eq!(coverage(&soft, 0, 0), 122);
        assert_eq!(coverage(&soft, 1, 0), 127);

        // Sans base : Add/Replace donnent la forme, Subtract/Intersect vides.
        assert_eq!(combine(None, &shape, SelectionMode::Replace), shape);
        assert_eq!(combine(None, &shape, SelectionMode::Add), shape);
        let empty_sub = combine(None, &shape, SelectionMode::Subtract);
        assert_eq!((empty_sub.width(), empty_sub.height()), (10, 10));
        assert!(is_empty(&empty_sub));
        let empty_int = combine(None, &shape, SelectionMode::Intersect);
        assert!(is_empty(&empty_int));

        // Les dimensions du résultat sont celles de la forme.
        let small_shape = rect_mask(3, 4, Rect::new(0, 0, 2, 2));
        let combined = combine(Some(&base), &small_shape, SelectionMode::Add);
        assert_eq!((combined.width(), combined.height()), (3, 4));
    }

    #[test]
    fn inversion_partielle_et_totale() {
        let mask = rect_mask(8, 8, Rect::new(2, 2, 4, 4));
        let inverted = invert(&mask);
        assert_eq!((inverted.width(), inverted.height()), (8, 8));
        assert_eq!(coverage(&inverted, 2, 2), 0);
        assert_eq!(coverage(&inverted, 5, 5), 0);
        assert_eq!(coverage(&inverted, 0, 0), 255);
        assert_eq!(coverage(&inverted, 7, 7), 255);
        assert_eq!(summary(&inverted).non_zero, 64 - 16);
        // Pixel résultant non nul : RGBA cohérent.
        assert_eq!(inverted.get(0, 0), Rgba8::new(255, 255, 255, 255));
        // Double inversion = identité.
        assert_eq!(invert(&inverted), mask);
        // Inversion d'une sélection pleine : grille vide (aucune tuile).
        let full = rect_mask(8, 8, Rect::new(0, 0, 8, 8));
        let empty = invert(&full);
        assert!(is_empty(&empty));
        assert_eq!(summary(&empty).non_zero, 0);
        // Inversion d'une sélection vide : tout est sélectionné.
        let all = invert(&TileGrid::new(4, 4));
        assert_eq!(summary(&all).non_zero, 16);
    }

    #[test]
    fn feather_gaussien_deterministe_et_bords() {
        let full = rect_mask(32, 32, Rect::new(0, 0, 32, 32));
        let feathered = feather(&full, 2.0);
        // Le plein intérieur reste plein.
        assert_eq!(coverage(&feathered, 16, 16), 255);
        // Les bords s'estompent progressivement.
        let edge = coverage(&feathered, 0, 16);
        let corner = coverage(&feathered, 0, 0);
        assert!(edge > 0 && edge < 255, "bord={edge}");
        assert!(corner < edge, "coin={corner}, bord={edge}");
        // Déterminisme.
        assert_eq!(feathered, feather(&full, 2.0));
        // Rayon nul ou négatif : copie exacte.
        assert_eq!(feather(&full, 0.0), full);
        assert_eq!(feather(&full, -3.0), full);
        // Un pixel isolé se diffuse symétriquement sans déborder.
        let mut dot = TileGrid::new(9, 9);
        dot.set(4, 4, Rgba8::new(255, 255, 255, 255));
        let blurred = feather(&dot, 2.0);
        let center = coverage(&blurred, 4, 4);
        let neighbor = coverage(&blurred, 4, 5);
        assert!(center < 255 && center > neighbor && neighbor > 0);
        // Symétrie de la diffusion autour du pixel isolé.
        assert_eq!(neighbor, coverage(&blurred, 4, 3));
        assert_eq!(neighbor, coverage(&blurred, 5, 4));
        assert_eq!(neighbor, coverage(&blurred, 3, 4));
        assert_eq!((blurred.width(), blurred.height()), (9, 9));
        // Les coins éloignés restent nuls.
        assert_eq!(coverage(&blurred, 0, 0), 0);
        // Le flou conserve grossièrement la couverture totale.
        let before = summary(&full).covered;
        let after = summary(&feathered).covered;
        assert!(
            (after - before).abs() < 0.1,
            "avant={before}, après={after}"
        );
    }

    #[test]
    fn grow_et_shrink_disques_et_inverses() {
        let mut dot = TileGrid::new(11, 11);
        dot.set(5, 5, Rgba8::new(255, 255, 255, 255));
        // Rayon 1 : croix de 4 voisins + centre = 5 pixels.
        let grown1 = grow(&dot, 1);
        assert_eq!(summary(&grown1).non_zero, 5);
        assert_eq!(coverage(&grown1, 5, 5), 255);
        assert_eq!(coverage(&grown1, 6, 5), 255);
        assert_eq!(coverage(&grown1, 5, 6), 255);
        assert_eq!(coverage(&grown1, 6, 6), 0);
        // Rayon 2 : 13 points du disque euclidien.
        let grown2 = grow(&dot, 2);
        assert_eq!(summary(&grown2).non_zero, 13);
        assert_eq!(coverage(&grown2, 7, 5), 255);
        assert_eq!(coverage(&grown2, 6, 6), 255);
        assert_eq!(coverage(&grown2, 7, 6), 0);
        // Érosion d'un pixel isolé : vide.
        assert!(is_empty(&shrink(&dot, 1)));
        // Inverse sur un disque : shrink(grow(dot,1),1) == dot.
        assert_eq!(shrink(&grown1, 1), dot);
        assert_eq!(shrink(&grow(&dot, 2), 2), dot);
        // Rayon nul ou négatif : copie.
        assert_eq!(grow(&dot, 0), dot);
        assert_eq!(grow(&dot, -2), dot);
        assert_eq!(shrink(&dot, 0), dot);
        assert_eq!(shrink(&dot, -2), dot);
        // Inverse sur un rectangle intérieur au canevas : l'ouverture
        // (dilatation puis érosion) redonne le rectangle, tandis que la
        // fermeture (érosion puis dilatation) arrondit les coins.
        let rect = rect_mask(32, 32, Rect::new(8, 9, 10, 12));
        assert_eq!(shrink(&grow(&rect, 2), 2), rect);
        let closed = grow(&shrink(&rect, 2), 2);
        assert_eq!(coverage(&closed, 8, 9), 0);
        assert_eq!(coverage(&closed, 12, 14), 255);
        assert_eq!(bounds(&closed), bounds(&rect));
        // Un rectangle touchant le bord ne déborde pas et reste dans le canevas.
        let border = rect_mask(8, 8, Rect::new(0, 0, 8, 8));
        let grown_border = grow(&border, 3);
        assert_eq!((grown_border.width(), grown_border.height()), (8, 8));
        assert_eq!(summary(&grown_border).non_zero, 64);
        assert_eq!(shrink(&border, 1), border);
        // Valeurs binaires préservées.
        for y in 0..11 {
            for x in 0..11 {
                let value = coverage(&grown1, x, y);
                assert!(value == 0 || value == 255);
            }
        }
        // Masque doux : le maximum se propage dans le disque.
        let mut soft = TileGrid::new(7, 7);
        soft.set(3, 3, Rgba8::new(100, 100, 100, 255));
        let soft_grown = grow(&soft, 1);
        assert_eq!(coverage(&soft_grown, 3, 3), 100);
        assert_eq!(coverage(&soft_grown, 4, 3), 100);
        assert_eq!(coverage(&soft_grown, 4, 4), 0);
        // Le minimum est propagé par shrink.
        let mut soft_rect = TileGrid::new(7, 7);
        for y in 1..6 {
            for x in 1..6 {
                soft_rect.set(x, y, Rgba8::new(200, 200, 200, 255));
            }
        }
        soft_rect.set(3, 3, Rgba8::new(50, 50, 50, 255));
        let shrunk = shrink(&soft_rect, 1);
        assert_eq!(coverage(&shrunk, 3, 3), 50);
        assert_eq!(coverage(&shrunk, 2, 3), 50);
        assert_eq!(coverage(&shrunk, 1, 1), 0);
        // Grand rayon : couvre le canevas entier sans boucle démesurée.
        let full = grow(&dot, 1000);
        assert_eq!(summary(&full).non_zero, 121);
    }

    #[test]
    fn bornes_resume_couverture_et_vide() {
        let mask = rect_mask(10, 10, Rect::new(2, 3, 4, 5));
        assert_eq!(bounds(&mask), Some(Rect::new(2, 3, 4, 5)));
        let info = summary(&mask);
        assert_eq!(info.bounds, Rect::new(2, 3, 4, 5));
        assert_eq!(info.non_zero, 20);
        assert!((info.covered - 0.2).abs() < 1e-12);
        assert_eq!(coverage(&mask, 2, 3), 255);
        assert_eq!(coverage(&mask, 5, 7), 255);
        assert_eq!(coverage(&mask, 1, 3), 0);
        assert_eq!(coverage(&mask, 6, 7), 0);
        assert_eq!(coverage(&mask, -1, 0), 0);
        assert_eq!(coverage(&mask, 0, -1), 0);
        assert_eq!(coverage(&mask, 10, 0), 0);
        assert_eq!(coverage(&mask, 0, 10), 0);
        assert!(!is_empty(&mask));

        let empty = TileGrid::new(10, 10);
        assert_eq!(bounds(&empty), None);
        let empty_summary = summary(&empty);
        assert_eq!(empty_summary.bounds, Rect::empty());
        assert_eq!(empty_summary.non_zero, 0);
        assert_eq!(empty_summary.covered, 0.0);
        assert!(is_empty(&empty));

        // Couverture partielle prise en compte dans le résumé.
        let mut soft = TileGrid::new(2, 2);
        soft.set(0, 0, Rgba8::new(128, 128, 128, 255));
        let soft_summary = summary(&soft);
        assert_eq!(soft_summary.bounds, Rect::new(0, 0, 1, 1));
        assert_eq!(soft_summary.non_zero, 1);
        assert!((soft_summary.covered - (128.0 / 255.0 / 4.0)).abs() < 1e-9);

        let full = rect_mask(4, 4, Rect::new(0, 0, 4, 4));
        let full_summary = summary(&full);
        assert_eq!(full_summary.covered, 1.0);
        assert_eq!(full_summary.bounds, Rect::new(0, 0, 4, 4));
    }

    #[test]
    fn cas_degeneres_dimensions_nulles() {
        let zero = TileGrid::new(0, 0);
        for mask in [
            from_rect(0, 0, Rect::new(0, 0, 4, 4), true),
            from_ellipse(0, 0, Rect::new(0, 0, 4, 4), true),
            from_polygon(0, 0, &[(0.0, 0.0), (4.0, 0.0), (4.0, 4.0)], true),
            from_lasso(0, 0, &[(0.0, 0.0), (4.0, 0.0), (4.0, 4.0)], 5.0, true),
            from_magic_wand(&zero, 0, 0, (0, 0), 50.0, true),
            from_color_range(0, 0, &zero, Rgba8::WHITE, 50.0, 10.0),
            invert(&zero),
            feather(&zero, 3.0),
            grow(&zero, 3),
            shrink(&zero, 3),
            combine(None, &zero, SelectionMode::Add),
        ] {
            assert_eq!((mask.width(), mask.height()), (0, 0));
            assert!(is_empty(&mask));
            assert_eq!(bounds(&mask), None);
            assert_eq!(summary(&mask).covered, 0.0);
        }
        // Dimensions nulles sur un seul axe : tout reste vide.
        assert!(is_empty(&from_rect(0, 5, Rect::new(0, 0, 0, 5), false)));
        assert!(is_empty(&from_rect(5, 0, Rect::new(0, 0, 5, 0), false)));
        assert!(is_empty(&from_ellipse(0, 5, Rect::new(0, 0, 4, 4), true)));
        assert!(is_empty(&from_polygon(
            0,
            5,
            &[(0.0, 0.0), (4.0, 0.0), (4.0, 4.0)],
            false
        )));
        // Vérification des utilitaires internes sur une grille minuscule.
        let mut tiny = TileGrid::new(1, 1);
        assert_eq!(get_coverage(&tiny, 0, 0), 0);
        set_coverage(&mut tiny, 0, 0, 77);
        assert_eq!(get_coverage(&tiny, 0, 0), 77);
        set_coverage(&mut tiny, 0, 0, 0);
        assert_eq!(get_coverage(&tiny, 0, 0), 0);
        // Grosse forme sur canevas multi-tuiles : pas de débordement.
        let large = from_ellipse(300, 300, Rect::new(0, 0, 300, 300), true);
        assert_eq!(coverage(&large, 150, 150), 255);
        assert_eq!(coverage(&large, 0, 0), 0);
        assert!((summary(&large).covered - std::f64::consts::PI / 4.0).abs() < 0.05);
    }

    #[test]
    fn contour_rectangle_exact() {
        let mask = rect_mask(10, 10, Rect::new(2, 3, 4, 5));
        let contours = outline(&mask);
        assert_eq!(contours.len(), 1);
        let contour = &contours[0];
        assert_eq!(
            contour,
            &vec![
                Vec2::new(2.0, 3.0),
                Vec2::new(6.0, 3.0),
                Vec2::new(6.0, 8.0),
                Vec2::new(2.0, 8.0),
            ]
        );
    }

    #[test]
    fn contour_union_rectangles_suit_la_forme() {
        // Deux rectangles qui se chevauchent : l'union est en L, pas un simple
        // rectangle englobant.
        let left = rect_mask(12, 12, Rect::new(1, 2, 5, 6));
        let right = rect_mask(12, 12, Rect::new(4, 5, 6, 5));
        let mask = combine(Some(&left), &right, SelectionMode::Add);
        let contours = outline(&mask);
        assert_eq!(contours.len(), 1);
        // Le contour comporte plus de 4 sommets et passe par le coin rentrant.
        assert!(contours[0].len() > 4);
        assert!(contours[0]
            .iter()
            .any(|p| (p.x - 6.0).abs() < 1e-6 && (p.y - 5.0).abs() < 1e-6));
    }

    #[test]
    fn contour_trou_et_vide() {
        let outer = rect_mask(10, 10, Rect::new(1, 1, 8, 8));
        let hole = rect_mask(10, 10, Rect::new(3, 3, 3, 3));
        let mask = combine(Some(&outer), &hole, SelectionMode::Subtract);
        let contours = outline(&mask);
        assert_eq!(contours.len(), 2);
        let empty = TileGrid::new(10, 10);
        assert!(outline(&empty).is_empty());
    }
}
