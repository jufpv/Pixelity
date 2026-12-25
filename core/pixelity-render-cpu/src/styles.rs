//! Application non destructive des styles de calque (M7 + PP.5) sur une grille
//! de tuiles : contours multiples, ombres portées et internes, lueurs
//! externe/interne, biseau, satin et remplissage.
//!
//! ## Sémantique retenue
//!
//! La silhouette est lue depuis le canal alpha de `base` (le contenu vectoriel,
//! texte ou raster). Les effets sont calculés par tuile sur une fenêtre
//! élargie de `halo` pixels, échantillonnée globalement via `TileGrid::get`,
//! pour éviter toute couture entre tuiles voisines. Les résultats sont bornés
//! au canevas `doc_width × doc_height` (hors canevas : transparent).
//!
//! Ordre de composition (de l'arrière vers l'avant) :
//! 1. ombres portées, dans l'ordre de `LayerStyle::shadows` (la première est
//!    la plus lointaine, les suivantes sont composées par-dessus) ;
//! 2. lueur externe (`outer_glow`) ;
//! 3. contours `Outside` (derrière le contenu), dans l'ordre de
//!    [`LayerStyle::stroke_list`] ;
//! 4. contenu, recoloré par `fill` s'il est présent : le remplissage mélange
//!    sa couleur/dégradé avec la couleur du contenu selon l'alpha du
//!    remplissage puis **conserve l'alpha d'origine du contenu**. L'opacité de
//!    remplissage PSD (`fill_opacity`) n'atténue que ce contenu de base : la
//!    silhouette utilisée pour les styles reste celle du contenu non atténué,
//!    si bien que styles et effets conservent leur pleine force ;
//! 5. effets internes, dans l'ordre : lueur interne, ombres internes, satin,
//!    biseau — tous limités à l'intérieur de la silhouette ;
//! 6. contours `Center` (moitié intérieure / moitié extérieure) et `Inside`
//!    (bord intérieur), composés par-dessus le contenu.
//!
//! Les ombres et lueurs utilisent un flou gaussien séparable d'écart-type
//! `blur / 2` (tronqué à 3σ) appliqué au canal alpha après dilatation
//! (`spread`). Le contour utilise une transformée de distance euclidienne
//! (bords adoucis sur un pixel). Le satin approche un motif de bandes douces
//! par différence de deux silhouettes floutées décalées ; le biseau dérive un
//! relief directionnel du gradient d'une silhouette floutée. Les styles portés
//! par un groupe ne sont pas appliqués par le moteur (limite documentée) ; les
//! valeurs d'effet extrêmes sont bornées (décalage ±256 px, spread ≤ 256 px,
//! flou ≤ 340 px, halo maximal 1024 px).

use std::sync::Arc;

use pixelity_core::render::attenuate_grid_alpha;
use pixelity_core::{
    Bevel, DropShadow, Fill, Glow, GradientStop, InnerShadow, LayerStyle, Rect, Rgba8, Satin,
    StrokePosition, StyleStroke, Tile, TileGrid, TileId, TILE_SIZE,
};

/// Halo maximal (en pixels) utilisé pour le calcul des effets.
const MAX_HALO: f32 = 1024.0;

/// Applique un style de calque non destructif à une grille de contenu et
/// retourne la grille stylée (dimensions `doc_width × doc_height`).
///
/// Voir la documentation du module pour l'ordre de composition et les
/// conventions (notamment `fill` qui conserve l'alpha du contenu).
pub fn apply_styles_to_grid(
    base: &TileGrid,
    style: &LayerStyle,
    doc_width: u32,
    doc_height: u32,
) -> Arc<TileGrid> {
    apply_styles_to_grid_with_fill_opacity(base, style, doc_width, doc_height, 1.0)
}

/// Variante de [`apply_styles_to_grid`] intégrant l'opacité de remplissage PSD
/// `fill_opacity` au seul contenu de base.
///
/// Les ombres et contours sont calculés depuis la silhouette du contenu
/// **non atténué** (`base`) afin que les styles conservent leur force ; le
/// contenu composé au-dessus des ombres voit son alpha multiplié par
/// `fill_opacity`. Avec `fill_opacity == 1`, le résultat est identique à
/// [`apply_styles_to_grid`].
pub fn apply_styles_to_grid_with_fill_opacity(
    base: &TileGrid,
    style: &LayerStyle,
    doc_width: u32,
    doc_height: u32,
    fill_opacity: f32,
) -> Arc<TileGrid> {
    let fill_opacity = if fill_opacity.is_finite() {
        fill_opacity.clamp(0.0, 1.0)
    } else {
        1.0
    };
    if base.is_unbounded() {
        return apply_styles_to_unbounded_grid(base, style, fill_opacity);
    }
    if doc_width == 0 || doc_height == 0 {
        return Arc::new(TileGrid::new(doc_width, doc_height));
    }
    if !has_effect(style) {
        let content = if fill_opacity < 1.0 {
            attenuate_grid_alpha(base, fill_opacity)
        } else {
            base.clone()
        };
        if content.width() == doc_width && content.height() == doc_height {
            return Arc::new(content);
        }
        // Dimensions différentes : on reconstruit une grille aux bonnes
        // dimensions en copiant les tuiles communes.
        let mut grid = TileGrid::new(doc_width, doc_height);
        for (id, tile) in content.iter_tiles() {
            if id.x < grid.tile_columns() && id.y < grid.tile_rows() {
                grid.set_tile(id, Arc::clone(tile));
            }
        }
        return Arc::new(grid);
    }
    if base.is_empty() {
        return Arc::new(TileGrid::new(doc_width, doc_height));
    }
    let bounds = base.content_rect();
    if bounds.is_empty() {
        return Arc::new(TileGrid::new(doc_width, doc_height));
    }
    let halo = style_halo(style);
    let expanded = Rect::new(
        bounds.x - halo,
        bounds.y - halo,
        bounds.width + halo * 2,
        bounds.height + halo * 2,
    )
    .clip(doc_width, doc_height);
    if expanded.is_empty() {
        return Arc::new(TileGrid::new(doc_width, doc_height));
    }
    let mut grid = TileGrid::new(doc_width, doc_height);
    let first_x = expanded.x.div_euclid(TILE_SIZE as i32).max(0) as u32;
    let first_y = expanded.y.div_euclid(TILE_SIZE as i32).max(0) as u32;
    let last_x = (expanded.right() - 1).div_euclid(TILE_SIZE as i32).max(0) as u32;
    let last_y = (expanded.bottom() - 1).div_euclid(TILE_SIZE as i32).max(0) as u32;
    for tile_y in first_y..=last_y {
        for tile_x in first_x..=last_x {
            let id = TileId::new(tile_x, tile_y);
            if let Some(tile) = render_styled_tile(
                base,
                style,
                id,
                Some((doc_width, doc_height)),
                halo,
                fill_opacity,
            ) {
                if !tile.is_empty() {
                    grid.set_tile(id, Arc::new(tile));
                }
            }
        }
    }
    Arc::new(grid)
}

