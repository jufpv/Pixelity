//! Déformation raster par grille de contrôle 3×3 (quatre coins, quatre bords
//! et centre).
//!
//! La grille est une interpolation bilinéaire par morceaux sur quatre
//! cellules : chaque cellule relie quatre points de contrôle consécutifs et
//! son inverse est résolue analytiquement (équation quadratique). Le résultat
//! est échantillonné en linéaire prémultiplié à partir de la grille source
//! immuable, sans accès à l'extérieur du document et sans aléa.

use crate::color::{LinRgba, Rgba8};
use crate::geom::Rect;
use crate::tile::TileGrid;

/// Limite de coordonnées manipulées pour éviter tout débordement numérique.
const COORD_LIMIT: f64 = 10_000_000.0;

/// Budget maximal de pixels parcourus pour une déformation (64 MP).
const MAX_WARP_PIXELS: i64 = 64_000_000;

type Point = (f64, f64);

#[inline]
fn cross(ax: f64, ay: f64, bx: f64, by: f64) -> f64 {
    ax * by - ay * bx
}

#[inline]
fn dot(ax: f64, ay: f64, bx: f64, by: f64) -> f64 {
    ax * bx + ay * by
}

/// Résout `q = A + B·u + C·v + D·u·v` pour `(u, v)` dans la cellule.
///
/// Retourne aussi le résidu en pixels pour comparer plusieurs cellules
/// adjacentes (un point sur une arête partagée appartient aux deux).
fn inverse_bilinear(
    q: Point,
    p00: Point,
    p01: Point,
    p10: Point,
    p11: Point,
) -> Option<(f64, f64, f64)> {
    let bx = p01.0 - p00.0;
    let by = p01.1 - p00.1;
    let cx = p10.0 - p00.0;
    let cy = p10.1 - p00.1;
    let dx = p00.0 - p01.0 - p10.0 + p11.0;
    let dy = p00.1 - p01.1 - p10.1 + p11.1;
    let ex = q.0 - p00.0;
    let ey = q.1 - p00.1;

    // cross(E - C·v, B + D·v) = 0
    // A·v² + Bc·v + C0 = 0 avec :
    // A = -cross(C, D), Bc = cross(E, D) - cross(C, B), C0 = cross(E, B).
    let qa = -cross(cx, cy, dx, dy);
    let qb = cross(ex, ey, dx, dy) - cross(cx, cy, bx, by);
    let qc = cross(ex, ey, bx, by);

    let mut roots = [0.0f64; 2];
    let root_count = if qa.abs() <= 1.0e-12 {
        if qb.abs() <= 1.0e-12 {
            return None;
        }
        roots[0] = -qc / qb;
        1
    } else {
        let disc = qb * qb - 4.0 * qa * qc;
        if disc < -1.0e-9 {
            return None;
        }
        let sqrt = disc.max(0.0).sqrt();
        roots[0] = (-qb - sqrt) / (2.0 * qa);
        roots[1] = (-qb + sqrt) / (2.0 * qa);
        2
    };

    let mut best: Option<(f64, f64, f64)> = None;
    for v_raw in &roots[..root_count] {
        let v = *v_raw;
        if !v.is_finite() {
            continue;
        }
        let vx = bx + dx * v;
        let vy = by + dy * v;
        let denom = dot(vx, vy, vx, vy);
        if !denom.is_finite() || denom <= 1.0e-12 {
            continue;
        }
        let ux = ex - cx * v;
        let uy = ey - cy * v;
        let u = dot(ux, uy, vx, vy) / denom;
        if !u.is_finite() {
            continue;
        }
        let tol = 1.0e-4;
        if u < -tol || u > 1.0 + tol || v < -tol || v > 1.0 + tol {
            continue;
        }
        let uc = u.clamp(0.0, 1.0);
        let vc = v.clamp(0.0, 1.0);
        // Résidu de l'équation directe.
        let fx = p00.0 + bx * uc + cx * vc + dx * uc * vc;
        let fy = p00.1 + by * uc + cy * vc + dy * uc * vc;
        let residual = ((fx - q.0).powi(2) + (fy - q.1).powi(2)).sqrt();
        if !residual.is_finite() || residual > 0.25 {
            continue;
        }
        match best {
            Some((_, _, previous)) if residual >= previous - 1.0e-9 => {}
            _ => best = Some((uc, vc, residual)),
        }
    }
    best
}

