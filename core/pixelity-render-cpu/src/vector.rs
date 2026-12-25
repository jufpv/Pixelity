//! Rastérisation vectorielle et opérations booléennes (M7).
//!
//! Contrat public consommé par le moteur de rendu et le pont FFI (opérations
//! booléennes entre calques vectoriels).

use i_overlay::core::fill_rule::FillRule as OverlayFillRule;
use i_overlay::core::overlay_rule::OverlayRule;
use i_overlay::float::overlay::FloatOverlay;
use pixelity_core::{
    Affine, BooleanOp, Fill, FillRule, GradientStop, LineCap as VectorLineCap,
    LineJoin as VectorLineJoin, PathNode, PathStroke, Rgba8, Subpath, Tile, TileId, Vec2,
    VectorData, VectorPath, TILE_SIZE,
};
use tiny_skia::{
    Color, FillRule as TinyFillRule, LineCap, LineJoin, LinearGradient, Paint, Path, PathBuilder,
    Pixmap, Point, RadialGradient, SpreadMode, Stroke, StrokeDash, Transform,
};

/// Opération booléenne entre deux tracés (VEC-05), en appliquant la règle de
/// remplissage `NonZero` aux deux opérandes.
///
/// Les Bézier sont aplatis avec une tolérance fixe raisonnable, l'opération
/// est résolue sur les polygones puis reconvertie en tracé.
pub fn boolean_operation(base: &VectorPath, other: &VectorPath, op: BooleanOp) -> VectorPath {
    boolean_operation_with_fill_rules(base, FillRule::NonZero, other, FillRule::NonZero, op)
}

/// Variante de [`boolean_operation`] respectant la règle de remplissage
/// propre à chaque calque. Une règle `EvenOdd` est d'abord normalisée en
/// régions NonZero avant l'opération ; la sortie est toujours réorientée pour
/// une règle NonZero.
pub fn boolean_operation_with_fill_rules(
    base: &VectorPath,
    base_rule: FillRule,
    other: &VectorPath,
    other_rule: FillRule,
    op: BooleanOp,
) -> VectorPath {
    let subject = normalized_contours(flattened_contours(base), base_rule);
    let clip = normalized_contours(flattened_contours(other), other_rule);
    boolean_from_contours(subject, clip, op)
}

/// Fusionne tous les sous-tracés d'un tracé en une géométrie unique, dans une
/// seule passe d'overlay et en respectant la règle de remplissage du calque.
///
/// Contrairement à une union itérative sous-règle `NonZero`, cette fonction
/// applique d'abord la règle `EvenOdd` éventuelle à l'ensemble des contours :
/// les trous et recouvrements sont donc préservés.
pub fn merge_subpaths_with_fill_rule(path: &VectorPath, fill_rule: FillRule) -> VectorPath {
    let contours = normalized_contours(flattened_contours(path), fill_rule);
    if contours.is_empty() {
        return VectorPath::new();
    }
    let empty: Vec<Vec<[f32; 2]>> = Vec::new();
    let mut overlay = FloatOverlay::<[f32; 2]>::from_subj_and_clip(&contours, &empty);
    let shapes = overlay.overlay(OverlayRule::Subject, OverlayFillRule::NonZero);
    let mut merged: Vec<Vec<[f32; 2]>> = Vec::new();
    for shape in shapes {
        for contour in shape {
            let points: Vec<Vec2> = contour
                .into_iter()
                .filter(|point| point[0].is_finite() && point[1].is_finite())
                .map(|point| Vec2::new(point[0], point[1]))
                .collect();
            let simplified = simplify_contour(points);
            if simplified.len() >= 3 {
                merged.push(simplified.iter().map(|point| [point.x, point.y]).collect());
            }
        }
    }
    path_from_contours(&merged)
}