/// Variante non bornée : le style suit le contenu hors document et en
/// coordonnées signées (aucune limite à la grille documentaire).
fn apply_styles_to_unbounded_grid(
    base: &TileGrid,
    style: &LayerStyle,
    fill_opacity: f32,
) -> Arc<TileGrid> {
    if !has_effect(style) {
        if fill_opacity < 1.0 {
            return Arc::new(attenuate_grid_alpha(base, fill_opacity));
        }
        return Arc::new(base.clone());
    }
    if base.is_empty() {
        return Arc::new(TileGrid::new_unbounded());
    }
    let bounds = base.content_rect();
    if bounds.is_empty() {
        return Arc::new(TileGrid::new_unbounded());
    }
    let halo = style_halo(style);
    let x = i64::from(bounds.x) - i64::from(halo);
    let y = i64::from(bounds.y) - i64::from(halo);
    let right = i64::from(bounds.x) + i64::from(bounds.width) + i64::from(halo);
    let bottom = i64::from(bounds.y) + i64::from(bounds.height) + i64::from(halo);
    if right <= x || bottom <= y {
        return Arc::new(TileGrid::new_unbounded());
    }
    let tile = i64::from(TILE_SIZE as i32);
    let first_x = x.div_euclid(tile);
    let first_y = y.div_euclid(tile);
    let last_x = (right - 1).div_euclid(tile);
    let last_y = (bottom - 1).div_euclid(tile);
    if last_x < first_x
        || last_y < first_y
        || first_x < i64::from(i32::MIN)
        || first_y < i64::from(i32::MIN)
        || last_x > i64::from(i32::MAX)
        || last_y > i64::from(i32::MAX)
    {
        return Arc::new(TileGrid::new_unbounded());
    }
    let mut grid = TileGrid::new_unbounded();
    for tile_y in first_y..=last_y {
        for tile_x in first_x..=last_x {
            let id = TileId::from_signed(tile_x as i32, tile_y as i32);
            if let Some(tile) = render_styled_tile(base, style, id, None, halo, fill_opacity) {
                if !tile.is_empty() {
                    grid.set_tile(id, Arc::new(tile));
                }
            }
        }
    }
    Arc::new(grid)
}

fn has_stroke_effect(stroke: &StyleStroke) -> bool {
    stroke.width.is_finite() && stroke.width > 0.0 && stroke.color.a > 0
}

fn has_glow_effect(glow: &Glow) -> bool {
    glow.color.a > 0 && glow.blur.is_finite() && glow.spread.is_finite()
}

fn has_inner_shadow_effect(shadow: &InnerShadow) -> bool {
    shadow.color.a > 0 && shadow.offset_x.is_finite() && shadow.offset_y.is_finite()
}

fn has_bevel_effect(bevel: &Bevel) -> bool {
    (bevel.highlight_color.a > 0 || bevel.shadow_color.a > 0)
        && bevel.size.is_finite()
        && bevel.size > 0.0
}

fn has_satin_effect(satin: &Satin) -> bool {
    satin.color.a > 0 && satin.size.is_finite() && satin.size > 0.0
}

fn has_effect(style: &LayerStyle) -> bool {
    let strokes = style.stroke_list().iter().any(has_stroke_effect);
    let shadows = style.shadows.iter().any(|shadow| {
        shadow.color.a > 0 && shadow.offset_x.is_finite() && shadow.offset_y.is_finite()
    });
    let fill = style.fill.is_some();
    let inner_shadows = style.inner_shadows.iter().any(has_inner_shadow_effect);
    let glows = style.outer_glow.as_ref().is_some_and(has_glow_effect)
        || style.inner_glow.as_ref().is_some_and(has_glow_effect);
    let bevel = style.bevel.as_ref().is_some_and(has_bevel_effect);
    let satin = style.satin.as_ref().is_some_and(has_satin_effect);
    strokes || shadows || fill || inner_shadows || glows || bevel || satin
}