/// Échantillonne une grille en linéaire prémultiplié, centres de pixels à
/// `(i + 0.5, j + 0.5)`. Hors bornes/grille → transparent.
fn sample_linear(grid: &TileGrid, x: f64, y: f64) -> LinRgba {
    if !x.is_finite() || !y.is_finite() {
        return LinRgba::TRANSPARENT;
    }
    let snap = |value: f64| -> f64 {
        let nearest = value.round();
        if (value - nearest).abs() < 1.0e-9 {
            nearest
        } else {
            value
        }
    };
    let sx = snap(x - 0.5);
    let sy = snap(y - 0.5);
    let x0 = sx.floor();
    let y0 = sy.floor();
    if !x0.is_finite()
        || !y0.is_finite()
        || x0 < i32::MIN as f64
        || x0 > i32::MAX as f64
        || y0 < i32::MIN as f64
        || y0 > i32::MAX as f64
    {
        return LinRgba::TRANSPARENT;
    }
    let x0 = x0 as i32;
    let y0 = y0 as i32;
    let tx = (sx - x0 as f64).clamp(0.0, 1.0);
    let ty = (sy - y0 as f64).clamp(0.0, 1.0);
    let x1 = x0.saturating_add(1);
    let y1 = y0.saturating_add(1);
    let weights = [
        ((1.0 - tx) * (1.0 - ty)) as f32,
        (tx * (1.0 - ty)) as f32,
        ((1.0 - tx) * ty) as f32,
        (tx * ty) as f32,
    ];
    let total: f32 = weights.iter().sum();
    let scale = if total > 0.0 && total.is_finite() {
        1.0 / total
    } else {
        0.0
    };
    let samples = [
        (grid.get(x0, y0), weights[0] * scale),
        (grid.get(x1, y0), weights[1] * scale),
        (grid.get(x0, y1), weights[2] * scale),
        (grid.get(x1, y1), weights[3] * scale),
    ];
    let mut out = LinRgba::TRANSPARENT;
    for (pixel, weight) in samples {
        if weight <= 0.0 {
            continue;
        }
        let linear = pixel.to_linear_premultiplied();
        out.r += linear.r * weight;
        out.g += linear.g * weight;
        out.b += linear.b * weight;
        out.a += linear.a * weight;
    }
    out
}