/// Résout une règle de remplissage `EvenOdd` en contours orientés NonZero.
fn normalized_contours(contours: Vec<Vec<[f32; 2]>>, rule: FillRule) -> Vec<Vec<[f32; 2]>> {
    if rule == FillRule::NonZero || contours.is_empty() {
        return contours;
    }
    let empty: Vec<Vec<[f32; 2]>> = Vec::new();
    let mut overlay = FloatOverlay::<[f32; 2]>::from_subj_and_clip(&contours, &empty);
    let shapes = overlay.overlay(OverlayRule::Subject, overlay_fill_rule(rule));
    let mut resolved = Vec::new();
    for shape in shapes {
        for contour in shape {
            let points: Vec<[f32; 2]> = contour
                .into_iter()
                .filter(|point| point[0].is_finite() && point[1].is_finite())
                .collect();
            if points.len() >= 3 {
                resolved.push(points);
            }
        }
    }
    resolved
}

fn overlay_fill_rule(rule: FillRule) -> OverlayFillRule {
    match rule {
        FillRule::NonZero => OverlayFillRule::NonZero,
        FillRule::EvenOdd => OverlayFillRule::EvenOdd,
    }
}

fn boolean_from_contours(
    subject: Vec<Vec<[f32; 2]>>,
    clip: Vec<Vec<[f32; 2]>>,
    op: BooleanOp,
) -> VectorPath {
    if subject.is_empty() && clip.is_empty() {
        return VectorPath::new();
    }
    // Cas dégénérés traités explicitement : évite de dépendre du
    // comportement de la bibliothèque sur des entrées vides.
    match op {
        BooleanOp::Union => {
            if subject.is_empty() {
                return path_from_contours(&clip);
            }
            if clip.is_empty() {
                return path_from_contours(&subject);
            }
        }
        BooleanOp::Subtract => {
            if subject.is_empty() {
                return VectorPath::new();
            }
            if clip.is_empty() {
                return path_from_contours(&subject);
            }
        }
        BooleanOp::Intersect => {
            if subject.is_empty() || clip.is_empty() {
                return VectorPath::new();
            }
        }
        BooleanOp::Exclude => {
            if subject.is_empty() {
                return path_from_contours(&clip);
            }
            if clip.is_empty() {
                return path_from_contours(&subject);
            }
        }
    }

    let rule = match op {
        BooleanOp::Union => OverlayRule::Union,
        BooleanOp::Subtract => OverlayRule::Difference,
        BooleanOp::Intersect => OverlayRule::Intersect,
        BooleanOp::Exclude => OverlayRule::Xor,
    };
    let mut overlay = FloatOverlay::<[f32; 2]>::from_subj_and_clip(&subject, &clip);
    let shapes = overlay.overlay(rule, OverlayFillRule::NonZero);
    let mut contours = Vec::new();
    for shape in shapes {
        for contour in shape {
            let points: Vec<Vec2> = contour
                .into_iter()
                .filter(|point| point[0].is_finite() && point[1].is_finite())
                .map(|point| Vec2::new(point[0], point[1]))
                .collect();
            let simplified = simplify_contour(points);
            if simplified.len() >= 3 {
                contours.push(simplified);
            }
        }
    }
    let pairs: Vec<Vec<[f32; 2]>> = contours
        .iter()
        .map(|contour| contour.iter().map(|point| [point.x, point.y]).collect())
        .collect();
    path_from_contours(&pairs)
}

/// Aplati un tracé en contours fermés exploitables par `i_overlay`.
fn flattened_contours(path: &VectorPath) -> Vec<Vec<[f32; 2]>> {
    let flattened = path.flatten(0.25);
    let mut contours = Vec::new();
    for (index, points) in flattened.into_iter().enumerate() {
        let mut cleaned: Vec<[f32; 2]> = Vec::with_capacity(points.len());
        for point in points {
            if !point.x.is_finite() || !point.y.is_finite() {
                continue;
            }
            let next = [point.x, point.y];
            if cleaned.last().is_some_and(|last| {
                (last[0] - next[0]).abs() <= 1e-5 && (last[1] - next[1]).abs() <= 1e-5
            }) {
                continue;
            }
            cleaned.push(next);
        }
        if cleaned.len() >= 2 {
            let first = cleaned[0];
            let last = cleaned[cleaned.len() - 1];
            if (first[0] - last[0]).abs() <= 1e-5 && (first[1] - last[1]).abs() <= 1e-5 {
                cleaned.pop();
            }
        }
        let closed = path
            .subpaths
            .get(index)
            .is_some_and(|subpath| subpath.closed);
        if cleaned.len() >= 3 && (closed || path.subpaths.get(index).is_some()) {
            contours.push(cleaned);
        }
    }
    contours
}