/// Halo nécessaire autour du contenu pour calculer les effets d'un style.
pub(crate) fn style_halo(style: &LayerStyle) -> i32 {
    let mut halo = 0.0f32;
    for stroke in style.stroke_list() {
        if has_stroke_effect(&stroke) {
            halo = halo.max(stroke.width.clamp(0.0, 512.0) + 2.0);
        }
    }
    for shadow in &style.shadows {
        if shadow.color.a == 0 {
            continue;
        }
        let (ox, oy, spread, sigma) = clamped_shadow(shadow);
        let blur_radius = (sigma * 3.0).ceil();
        let reach = ox.abs().max(oy.abs()) + spread + blur_radius;
        halo = halo.max(reach + 1.0);
    }
    if let Some(glow) = &style.outer_glow {
        if has_glow_effect(glow) {
            let (spread, sigma) = clamped_glow(glow);
            let blur_radius = (sigma * 3.0).ceil();
            let reach = spread.max(0.0) + blur_radius;
            halo = halo.max(reach + 1.0);
        }
    }
    halo.clamp(0.0, MAX_HALO).ceil() as i32
}

fn clamped_shadow(shadow: &DropShadow) -> (f32, f32, f32, f32) {
    let ox = if shadow.offset_x.is_finite() {
        shadow.offset_x.clamp(-256.0, 256.0)
    } else {
        0.0
    };
    let oy = if shadow.offset_y.is_finite() {
        shadow.offset_y.clamp(-256.0, 256.0)
    } else {
        0.0
    };
    let spread = if shadow.spread.is_finite() {
        shadow.spread.max(0.0).clamp(0.0, 256.0)
    } else {
        0.0
    };
    let sigma = if shadow.blur.is_finite() {
        (shadow.blur.max(0.0) * 0.5).clamp(0.0, 170.0)
    } else {
        0.0
    };
    (ox, oy, spread, sigma)
}

fn clamped_inner_shadow(shadow: &InnerShadow) -> (f32, f32, f32, f32) {
    let ox = if shadow.offset_x.is_finite() {
        shadow.offset_x.clamp(-256.0, 256.0)
    } else {
        0.0
    };
    let oy = if shadow.offset_y.is_finite() {
        shadow.offset_y.clamp(-256.0, 256.0)
    } else {
        0.0
    };
    let spread = if shadow.spread.is_finite() {
        shadow.spread.max(0.0).clamp(0.0, 256.0)
    } else {
        0.0
    };
    let sigma = if shadow.blur.is_finite() {
        (shadow.blur.max(0.0) * 0.5).clamp(0.0, 170.0)
    } else {
        0.0
    };
    (ox, oy, spread, sigma)
}

fn clamped_glow(glow: &Glow) -> (f32, f32) {
    let spread = if glow.spread.is_finite() {
        glow.spread.clamp(-256.0, 256.0)
    } else {
        0.0
    };
    let sigma = if glow.blur.is_finite() {
        (glow.blur.max(0.0) * 0.5).clamp(0.0, 170.0)
    } else {
        0.0
    };
    (spread, sigma)
}

#[derive(Clone, Copy, Default)]
struct RgbaF {
    r: f32,
    g: f32,
    b: f32,
    a: f32,
}

impl RgbaF {
    fn from_rgba8(color: Rgba8) -> Self {
        Self {
            r: color.r as f32 / 255.0,
            g: color.g as f32 / 255.0,
            b: color.b as f32 / 255.0,
            a: color.a as f32 / 255.0,
        }
    }

    fn to_rgba8(self) -> Rgba8 {
        if self.a <= 0.0 {
            return Rgba8::TRANSPARENT;
        }
        let encode = |value: f32| (value.clamp(0.0, 1.0) * 255.0).round() as u8;
        Rgba8::new(
            encode(self.r),
            encode(self.g),
            encode(self.b),
            encode(self.a),
        )
    }
}

/// Composition source-over en alpha droit (sRGB), avec copie exacte des cas
/// dégénérés pour préserver les octets d'origine.
fn over(destination: RgbaF, source: RgbaF) -> RgbaF {
    if source.a <= 0.0 {
        return destination;
    }
    if destination.a <= 0.0 {
        return source;
    }
    let sa = source.a.clamp(0.0, 1.0);
    let da = destination.a.clamp(0.0, 1.0);
    let oa = sa + da * (1.0 - sa);
    if oa <= 0.0 {
        return RgbaF::default();
    }
    let inv = 1.0 / oa;
    RgbaF {
        r: (source.r * sa + destination.r * da * (1.0 - sa)) * inv,
        g: (source.g * sa + destination.g * da * (1.0 - sa)) * inv,
        b: (source.b * sa + destination.b * da * (1.0 - sa)) * inv,
        a: oa,
    }
}

/// Vrai si le pixel de coordonnées absolues `(x, y)` appartient à la zone
/// copiée : document borné fourni, ou aucune limite pour une grille non bornée.
fn in_tile_clip(x: i32, y: i32, clip: Option<(u32, u32)>) -> bool {
    match clip {
        None => true,
        Some((width, height)) => {
            x >= 0 && y >= 0 && i64::from(x) < i64::from(width) && i64::from(y) < i64::from(height)
        }
    }
}

/// Atténue uniquement l'alpha d'un pixel de contenu (couleurs droites
/// inchangées), avec le même arrondi que `attenuate_grid_alpha`.
fn attenuate_content_pixel(color: Rgba8, fill_opacity: f32) -> Rgba8 {
    if fill_opacity >= 1.0 || color.a == 0 {
        return color;
    }
    if fill_opacity <= 0.0 {
        return Rgba8::TRANSPARENT;
    }
    let alpha = ((color.a as f32) * fill_opacity).round().clamp(0.0, 255.0) as u8;
    if alpha == 0 {
        return Rgba8::TRANSPARENT;
    }
    Rgba8::new(color.r, color.g, color.b, alpha)
}