/// Applique la grille de contrôle `points` (9 points ligne par ligne, en
/// coordonnées locales du calque) au contenu `base` borné par `bounds`.
///
/// Retourne `None` lorsque la grille est l'identité ou que rien n'est
/// exploitable (aucune mutation à propager).
pub(crate) fn warp_raster_mesh(
    base: &TileGrid,
    bounds: Rect,
    points: &[(f32, f32)],
    selection: Option<&TileGrid>,
) -> Option<TileGrid> {
    if bounds.is_empty() || points.len() != 9 {
        return None;
    }
    let mut mesh = [(0.0f64, 0.0f64); 9];
    for (slot, point) in mesh.iter_mut().zip(points.iter()) {
        if !point.0.is_finite() || !point.1.is_finite() {
            return None;
        }
        slot.0 = point.0 as f64;
        slot.1 = point.1 as f64;
    }

    // Détection exacte de la grille initiale régulière : aucune copie ni
    // rééchantillonnage inutile.
    let width = bounds.width as f64;
    let height = bounds.height as f64;
    let mut identity = true;
    for row in 0..3 {
        for col in 0..3 {
            let expected_x = bounds.x as f64 + width * (col as f64 / 2.0);
            let expected_y = bounds.y as f64 + height * (row as f64 / 2.0);
            let point = mesh[row * 3 + col];
            if (point.0 - expected_x).abs() > 1.0e-4 || (point.1 - expected_y).abs() > 1.0e-4 {
                identity = false;
                break;
            }
        }
        if !identity {
            break;
        }
    }
    if identity {
        return None;
    }

    let mut min_x = f64::INFINITY;
    let mut min_y = f64::INFINITY;
    let mut max_x = f64::NEG_INFINITY;
    let mut max_y = f64::NEG_INFINITY;
    for point in mesh {
        min_x = min_x.min(point.0);
        max_x = max_x.max(point.0);
        min_y = min_y.min(point.1);
        max_y = max_y.max(point.1);
    }
    if !min_x.is_finite() || !min_y.is_finite() || !max_x.is_finite() || !max_y.is_finite() {
        return None;
    }
    let dest_x0 = (min_x - 2.0).floor().clamp(-COORD_LIMIT, COORD_LIMIT) as i64 as i32;
    let dest_y0 = (min_y - 2.0).floor().clamp(-COORD_LIMIT, COORD_LIMIT) as i64 as i32;
    let dest_x1 = (max_x + 2.0).ceil().clamp(-COORD_LIMIT, COORD_LIMIT) as i64 as i32;
    let dest_y1 = (max_y + 2.0).ceil().clamp(-COORD_LIMIT, COORD_LIMIT) as i64 as i32;
    let dest = Rect::new(
        dest_x0,
        dest_y0,
        dest_x1.saturating_sub(dest_x0),
        dest_y1.saturating_sub(dest_y0),
    );
    if dest.is_empty() {
        return None;
    }

    let area = if selection.is_some() {
        bounds.union(&dest)
    } else {
        dest
    };
    let area_pixels = area.area();
    if area_pixels <= 0 || area_pixels > MAX_WARP_PIXELS {
        return None;
    }

    // Empreintes des quatre cellules pour écarter rapidement les pixels hors
    // de leur quadrilatère.
    let mut cell_boxes = [(0.0f64, 0.0f64, 0.0f64, 0.0f64); 4];
    for cell_r in 0..2 {
        for cell_c in 0..2 {
            let idx = cell_r * 2 + cell_c;
            let corners = [
                mesh[cell_r * 3 + cell_c],
                mesh[cell_r * 3 + cell_c + 1],
                mesh[(cell_r + 1) * 3 + cell_c],
                mesh[(cell_r + 1) * 3 + cell_c + 1],
            ];
            let mut bx0 = f64::INFINITY;
            let mut by0 = f64::INFINITY;
            let mut bx1 = f64::NEG_INFINITY;
            let mut by1 = f64::NEG_INFINITY;
            for (x, y) in corners {
                bx0 = bx0.min(x);
                by0 = by0.min(y);
                bx1 = bx1.max(x);
                by1 = by1.max(y);
            }
            cell_boxes[idx] = (bx0, by0, bx1, by1);
        }
    }

    let mut output = TileGrid::new_unbounded();

    for y in area.y..area.bottom() {
        let qy = y as f64 + 0.5;
        for x in area.x..area.right() {
            let qx = x as f64 + 0.5;
            // Recherche dans les cellules dont la boîte englobante contient q.
            let mut found: Option<(f64, f64)> = None;
            'cells: for cell_r in 0..2 {
                for cell_c in 0..2 {
                    let (bx0, by0, bx1, by1) = cell_boxes[cell_r * 2 + cell_c];
                    if qx < bx0 - 1.0e-6
                        || qx > bx1 + 1.0e-6
                        || qy < by0 - 1.0e-6
                        || qy > by1 + 1.0e-6
                    {
                        continue;
                    }
                    let p00 = mesh[cell_r * 3 + cell_c];
                    let p01 = mesh[cell_r * 3 + cell_c + 1];
                    let p10 = mesh[(cell_r + 1) * 3 + cell_c];
                    let p11 = mesh[(cell_r + 1) * 3 + cell_c + 1];
                    if let Some((u, v, _residual)) = inverse_bilinear((qx, qy), p00, p01, p10, p11)
                    {
                        let global_u = (cell_c as f64 + u) * 0.5;
                        let global_v = (cell_r as f64 + v) * 0.5;
                        found = Some((global_u, global_v));
                        break 'cells;
                    }
                }
            }
            let warped = match found {
                Some((u, v)) => {
                    let sx = bounds.x as f64 + u * width;
                    let sy = bounds.y as f64 + v * height;
                    Rgba8::from_linear_premultiplied(sample_linear(base, sx, sy))
                }
                None => Rgba8::TRANSPARENT,
            };

            let next = match selection {
                Some(mask) => {
                    let coverage = mask.get(x, y).r;
                    if coverage == 0 {
                        // Hors sélection, la base est conservée telle quelle.
                        base.get(x, y)
                    } else if coverage == 255 {
                        warped
                    } else {
                        let w = coverage as f32 / 255.0;
                        let base_pixel = base.get(x, y);
                        let dst = base_pixel.to_linear_premultiplied();
                        let src = warped.to_linear_premultiplied();
                        let blended = LinRgba {
                            r: dst.r + (src.r - dst.r) * w,
                            g: dst.g + (src.g - dst.g) * w,
                            b: dst.b + (src.b - dst.b) * w,
                            a: dst.a + (src.a - dst.a) * w,
                        };
                        Rgba8::from_linear_premultiplied(blended)
                    }
                }
                None => warped,
            };
            if next.a != 0 {
                output.set(x, y, next);
            }
        }
    }

    if output.is_empty() {
        // Une déformation qui rend tout transparent reste une mutation utile.
        let mut empty = TileGrid::new_unbounded();
        empty.set_content_bounds(None);
        Some(empty)
    } else {
        Some(output)
    }
}