/// Supprime les points dupliqués et colinéaires d'un contour fermé.
fn simplify_contour(points: Vec<Vec2>) -> Vec<Vec2> {
    let mut deduped: Vec<Vec2> = Vec::with_capacity(points.len());
    for point in points {
        if deduped.last().is_some_and(|last| {
            (last.x - point.x).abs() <= 1e-5 && (last.y - point.y).abs() <= 1e-5
        }) {
            continue;
        }
        deduped.push(point);
    }
    if deduped.len() >= 2 {
        let first = deduped[0];
        let last = deduped[deduped.len() - 1];
        if (first.x - last.x).abs() <= 1e-5 && (first.y - last.y).abs() <= 1e-5 {
            deduped.pop();
        }
    }
    if deduped.len() < 3 {
        return Vec::new();
    }
    let mut result: Vec<Vec2> = Vec::with_capacity(deduped.len());
    for index in 0..deduped.len() {
        let prev = deduped[(index + deduped.len() - 1) % deduped.len()];
        let current = deduped[index];
        let next = deduped[(index + 1) % deduped.len()];
        let ax = current.x - prev.x;
        let ay = current.y - prev.y;
        let bx = next.x - current.x;
        let by = next.y - current.y;
        let cross = ax * by - ay * bx;
        let dot = ax * bx + ay * by;
        let len_a = (ax * ax + ay * ay).sqrt();
        let len_b = (bx * bx + by * by).sqrt();
        let small = len_a <= 1e-5 || len_b <= 1e-5;
        let collinear = cross.abs() <= 1e-4 * (len_a * len_b).max(1.0) && dot >= 0.0;
        if small || collinear {
            continue;
        }
        result.push(current);
    }
    if result.len() < 3 {
        Vec::new()
    } else {
        result
    }
}

fn path_from_contours(contours: &[Vec<[f32; 2]>]) -> VectorPath {
    VectorPath {
        subpaths: contours
            .iter()
            .filter(|contour| contour.len() >= 3)
            .map(|contour| Subpath {
                nodes: contour
                    .iter()
                    .map(|point| PathNode::corner(Vec2::new(point[0], point[1])))
                    .collect(),
                closed: true,
            })
            .collect(),
    }
}

/// Construit un `tiny_skia::Path` depuis un tracé de Bézier (coordonnées du
/// document, poignées relatives).
fn build_tiny_path(vector: &VectorPath) -> Option<Path> {
    let mut builder = PathBuilder::new();
    let mut any = false;
    for subpath in &vector.subpaths {
        if subpath.nodes.is_empty() {
            continue;
        }
        let first = &subpath.nodes[0];
        if !first.point.is_finite() {
            continue;
        }
        builder.move_to(first.point.x, first.point.y);
        any = true;
        for pair in subpath.nodes.windows(2) {
            append_segment(&mut builder, &pair[0], &pair[1]);
        }
        if subpath.closed {
            if subpath.nodes.len() > 1 {
                append_segment(&mut builder, &subpath.nodes[subpath.nodes.len() - 1], first);
            }
            builder.close();
        }
    }
    if any {
        builder.finish()
    } else {
        None
    }
}

fn append_segment(builder: &mut PathBuilder, from: &PathNode, to: &PathNode) {
    if !to.point.is_finite() {
        return;
    }
    if from.out_handle.is_some() || to.in_handle.is_some() {
        let c1 = from
            .out_handle
            .map_or(from.point, |handle| from.point.add(handle));
        let c2 = to.in_handle.map_or(to.point, |handle| to.point.add(handle));
        if c1.is_finite() && c2.is_finite() {
            builder.cubic_to(c1.x, c1.y, c2.x, c2.y, to.point.x, to.point.y);
            return;
        }
    }
    builder.line_to(to.point.x, to.point.y);
}