fn render_styled_tile(
    base: &TileGrid,
    style: &LayerStyle,
    id: TileId,
    clip: Option<(u32, u32)>,
    halo: i32,
    fill_opacity: f32,
) -> Option<Tile> {
    let halo = halo.max(0) as usize;
    let origin_x = id.signed_x().saturating_mul(TILE_SIZE as i32);
    let origin_y = id.signed_y().saturating_mul(TILE_SIZE as i32);
    let win_w = TILE_SIZE as usize + halo * 2;
    let win_h = TILE_SIZE as usize + halo * 2;
    let window_x0 = origin_x - halo as i32;
    let window_y0 = origin_y - halo as i32;

    let mut alpha = vec![0f32; win_w * win_h];
    for wy in 0..win_h {
        let gy = window_y0 + wy as i32;
        for wx in 0..win_w {
            let gx = window_x0 + wx as i32;
            let pixel = base.get(gx, gy);
            alpha[wy * win_w + wx] = pixel.a as f32 / 255.0;
        }
    }

    let mut destination = vec![RgbaF::default(); (TILE_SIZE * TILE_SIZE) as usize];
    let inside = binary_inside(&alpha);
    // La silhouette est binaire (région où l'alpha source est couvert) :
    // l'ombre ne dépend pas de l'opacité des pixels du contenu.
    let silhouette: Vec<f32> = inside
        .iter()
        .map(|value| if *value { 1.0 } else { 0.0 })
        .collect();
    let fill = style.fill.as_ref().map(sanitize_fill);
    let strokes = style.stroke_list();

    // 1. Ombres portées derrière le contenu.
    for shadow in &style.shadows {
        if shadow.color.a == 0 {
            continue;
        }
        let (ox, oy, spread, sigma) = clamped_shadow(shadow);
        let expanded = expand_alpha(&silhouette, win_w, win_h, spread, &inside);
        let blurred = blur_if_needed(expanded, win_w, win_h, sigma);
        let shadow_color = RgbaF::from_rgba8(shadow.color);
        for local_y in 0..TILE_SIZE {
            let doc_y = origin_y.saturating_add(local_y as i32);
            if !in_tile_clip(origin_x, doc_y, clip) {
                continue;
            }
            for local_x in 0..TILE_SIZE {
                let doc_x = origin_x.saturating_add(local_x as i32);
                if !in_tile_clip(doc_x, doc_y, clip) {
                    continue;
                }
                let sample_x = halo as f32 + local_x as f32 - ox;
                let sample_y = halo as f32 + local_y as f32 - oy;
                let mask = sample_array(&blurred, win_w, win_h, sample_x, sample_y);
                if mask <= 0.0 {
                    continue;
                }
                let source = RgbaF {
                    a: shadow_color.a * mask.clamp(0.0, 1.0),
                    ..shadow_color
                };
                let index = (local_y * TILE_SIZE + local_x) as usize;
                destination[index] = over(destination[index], source);
            }
        }
    }

    // 2. Lueur externe derrière le contenu.
    if let Some(glow) = &style.outer_glow {
        if has_glow_effect(glow) {
            let (spread, sigma) = clamped_glow(glow);
            let source = morph_mask(&silhouette, &inside, spread, win_w, win_h);
            let blurred = blur_if_needed(source, win_w, win_h, sigma);
            let coverage = sampled_coverage(&blurred, win_w, win_h, halo, 0.0, 0.0, &inside, false);
            composite_coverage_tile(
                &mut destination,
                &coverage,
                glow.color,
                origin_x,
                origin_y,
                clip,
            );
        }
    }

    // 3. Contours extérieurs derrière le contenu.
    let need_dist_inside = strokes.iter().any(|stroke| {
        has_stroke_effect(stroke)
            && matches!(
                stroke.position,
                StrokePosition::Outside | StrokePosition::Center
            )
    });
    let need_dist_outside = strokes.iter().any(|stroke| {
        has_stroke_effect(stroke)
            && matches!(
                stroke.position,
                StrokePosition::Inside | StrokePosition::Center
            )
    });
    let dist_to_inside = if need_dist_inside {
        Some(distance_transform(&inside, win_w, win_h))
    } else {
        None
    };
    let inverse_inside: Option<Vec<bool>> = if need_dist_outside {
        Some(inside.iter().map(|value| !*value).collect())
    } else {
        None
    };
    let dist_to_outside = inverse_inside
        .as_ref()
        .map(|inverse| distance_transform(inverse, win_w, win_h));
    for stroke in &strokes {
        if !has_stroke_effect(stroke) || stroke.position != StrokePosition::Outside {
            continue;
        }
        let coverage = stroke_coverage(
            &inside,
            win_w,
            halo,
            stroke,
            dist_to_inside.as_deref(),
            dist_to_outside.as_deref(),
        );
        composite_coverage_tile(
            &mut destination,
            &coverage,
            stroke.color,
            origin_x,
            origin_y,
            clip,
        );
    }

    // 4. Contenu (recoloré par `fill` le cas échéant) par-dessus les ombres.
    for local_y in 0..TILE_SIZE {
        let doc_y = origin_y.saturating_add(local_y as i32);
        if !in_tile_clip(origin_x, doc_y, clip) {
            continue;
        }
        for local_x in 0..TILE_SIZE {
            let doc_x = origin_x.saturating_add(local_x as i32);
            if !in_tile_clip(doc_x, doc_y, clip) {
                continue;
            }
            let raw_pixel = base.get(doc_x, doc_y);
            let base_pixel = attenuate_content_pixel(raw_pixel, fill_opacity);
            let content_pixel = match &fill {
                Some(fill) => apply_fill(base_pixel, fill, doc_x, doc_y),
                None => base_pixel,
            };
            if content_pixel.a == 0 {
                continue;
            }
            let index = (local_y * TILE_SIZE + local_x) as usize;
            destination[index] = over(destination[index], RgbaF::from_rgba8(content_pixel));
        }
    }

    // 5. Effets internes (lueur, ombres, satin, biseau), limités à la
    // silhouette.
    let inner_glow = style
        .inner_glow
        .as_ref()
        .filter(|glow| has_glow_effect(glow));
    let inner_shadows: Vec<&InnerShadow> = style
        .inner_shadows
        .iter()
        .filter(|shadow| has_inner_shadow_effect(shadow))
        .collect();
    let satin = style.satin.as_ref().filter(|satin| has_satin_effect(satin));
    let bevel = style.bevel.as_ref().filter(|bevel| has_bevel_effect(bevel));
    let has_inner =
        inner_glow.is_some() || !inner_shadows.is_empty() || satin.is_some() || bevel.is_some();
    if has_inner {
        let outside_bool: Vec<bool> = inside.iter().map(|value| !*value).collect();
        let outside_alpha: Vec<f32> = outside_bool
            .iter()
            .map(|value| if *value { 1.0 } else { 0.0 })
            .collect();

        if let Some(glow) = inner_glow {
            let (spread, sigma) = clamped_glow(glow);
            let hole = morph_mask(&outside_alpha, &outside_bool, spread, win_w, win_h);
            let blurred = blur_if_needed(hole, win_w, win_h, sigma);
            let coverage = sampled_coverage(&blurred, win_w, win_h, halo, 0.0, 0.0, &inside, true);
            composite_coverage_tile(
                &mut destination,
                &coverage,
                glow.color,
                origin_x,
                origin_y,
                clip,
            );
        }

        if !inner_shadows.is_empty() {
            let mut hole_cache: Option<(f32, Vec<f32>)> = None;
            for shadow in inner_shadows {
                let (ox, oy, spread, sigma) = clamped_inner_shadow(shadow);
                let hole = match &hole_cache {
                    Some((cached_spread, cached))
                        if (*cached_spread - spread).abs() <= f32::EPSILON =>
                    {
                        cached.clone()
                    }
                    _ => {
                        let computed =
                            morph_mask(&outside_alpha, &outside_bool, spread, win_w, win_h);
                        hole_cache = Some((spread, computed.clone()));
                        computed
                    }
                };
                let blurred = blur_if_needed(hole, win_w, win_h, sigma);
                let coverage =
                    sampled_coverage(&blurred, win_w, win_h, halo, ox, oy, &inside, true);
                composite_coverage_tile(
                    &mut destination,
                    &coverage,
                    shadow.color,
                    origin_x,
                    origin_y,
                    clip,
                );
            }
        }

        if let Some(satin) = satin {
            let sigma = (satin.blur.max(0.0) * 0.5 + satin.size.max(0.0) * 0.25).clamp(0.0, 170.0);
            let blurred = blur_if_needed(silhouette.clone(), win_w, win_h, sigma);
            let angle = satin.angle_degrees.to_radians();
            let distance = if satin.distance <= 1e-3 {
                (satin.size * 0.5).max(1.0)
            } else {
                satin.distance
            };
            let dx = angle.cos() * distance;
            let dy = angle.sin() * distance;
            let mut coverage = vec![0f32; (TILE_SIZE * TILE_SIZE) as usize];
            for local_y in 0..TILE_SIZE as usize {
                let wy = halo + local_y;
                for local_x in 0..TILE_SIZE as usize {
                    let wx = halo + local_x;
                    if !inside[wy * win_w + wx] {
                        continue;
                    }
                    let a = sample_array(&blurred, win_w, win_h, wx as f32 - dx, wy as f32 - dy);
                    let b = sample_array(&blurred, win_w, win_h, wx as f32 + dx, wy as f32 + dy);
                    coverage[local_y * TILE_SIZE as usize + local_x] =
                        ((a - b).abs() * 1.6).clamp(0.0, 1.0);
                }
            }
            composite_coverage_tile(
                &mut destination,
                &coverage,
                satin.color,
                origin_x,
                origin_y,
                clip,
            );
        }

        if let Some(bevel) = bevel {
            let sigma =
                (bevel.soften.max(0.0) * 0.5 + bevel.size.max(0.0) * 0.35).clamp(0.5, 170.0);
            let blurred = blur_if_needed(silhouette.clone(), win_w, win_h, sigma);
            let angle = bevel.angle_degrees.to_radians();
            let lx = angle.cos();
            let ly = -angle.sin();
            let step = (bevel.size * 0.5).clamp(1.0, 32.0);
            let altitude = (bevel.altitude.clamp(0.0, 90.0)).to_radians();
            let gain = 2.0 * altitude.cos().clamp(0.1, 1.0);
            let mut highlight = vec![0f32; (TILE_SIZE * TILE_SIZE) as usize];
            let mut shade = vec![0f32; (TILE_SIZE * TILE_SIZE) as usize];
            for local_y in 0..TILE_SIZE as usize {
                let wy = halo + local_y;
                for local_x in 0..TILE_SIZE as usize {
                    let wx = halo + local_x;
                    if !inside[wy * win_w + wx] {
                        continue;
                    }
                    let h_plus = sample_array(
                        &blurred,
                        win_w,
                        win_h,
                        wx as f32 + lx * step,
                        wy as f32 + ly * step,
                    );
                    let h_minus = sample_array(
                        &blurred,
                        win_w,
                        win_h,
                        wx as f32 - lx * step,
                        wy as f32 - ly * step,
                    );
                    let value = (h_minus - h_plus) * gain;
                    let index = local_y * TILE_SIZE as usize + local_x;
                    highlight[index] = value.clamp(0.0, 1.0);
                    shade[index] = (-value).clamp(0.0, 1.0);
                }
            }
            composite_coverage_tile(
                &mut destination,
                &highlight,
                bevel.highlight_color,
                origin_x,
                origin_y,
                clip,
            );
            composite_coverage_tile(
                &mut destination,
                &shade,
                bevel.shadow_color,
                origin_x,
                origin_y,
                clip,
            );
        }
    }

    // 6. Contours centré et intérieur par-dessus le contenu.
    for stroke in &strokes {
        if !has_stroke_effect(stroke) || stroke.position == StrokePosition::Outside {
            continue;
        }
        let coverage = stroke_coverage(
            &inside,
            win_w,
            halo,
            stroke,
            dist_to_inside.as_deref(),
            dist_to_outside.as_deref(),
        );
        composite_coverage_tile(
            &mut destination,
            &coverage,
            stroke.color,
            origin_x,
            origin_y,
            clip,
        );
    }

    let mut tile = Tile::transparent();
    let mut any = false;
    for local_y in 0..TILE_SIZE {
        let doc_y = origin_y.saturating_add(local_y as i32);
        if !in_tile_clip(origin_x, doc_y, clip) {
            continue;
        }
        for local_x in 0..TILE_SIZE {
            let doc_x = origin_x.saturating_add(local_x as i32);
            if !in_tile_clip(doc_x, doc_y, clip) {
                continue;
            }
            let pixel = destination[(local_y * TILE_SIZE + local_x) as usize];
            if pixel.a <= 0.0 {
                continue;
            }
            tile.set(local_x, local_y, pixel.to_rgba8());
            any = true;
        }
    }
    if any {
        Some(tile)
    } else {
        None
    }
}

