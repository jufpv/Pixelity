//! Géométrie 2D et découpe de tracés utilisées par les commandes de session.

use pixelity_core::Vec2;

/// Découpe un polygone (déjà en coordonnées monde) contre un rectangle
/// aligné sur les axes (Sutherland-Hodgman). Les arêtes de coupure sont des
/// segments droits le long des bords du rectangle.
pub(crate) fn clip_polygon_to_rect(
    points: &[Vec2],
    min_x: f32,
    min_y: f32,
    max_x: f32,
    max_y: f32,
) -> Vec<Vec2> {
    if points.is_empty() {
        return Vec::new();
    }
    let clip_edge = |input: &[Vec2],
                     inside: &dyn Fn(Vec2) -> bool,
                     intersect: &dyn Fn(Vec2, Vec2) -> Vec2|
     -> Vec<Vec2> {
        let mut output = Vec::new();
        if input.is_empty() {
            return output;
        }
        let mut previous = *input.last().expect("polygone non vide");
        let mut previous_inside = inside(previous);
        for &current in input {
            let current_inside = inside(current);
            if current_inside {
                if !previous_inside {
                    output.push(intersect(previous, current));
                }
                output.push(current);
            } else if previous_inside {
                output.push(intersect(previous, current));
            }
            previous = current;
            previous_inside = current_inside;
        }
        output
    };
    let mut polygon = points.to_vec();
    polygon = clip_edge(&polygon, &|p| p.x >= min_x, &|a, b| {
        intersect_vertical(a, b, min_x)
    });
    polygon = clip_edge(&polygon, &|p| p.x <= max_x, &|a, b| {
        intersect_vertical(a, b, max_x)
    });
    polygon = clip_edge(&polygon, &|p| p.y >= min_y, &|a, b| {
        intersect_horizontal(a, b, min_y)
    });
    polygon = clip_edge(&polygon, &|p| p.y <= max_y, &|a, b| {
        intersect_horizontal(a, b, max_y)
    });
    polygon
}

fn intersect_vertical(a: Vec2, b: Vec2, x: f32) -> Vec2 {
    let dx = b.x - a.x;
    if dx.abs() <= 1e-9 {
        return Vec2::new(x, a.y);
    }
    let t = ((x - a.x) / dx).clamp(0.0, 1.0);
    Vec2::new(x, a.y + (b.y - a.y) * t)
}

fn intersect_horizontal(a: Vec2, b: Vec2, y: f32) -> Vec2 {
    let dy = b.y - a.y;
    if dy.abs() <= 1e-9 {
        return Vec2::new(a.x, y);
    }
    let t = ((y - a.y) / dy).clamp(0.0, 1.0);
    Vec2::new(a.x + (b.x - a.x) * t, y)
}

pub(crate) fn clean_polygon(points: Vec<Vec2>) -> Vec<Vec2> {
    let mut output: Vec<Vec2> = Vec::with_capacity(points.len());
    for point in points {
        if !point.is_finite() {
            continue;
        }
        if output
            .last()
            .is_none_or(|last| last.sub(point).length() > 1e-4)
        {
            output.push(point);
        }
    }
    if output.len() > 1
        && output
            .first()
            .zip(output.last())
            .is_some_and(|(first, last)| first.sub(*last).length() <= 1e-4)
    {
        output.pop();
    }
    output
}

fn clip_segment_to_rect(
    a: Vec2,
    b: Vec2,
    min_x: f32,
    min_y: f32,
    max_x: f32,
    max_y: f32,
) -> Option<(Vec2, Vec2)> {
    let dx = b.x - a.x;
    let dy = b.y - a.y;
    let mut t0 = 0.0_f32;
    let mut t1 = 1.0_f32;
    let p = [-dx, dx, -dy, dy];
    let q = [a.x - min_x, max_x - a.x, a.y - min_y, max_y - a.y];
    for i in 0..4 {
        if p[i].abs() <= 1e-9 {
            if q[i] < 0.0 {
                return None;
            }
        } else {
            let r = q[i] / p[i];
            if p[i] < 0.0 {
                if r > t1 {
                    return None;
                }
                if r > t0 {
                    t0 = r;
                }
            } else {
                if r < t0 {
                    return None;
                }
                if r < t1 {
                    t1 = r;
                }
            }
        }
    }
    if t0 > t1 {
        return None;
    }
    Some((
        Vec2::new(a.x + t0 * dx, a.y + t0 * dy),
        Vec2::new(a.x + t1 * dx, a.y + t1 * dy),
    ))
}

pub(crate) fn clip_polyline_to_rect(
    points: &[Vec2],
    min_x: f32,
    min_y: f32,
    max_x: f32,
    max_y: f32,
) -> Vec<Vec<Vec2>> {
    let mut result: Vec<Vec<Vec2>> = Vec::new();
    let mut current: Vec<Vec2> = Vec::new();
    let flush = |current: &mut Vec<Vec2>, result: &mut Vec<Vec<Vec2>>| {
        if current.len() >= 2 {
            result.push(std::mem::take(current));
        } else {
            current.clear();
        }
    };
    for pair in points.windows(2) {
        match clip_segment_to_rect(pair[0], pair[1], min_x, min_y, max_x, max_y) {
            Some((start, end)) => {
                if !current.is_empty()
                    && current
                        .last()
                        .is_some_and(|last| last.sub(start).length() <= 1e-3)
                {
                    if current
                        .last()
                        .is_some_and(|last| last.sub(end).length() > 1e-4)
                    {
                        current.push(end);
                    }
                } else {
                    flush(&mut current, &mut result);
                    current.push(start);
                    if start.sub(end).length() > 1e-4 {
                        current.push(end);
                    }
                }
            }
            None => flush(&mut current, &mut result),
        }
    }
    flush(&mut current, &mut result);
    result
}

/// Point milieu d'un segment de courbe entre deux nœuds (même formule que
/// l'édition de nœuds Dart).
pub(crate) fn evaluate_node_segment(
    from: &pixelity_core::PathNode,
    to: &pixelity_core::PathNode,
) -> Vec2 {
    let p0 = from.point;
    let p3 = to.point;
    let c1 = match from.out_handle {
        Some(handle) => Vec2::new(p0.x + handle.x, p0.y + handle.y),
        None => p0,
    };
    let c2 = match to.in_handle {
        Some(handle) => Vec2::new(p3.x + handle.x, p3.y + handle.y),
        None => p3,
    };
    // De Casteljau à t = 0.5 : B(0.5) = (P0 + 3P1 + 3P2 + P3) / 8
    Vec2::new(
        (p0.x + 3.0 * c1.x + 3.0 * c2.x + p3.x) / 8.0,
        (p0.y + 3.0 * c1.y + 3.0 * c2.y + p3.y) / 8.0,
    )
}