fn tiny_color(color: Rgba8) -> Color {
    Color::from_rgba8(color.r, color.g, color.b, color.a)
}

/// Normalise les arrêts d'un dégradé : bornes `[0, 1]` puis tri croissant.
fn sanitized_stops(stops: &[GradientStop]) -> Vec<GradientStop> {
    let mut sanitized: Vec<GradientStop> = stops.iter().map(|stop| stop.clamped()).collect();
    sanitized.sort_by(|a, b| a.offset.total_cmp(&b.offset));
    sanitized
}

/// Applique une opacité `[0, 1]` au canal alpha d'une couleur.
fn with_opacity(color: Rgba8, opacity: f32) -> Rgba8 {
    let opacity = if opacity.is_finite() {
        opacity.clamp(0.0, 1.0)
    } else {
        1.0
    };
    if opacity >= 1.0 {
        return color;
    }
    let alpha = (f32::from(color.a) * opacity).round().clamp(0.0, 255.0) as u8;
    Rgba8::new(color.r, color.g, color.b, alpha)
}

fn solid_paint(color: Rgba8, opacity: f32) -> Option<Paint<'static>> {
    let color = with_opacity(color, opacity);
    if color.a == 0 {
        return None;
    }
    let mut paint = Paint {
        anti_alias: true,
        ..Paint::default()
    };
    paint.set_color(tiny_color(color));
    Some(paint)
}

fn build_paint(fill: &Fill, opacity: f32) -> Option<Paint<'static>> {
    let opacity = if opacity.is_finite() {
        opacity.clamp(0.0, 1.0)
    } else {
        1.0
    };
    if opacity <= 0.0 {
        return None;
    }
    match fill {
        Fill::Solid(color) => solid_paint(*color, opacity),
        Fill::LinearGradient { start, end, stops } => {
            if stops.is_empty() || !start.is_finite() || !end.is_finite() {
                return None;
            }
            let scaled: Vec<GradientStop> = stops
                .iter()
                .map(|stop| GradientStop {
                    offset: stop.offset,
                    color: with_opacity(stop.color, opacity),
                })
                .collect();
            if scaled.iter().all(|stop| stop.color.a == 0) {
                return None;
            }
            let tiny_stops = sanitized_stops(&scaled)
                .into_iter()
                .map(|stop| tiny_skia::GradientStop::new(stop.offset, tiny_color(stop.color)))
                .collect();
            let shader = LinearGradient::new(
                Point::from_xy(start.x, start.y),
                Point::from_xy(end.x, end.y),
                tiny_stops,
                SpreadMode::Pad,
                Transform::identity(),
            )?;
            Some(Paint {
                anti_alias: true,
                shader,
                ..Paint::default()
            })
        }
        Fill::RadialGradient {
            center,
            radius,
            stops,
        } => {
            if stops.is_empty() || !center.is_finite() || !radius.is_finite() || *radius <= 0.0 {
                return None;
            }
            let scaled: Vec<GradientStop> = stops
                .iter()
                .map(|stop| GradientStop {
                    offset: stop.offset,
                    color: with_opacity(stop.color, opacity),
                })
                .collect();
            if scaled.iter().all(|stop| stop.color.a == 0) {
                return None;
            }
            let tiny_stops = sanitized_stops(&scaled)
                .into_iter()
                .map(|stop| tiny_skia::GradientStop::new(stop.offset, tiny_color(stop.color)))
                .collect();
            let shader = RadialGradient::new(
                Point::from_xy(center.x, center.y),
                0.0,
                Point::from_xy(center.x, center.y),
                *radius,
                tiny_stops,
                SpreadMode::Pad,
                Transform::identity(),
            )?;
            Some(Paint {
                anti_alias: true,
                shader,
                ..Paint::default()
            })
        }
    }
}

fn tiny_line_cap(cap: VectorLineCap) -> LineCap {
    match cap {
        VectorLineCap::Butt => LineCap::Butt,
        VectorLineCap::Round => LineCap::Round,
        VectorLineCap::Square => LineCap::Square,
    }
}