fn composite_coverage_tile(
    destination: &mut [RgbaF],
    coverage: &[f32],
    color: Rgba8,
    origin_x: i32,
    origin_y: i32,
    clip: Option<(u32, u32)>,
) {
    let base = RgbaF::from_rgba8(color);
    for local_y in 0..TILE_SIZE {
        let doc_y = origin_y.saturating_add(local_y as i32);
        if !in_tile_clip(origin_x, doc_y, clip) {
            continue;
        }
        for local_x in 0..TILE_SIZE {
            let doc_x = origin_x.saturating_add(local_x as i32);
            if !in_tile_clip(doc_x, doc_y, clip) {
                continue;
            }
            let index = (local_y * TILE_SIZE + local_x) as usize;
            let mask = coverage[index];
            if mask <= 0.0 {
                continue;
            }
            let source = RgbaF {
                a: base.a * mask.clamp(0.0, 1.0),
                ..base
            };
            destination[index] = over(destination[index], source);
        }
    }
}

fn binary_inside(alpha: &[f32]) -> Vec<bool> {
    let max_alpha = alpha.iter().copied().fold(0.0f32, f32::max);
    let threshold = if max_alpha > 0.5 { 0.5 } else { 0.0 };
    alpha
        .iter()
        .map(|value| *value > threshold && *value > 0.0)
        .collect()
}

