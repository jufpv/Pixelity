//! Opérations booléennes raster et silhouettes alpha (M7 étendu Pixel).

use pixelity_core::raster::blend_pixel;
use pixelity_core::{Affine, BooleanOp, PixelResolver, Rgba8, TileGrid};

fn grid_with_rect(
    width: u32,
    height: u32,
    x0: i32,
    y0: i32,
    x1: i32,
    y1: i32,
    color: Rgba8,
) -> TileGrid {
    let mut grid = TileGrid::new(width, height);
    for y in y0..y1 {
        for x in x0..x1 {
            grid.set(x, y, color);
        }
    }
    grid
}

#[test]
fn combine_boolean_grids_applique_les_quatre_operations_sur_alpha_et_couleur_base() {
    let red = Rgba8::new(255, 0, 0, 255);
    let blue = Rgba8::new(0, 0, 255, 255);
    let base = grid_with_rect(4, 4, 0, 0, 2, 2, red);
    let operand = grid_with_rect(4, 4, 1, 1, 3, 3, blue);

    let union = PixelResolver::combine_boolean_grids(&base, &operand, BooleanOp::Union);
    assert_eq!(union.get(0, 0), red);
    assert_eq!(
        union.get(1, 1),
        Rgba8::new(0, 0, 255, 255),
        "zone commune : le calque du dessus reste visuellement au-dessus"
    );
    assert_eq!(union.get(2, 2), blue, "zone propre à l'opérande");
    assert_eq!(union.get(3, 3).a, 0);

    let subtract = PixelResolver::combine_boolean_grids(&base, &operand, BooleanOp::Subtract);
    assert_eq!(subtract.get(0, 0), red);
    assert_eq!(subtract.get(1, 1).a, 0);
    assert_eq!(subtract.get(2, 2).a, 0);

    let intersect = PixelResolver::combine_boolean_grids(&base, &operand, BooleanOp::Intersect);
    assert_eq!(intersect.get(1, 1), Rgba8::new(0, 0, 255, 255));
    assert_eq!(intersect.get(0, 0).a, 0);
    assert_eq!(intersect.get(2, 2).a, 0);

    let exclude = PixelResolver::combine_boolean_grids(&base, &operand, BooleanOp::Exclude);
    assert_eq!(exclude.get(0, 0), red);
    assert_eq!(exclude.get(1, 1).a, 0);
    assert_eq!(exclude.get(2, 2), blue);
}

#[test]
fn combine_boolean_grids_alpha_fractionnaire_et_exclusion() {
    let mut base = TileGrid::new(1, 1);
    base.set(0, 0, Rgba8::new(200, 10, 20, 128));
    let mut operand = TileGrid::new(1, 1);
    operand.set(0, 0, Rgba8::new(10, 20, 200, 200));

    let visual = blend_pixel(base.get(0, 0), operand.get(0, 0));
    let exclude = PixelResolver::combine_boolean_grids(&base, &operand, BooleanOp::Exclude);
    let pixel = exclude.get(0, 0);
    assert_eq!(pixel.a, 72);
    assert_eq!((pixel.r, pixel.g, pixel.b), (visual.r, visual.g, visual.b));

    let intersect = PixelResolver::combine_boolean_grids(&base, &operand, BooleanOp::Intersect);
    let pixel = intersect.get(0, 0);
    assert_eq!(pixel.a, 100);
    assert_eq!((pixel.r, pixel.g, pixel.b), (visual.r, visual.g, visual.b));

    let subtract = PixelResolver::combine_boolean_grids(&base, &operand, BooleanOp::Subtract);
    let pixel = subtract.get(0, 0);
    assert_eq!(pixel.a, 28);
    assert_eq!((pixel.r, pixel.g, pixel.b), (200, 10, 20));
}

#[test]
fn transform_raster_grid_translate_et_alpha_outline_suit_la_silhouette() {
    let red = Rgba8::new(220, 40, 30, 255);
    let source = grid_with_rect(8, 8, 1, 1, 3, 3, red);
    let moved = PixelResolver::transform_raster_grid(&source, Affine::translation(5.0, 7.0));
    assert_eq!(moved.get(6, 8), red);
    assert_eq!(moved.get(2, 2).a, 0);

    let contours = PixelResolver::alpha_outline(&moved);
    assert_eq!(contours.len(), 1);
    let xs: Vec<f32> = contours[0].iter().map(|p| p.x).collect();
    let ys: Vec<f32> = contours[0].iter().map(|p| p.y).collect();
    assert!((xs.iter().copied().fold(f32::INFINITY, f32::min) - 6.0).abs() < 0.01);
    assert!((xs.iter().copied().fold(f32::NEG_INFINITY, f32::max) - 8.0).abs() < 0.01);
    assert!((ys.iter().copied().fold(f32::INFINITY, f32::min) - 8.0).abs() < 0.01);
    assert!((ys.iter().copied().fold(f32::NEG_INFINITY, f32::max) - 10.0).abs() < 0.01);
}