fn tiny_line_join(join: VectorLineJoin) -> LineJoin {
    match join {
        VectorLineJoin::Miter => LineJoin::Miter,
        VectorLineJoin::Round => LineJoin::Round,
        VectorLineJoin::Bevel => LineJoin::Bevel,
    }
}

fn build_stroke(stroke: &PathStroke) -> Option<Stroke> {
    if !stroke.is_visible() {
        return None;
    }
    let dash = if stroke.dash.is_empty() {
        None
    } else {
        // Les longueurs non finies ou non strictement positives sont
        // ignorées ; un motif impair est répété en entier deux fois.
        let mut array: Vec<f32> = stroke
            .dash
            .iter()
            .copied()
            .filter(|value| value.is_finite() && *value > 0.0)
            .collect();
        if array.is_empty() {
            None
        } else {
            if array.len() % 2 == 1 {
                let pattern = array.clone();
                array.extend_from_slice(&pattern);
            }
            StrokeDash::new(array, 0.0)
        }
    };
    Some(Stroke {
        width: stroke.width,
        miter_limit: 4.0,
        line_cap: tiny_line_cap(stroke.cap),
        line_join: tiny_line_join(stroke.join),
        dash,
    })
}

fn stroke_paint(stroke_data: &PathStroke) -> Option<Paint<'static>> {
    let opacity = stroke_data.clamped_opacity();
    if opacity <= 0.0 {
        return None;
    }
    if let Some(gradient) = &stroke_data.gradient {
        if let Some(paint) = build_paint(gradient, opacity) {
            return Some(paint);
        }
    }
    solid_paint(stroke_data.color, opacity)
}

/// Peint tous les remplissages effectifs dans l'ordre puis tous les contours
/// effectifs dans l'ordre, avec transformation du tracé et des dégradés.
fn paint_vector_contents(
    data: &VectorData,
    path: &Path,
    pixmap: &mut Pixmap,
    transform: Transform,
) {
    let rule = match data.fill_rule {
        FillRule::NonZero => TinyFillRule::Winding,
        FillRule::EvenOdd => TinyFillRule::EvenOdd,
    };
    for fill in data.effective_fills() {
        if let Some(paint) = build_paint(fill, 1.0) {
            pixmap.fill_path(path, &paint, rule, transform, None);
        }
    }
    for stroke_data in data.effective_strokes() {
        if let Some(stroke) = build_stroke(stroke_data) {
            if let Some(mut paint) = stroke_paint(stroke_data) {
                paint.anti_alias = true;
                pixmap.stroke_path(path, &paint, &stroke, transform, None);
            }
        }
    }
}

/// Origine entière (pixels locaux) d'une tuile, coordonnées signées admises.
fn tile_origin(tile: TileId) -> (i64, i64) {
    (
        i64::from(tile.signed_x()) * i64::from(TILE_SIZE),
        i64::from(tile.signed_y()) * i64::from(TILE_SIZE),
    )
}

/// Peint un calque vectoriel dans le pixmap d'une tuile (translations
/// signées admises, sans borne document).
fn render_vector_pixmap(data: &VectorData, tile: TileId) -> Option<Pixmap> {
    if data.effective_fills().is_empty() && data.effective_strokes().is_empty() {
        return None;
    }
    let resolved = data.effective_path();
    let path = build_tiny_path(resolved.as_ref())?;
    let mut pixmap = Pixmap::new(TILE_SIZE, TILE_SIZE)?;
    let (origin_x, origin_y) = tile_origin(tile);
    let transform = Transform::from_translate(-(origin_x as f32), -(origin_y as f32));
    paint_vector_contents(data, &path, &mut pixmap, transform);
    Some(pixmap)
}