fn blur_if_needed(source: Vec<f32>, width: usize, height: usize, sigma: f32) -> Vec<f32> {
    if sigma > 0.01 {
        let kernel = gaussian_kernel(sigma);
        blur_separable(&source, width, height, &kernel)
    } else {
        source
    }
}

/// Dilate (`spread > 0`) ou érode (`spread < 0`) un masque binaire décrit par
/// `feature` (son alpha associé étant `alpha`).
fn morph_mask(
    alpha: &[f32],
    feature: &[bool],
    spread: f32,
    width: usize,
    height: usize,
) -> Vec<f32> {
    if spread.abs() <= 1e-6 {
        return alpha.to_vec();
    }
    if spread > 0.0 {
        return expand_alpha(alpha, width, height, spread, feature);
    }
    let amount = -spread;
    let complement: Vec<bool> = feature.iter().map(|value| !*value).collect();
    let mut out = vec![0f32; width * height];
    if !complement.iter().any(|value| *value) {
        return out;
    }
    let dist = distance_transform(&complement, width, height);
    for index in 0..out.len() {
        if !feature[index] {
            continue;
        }
        let factor = (dist[index] - amount + 0.5).clamp(0.0, 1.0);
        out[index] = alpha[index] * factor;
    }
    out
}

/// Échantillonne un tampon de fenêtre (flouté) pour chaque pixel de la tuile,
/// avec un décalage éventuel, et restreint éventuellement à l'intérieur de la
/// silhouette.
#[allow(clippy::too_many_arguments)]
fn sampled_coverage(
    source: &[f32],
    win_w: usize,
    win_h: usize,
    halo: usize,
    offset_x: f32,
    offset_y: f32,
    inside: &[bool],
    require_inside: bool,
) -> Vec<f32> {
    let mut coverage = vec![0f32; (TILE_SIZE * TILE_SIZE) as usize];
    for local_y in 0..TILE_SIZE as usize {
        let wy = halo + local_y;
        for local_x in 0..TILE_SIZE as usize {
            let wx = halo + local_x;
            if require_inside && !inside[wy * win_w + wx] {
                continue;
            }
            let sample_x = wx as f32 - offset_x;
            let sample_y = wy as f32 - offset_y;
            coverage[local_y * TILE_SIZE as usize + local_x] =
                sample_array(source, win_w, win_h, sample_x, sample_y).clamp(0.0, 1.0);
        }
    }
    coverage
}

/// Dilatation de la silhouette par un disque de rayon `spread` (sur le canal
/// alpha, en conservant les valeurs intérieures).
fn expand_alpha(
    alpha: &[f32],
    width: usize,
    height: usize,
    spread: f32,
    inside: &[bool],
) -> Vec<f32> {
    if spread <= 0.0 || !inside.iter().any(|value| *value) {
        return alpha.to_vec();
    }
    let dist = distance_transform(inside, width, height);
    let mut out = alpha.to_vec();
    for (index, value) in out.iter_mut().enumerate() {
        if inside[index] {
            continue;
        }
        let coverage = (spread + 0.5 - dist[index]).clamp(0.0, 1.0);
        if coverage > *value {
            *value = coverage;
        }
    }
    out
}

#[allow(clippy::too_many_arguments)]
fn stroke_coverage(
    inside: &[bool],
    win_w: usize,
    halo: usize,
    stroke: &StyleStroke,
    dist_to_inside: Option<&[f32]>,
    dist_to_outside: Option<&[f32]>,
) -> Vec<f32> {
    let width = stroke.width.clamp(0.0, 512.0);
    let mut coverage = vec![0f32; (TILE_SIZE * TILE_SIZE) as usize];
    if width <= 0.0 || stroke.color.a == 0 {
        return coverage;
    }
    for local_y in 0..TILE_SIZE as usize {
        let wy = halo + local_y;
        for local_x in 0..TILE_SIZE as usize {
            let wx = halo + local_x;
            let window_index = wy * win_w + wx;
            let is_inside = inside[window_index];
            let value = match stroke.position {
                StrokePosition::Outside => {
                    if is_inside {
                        0.0
                    } else {
                        let Some(dist) = dist_to_inside else {
                            continue;
                        };
                        (width + 1.0 - dist[window_index]).clamp(0.0, 1.0)
                    }
                }
                StrokePosition::Inside => {
                    if !is_inside {
                        0.0
                    } else {
                        let Some(dist) = dist_to_outside else {
                            continue;
                        };
                        (width + 1.0 - dist[window_index]).clamp(0.0, 1.0)
                    }
                }
                StrokePosition::Center => {
                    let dist = if is_inside {
                        let Some(dist) = dist_to_outside else {
                            continue;
                        };
                        dist[window_index]
                    } else {
                        let Some(dist) = dist_to_inside else {
                            continue;
                        };
                        dist[window_index]
                    };
                    (width * 0.5 + 1.0 - dist).clamp(0.0, 1.0)
                }
            };
            coverage[local_y * TILE_SIZE as usize + local_x] = value;
        }
    }
    coverage
}

/// Normalise les arrêts d'un remplissage : bornes `[0, 1]` puis tri croissant.
fn sanitize_fill(fill: &Fill) -> Fill {
    match fill {
        Fill::Solid(color) => Fill::Solid(*color),
        Fill::LinearGradient { start, end, stops } => {
            let mut sanitized: Vec<GradientStop> =
                stops.iter().map(|stop| stop.clamped()).collect();
            sanitized.sort_by(|a, b| a.offset.total_cmp(&b.offset));
            Fill::LinearGradient {
                start: *start,
                end: *end,
                stops: sanitized,
            }
        }
        Fill::RadialGradient {
            center,
            radius,
            stops,
        } => {
            let mut sanitized: Vec<GradientStop> =
                stops.iter().map(|stop| stop.clamped()).collect();
            sanitized.sort_by(|a, b| a.offset.total_cmp(&b.offset));
            Fill::RadialGradient {
                center: *center,
                radius: *radius,
                stops: sanitized,
            }
        }
    }
}

/// Interpolation linéaire en sRGB droit (cohérente avec `tiny-skia`).
fn lerp_srgb_encoded(a: Rgba8, b: Rgba8, t: f32) -> Rgba8 {
    let t = t.clamp(0.0, 1.0);
    if t <= 0.0 {
        return a;
    }
    if t >= 1.0 {
        return b;
    }
    let mix =
        |from: u8, to: u8| -> u8 { (from as f32 + (to as f32 - from as f32) * t).round() as u8 };
    Rgba8::new(mix(a.r, b.r), mix(a.g, b.g), mix(a.b, b.b), mix(a.a, b.a))
}

fn apply_fill(base: Rgba8, fill: &Fill, x: i32, y: i32) -> Rgba8 {
    if base.a == 0 {
        return base;
    }
    let fill_color = evaluate_fill(fill, x as f32 + 0.5, y as f32 + 0.5);
    if fill_color.a == 0 {
        return base;
    }
    let mixed = lerp_srgb_encoded(base, fill_color, fill_color.a as f32 / 255.0);
    Rgba8::new(mixed.r, mixed.g, mixed.b, base.a)
}

fn evaluate_fill(fill: &Fill, x: f32, y: f32) -> Rgba8 {
    match fill {
        Fill::Solid(color) => *color,
        Fill::LinearGradient { start, end, stops } => {
            let dx = end.x - start.x;
            let dy = end.y - start.y;
            let length_squared = dx * dx + dy * dy;
            let t = if length_squared <= 1e-12 {
                0.0
            } else {
                ((x - start.x) * dx + (y - start.y) * dy) / length_squared
            };
            evaluate_stops(stops, t.clamp(0.0, 1.0))
        }
        Fill::RadialGradient {
            center,
            radius,
            stops,
        } => {
            let t = if *radius <= 1e-6 {
                1.0
            } else {
                let dx = x - center.x;
                let dy = y - center.y;
                (dx * dx + dy * dy).sqrt() / radius
            };
            evaluate_stops(stops, t.clamp(0.0, 1.0))
        }
    }
}