/// Convertit le pixmap d'une tuile en tuile RGBA8 ; `clip` borne la copie au
/// document `(largeur, hauteur)` pour les grilles bornées historiques.
fn pixmap_to_tile(pixmap: &Pixmap, tile: TileId, clip: Option<(u32, u32)>) -> Option<Tile> {
    let pixels = pixmap.pixels();
    let mut out = Tile::transparent();
    let mut any = false;
    let (tile_origin_x, tile_origin_y) = tile_origin(tile);
    for local_y in 0..TILE_SIZE {
        let doc_y = tile_origin_y + i64::from(local_y);
        if let Some((_, doc_height)) = clip {
            if doc_y < 0 || doc_y >= i64::from(doc_height) {
                continue;
            }
        }
        for local_x in 0..TILE_SIZE {
            let doc_x = tile_origin_x + i64::from(local_x);
            if let Some((doc_width, _)) = clip {
                if doc_x < 0 || doc_x >= i64::from(doc_width) {
                    continue;
                }
            }
            let premultiplied = pixels[(local_y * TILE_SIZE + local_x) as usize];
            if premultiplied.alpha() == 0 {
                continue;
            }
            let color = premultiplied.demultiply();
            out.set(
                local_x,
                local_y,
                Rgba8::new(color.red(), color.green(), color.blue(), color.alpha()),
            );
            any = true;
        }
    }
    any.then_some(out)
}

/// Rastérise la tuile `tile` d'un calque vectoriel (remplissage + contour),
/// bornée au document `doc_width × doc_height` (coordonnées positives).
/// Retourne `None` si la tuile est vide.
pub fn rasterize_vector_tile(
    data: &VectorData,
    tile: TileId,
    doc_width: u32,
    doc_height: u32,
) -> Option<Tile> {
    if doc_width == 0
        || doc_height == 0
        || tile.signed_x() < 0
        || tile.signed_y() < 0
        || tile.x >= doc_width.div_ceil(TILE_SIZE)
        || tile.y >= doc_height.div_ceil(TILE_SIZE)
    {
        return None;
    }
    let pixmap = render_vector_pixmap(data, tile)?;
    pixmap_to_tile(&pixmap, tile, Some((doc_width, doc_height)))
}

/// Rastérise une tuile **non bornée** d'un calque vectoriel : coordonnées
/// signées et contenu hors document conservés (le calque vectoriel n'est pas
/// limité à la grille du document).
pub fn rasterize_vector_tile_unbounded(data: &VectorData, tile: TileId) -> Option<Tile> {
    let pixmap = render_vector_pixmap(data, tile)?;
    pixmap_to_tile(&pixmap, tile, None)
}

/// Transforme un `Affine` (convention du domaine) en transformation
/// tiny-skia, avec la translation de tuile déjà retirée.
fn tiny_transform(affine: Affine, tile: TileId) -> Transform {
    let (origin_x, origin_y) = tile_origin(tile);
    Transform::from_row(
        affine.a,
        affine.b,
        affine.c,
        affine.d,
        affine.e - origin_x as f32,
        affine.f - origin_y as f32,
    )
}

/// Rastérise une tuile d'un calque vectoriel après application de la
/// transformation `affine` (local → document/source) : le tracé, le
/// remplissage (dégradés compris) et le contour sont transformés par
/// tiny-skia avant écrêtage au document.
pub fn rasterize_vector_tile_transformed(
    data: &VectorData,
    tile: TileId,
    doc_width: u32,
    doc_height: u32,
    affine: Affine,
) -> Option<Tile> {
    if doc_width == 0
        || doc_height == 0
        || tile.signed_x() < 0
        || tile.signed_y() < 0
        || tile.x >= doc_width.div_ceil(TILE_SIZE)
        || tile.y >= doc_height.div_ceil(TILE_SIZE)
    {
        return None;
    }
    if data.effective_fills().is_empty() && data.effective_strokes().is_empty() {
        return None;
    }
    let resolved = data.effective_path();
    let path = build_tiny_path(resolved.as_ref())?;
    let mut pixmap = Pixmap::new(TILE_SIZE, TILE_SIZE)?;
    let transform = tiny_transform(affine, tile);
    paint_vector_contents(data, &path, &mut pixmap, transform);
    pixmap_to_tile(&pixmap, tile, Some((doc_width, doc_height)))
}