fn evaluate_stops(stops: &[GradientStop], t: f32) -> Rgba8 {
    let Some(first) = stops.first() else {
        return Rgba8::TRANSPARENT;
    };
    if t <= first.offset {
        return first.color;
    }
    for pair in stops.windows(2) {
        let a = pair[0];
        let b = pair[1];
        if t <= b.offset {
            let span = b.offset - a.offset;
            let local = if span.abs() <= 1e-6 {
                1.0
            } else {
                (t - a.offset) / span
            };
            return lerp_srgb_encoded(a.color, b.color, local.clamp(0.0, 1.0));
        }
    }
    stops[stops.len() - 1].color
}

fn gaussian_kernel(sigma: f32) -> Vec<f32> {
    let radius = (sigma * 3.0).ceil() as i32;
    if radius <= 0 {
        return vec![1.0];
    }
    let mut kernel = Vec::with_capacity((radius * 2 + 1) as usize);
    let mut sum = 0.0f64;
    let denom = 2.0 * (sigma as f64) * (sigma as f64);
    for offset in -radius..=radius {
        let value = (-(offset as f64 * offset as f64) / denom).exp();
        kernel.push(value as f32);
        sum += value;
    }
    if sum > 0.0 {
        let inv = (1.0 / sum) as f32;
        for value in &mut kernel {
            *value *= inv;
        }
    }
    kernel
}

fn blur_separable(source: &[f32], width: usize, height: usize, kernel: &[f32]) -> Vec<f32> {
    if kernel.len() <= 1 {
        return source.to_vec();
    }
    let radius = kernel.len() / 2;
    let mut horizontal = vec![0f32; width * height];
    for y in 0..height {
        for x in 0..width {
            let mut sum = 0.0f32;
            for (k, weight) in kernel.iter().enumerate() {
                let sx = x as i32 + k as i32 - radius as i32;
                if sx >= 0 && sx < width as i32 {
                    sum += source[y * width + sx as usize] * weight;
                }
            }
            horizontal[y * width + x] = sum;
        }
    }
    let mut vertical = vec![0f32; width * height];
    for y in 0..height {
        for x in 0..width {
            let mut sum = 0.0f32;
            for (k, weight) in kernel.iter().enumerate() {
                let sy = y as i32 + k as i32 - radius as i32;
                if sy >= 0 && sy < height as i32 {
                    sum += horizontal[sy as usize * width + x] * weight;
                }
            }
            vertical[y * width + x] = sum;
        }
    }
    vertical
}

fn sample_array(source: &[f32], width: usize, height: usize, x: f32, y: f32) -> f32 {
    if !x.is_finite() || !y.is_finite() {
        return 0.0;
    }
    let x0 = x.floor() as i32;
    let y0 = y.floor() as i32;
    let fx = x - x0 as f32;
    let fy = y - y0 as f32;
    let fetch = |ix: i32, iy: i32| -> f32 {
        if ix < 0 || iy < 0 || ix >= width as i32 || iy >= height as i32 {
            0.0
        } else {
            source[iy as usize * width + ix as usize]
        }
    };
    let top = fetch(x0, y0) * (1.0 - fx) + fetch(x0 + 1, y0) * fx;
    let bottom = fetch(x0, y0 + 1) * (1.0 - fx) + fetch(x0 + 1, y0 + 1) * fx;
    top * (1.0 - fy) + bottom * fy
}

/// Transformée de distance euclidienne exacte (distance au pixel `true` le
/// plus proche) par l'algorithme de Felzenszwalb & Huttenlocher en O(N).
fn distance_transform(feature: &[bool], width: usize, height: usize) -> Vec<f32> {
    if width == 0 || height == 0 {
        return Vec::new();
    }
    if !feature.iter().any(|value| *value) {
        return vec![f32::INFINITY; width * height];
    }
    const INF: f64 = 1e12;
    let mut grid = vec![0f64; width * height];
    for (index, present) in feature.iter().enumerate() {
        if !*present {
            grid[index] = INF;
        }
    }
    let mut line = vec![0f64; width.max(height)];
    for y in 0..height {
        let row = &mut grid[y * width..(y + 1) * width];
        let transformed = edt_1d(row);
        row.copy_from_slice(&transformed);
    }
    for x in 0..width {
        for y in 0..height {
            line[y] = grid[y * width + x];
        }
        let transformed = edt_1d(&line[..height]);
        for y in 0..height {
            grid[y * width + x] = transformed[y];
        }
    }
    grid.into_iter()
        .map(|value| value.max(0.0).sqrt() as f32)
        .collect()
}

fn edt_1d(f: &[f64]) -> Vec<f64> {
    let n = f.len();
    if n == 0 {
        return Vec::new();
    }
    const INF: f64 = f64::INFINITY;
    let mut d = vec![0.0f64; n];
    let mut v = vec![0usize; n];
    let mut z = vec![0.0f64; n + 1];
    let mut k = 0usize;
    v[0] = 0;
    z[0] = -INF;
    z[1] = INF;
    for q in 1..n {
        let mut s = intersection(f, q, v[k]);
        while s <= z[k] {
            if k == 0 {
                break;
            }
            k -= 1;
            s = intersection(f, q, v[k]);
        }
        if s <= z[k] && k == 0 {
            // Parabole courante toujours dominée : remplace la première.
            v[0] = q;
            z[0] = -INF;
            z[1] = INF;
            continue;
        }
        k += 1;
        v[k] = q;
        z[k] = s;
        z[k + 1] = INF;
    }
    k = 0;
    for (q, value) in d.iter_mut().enumerate() {
        while z[k + 1] < q as f64 {
            k += 1;
        }
        let p = v[k];
        let diff = q as f64 - p as f64;
        *value = diff * diff + f[p];
    }
    d
}

fn intersection(f: &[f64], q: usize, p: usize) -> f64 {
    let qf = q as f64;
    let pf = p as f64;
    ((f[q] + qf * qf) - (f[p] + pf * pf)) / (2.0 * (qf - pf))
}
