//! Déformation raster par grille 3×3 : déterminisme, coins, centre,
//! prémultiplication et sélection.

use pixelity_core::{PixelResolver, RasterWarpRequest, Rect, Rgba8, TileGrid};

fn regular_points(x: f32, y: f32, width: f32, height: f32) -> Vec<(f32, f32)> {
    let mut points = Vec::with_capacity(9);
    for row in 0..3 {
        for col in 0..3 {
            points.push((x + width * col as f32 / 2.0, y + height * row as f32 / 2.0));
        }
    }
    points
}

fn solid(width: u32, height: u32, color: Rgba8) -> TileGrid {
    TileGrid::from_fn(width, height, |_, _| color)
}

fn patterned(width: u32, height: u32) -> TileGrid {
    TileGrid::from_fn(width, height, |x, y| {
        Rgba8::new(
            (x * 17 % 256) as u8,
            (y * 29 % 256) as u8,
            ((x + y) * 13 % 256) as u8,
            255,
        )
    })
}

#[test]
fn grille_identique_est_un_noop() {
    let base = patterned(16, 16);
    let request = RasterWarpRequest {
        bounds: Rect::new(0, 0, 16, 16),
        points: regular_points(0.0, 0.0, 16.0, 16.0),
        selection: None,
    };
    assert!(PixelResolver::warp_raster_layer(&base, &request).is_none());
}

#[test]
fn coin_deplace_deforme_le_contenu_de_facon_deterministe() {
    let base = solid(32, 32, Rgba8::WHITE);
    let snapshot = base.clone();
    let mut points = regular_points(0.0, 0.0, 32.0, 32.0);
    // Coin haut-gauche déplacé vers (6, 0) : la zone hors quadrilatère
    // devient transparente et le contenu se décale.
    points[0] = (6.0, 0.0);
    let request = RasterWarpRequest {
        bounds: Rect::new(0, 0, 32, 32),
        points,
        selection: None,
    };
    let first = PixelResolver::warp_raster_layer(&base, &request).expect("déformation");
    let second = PixelResolver::warp_raster_layer(&base, &request).expect("déformation");
    assert_eq!(first, second, "déterminisme bit à bit");
    assert_eq!(base, snapshot, "la base reste immuable");
    assert_eq!(first.get(0, 0).a, 0, "coin déplacé hors empreinte");
    assert_eq!(first.get(31, 0).a, 255, "coin opposé reste couvert");
    assert_eq!(first.get(16, 16).a, 255, "centre reste couvert");
}

#[test]
fn centre_deplace_deforme_le_centre_sans_perdre_les_coins() {
    let base = patterned(24, 24);
    let mut points = regular_points(0.0, 0.0, 24.0, 24.0);
    points[4] = (15.0, 12.0);
    let request = RasterWarpRequest {
        bounds: Rect::new(0, 0, 24, 24),
        points,
        selection: None,
    };
    let warped = PixelResolver::warp_raster_layer(&base, &request).expect("déformation");
    let mut differences = 0;
    for y in 0..24 {
        for x in 0..24 {
            if warped.get(x, y) != base.get(x, y) {
                differences += 1;
            }
        }
    }
    assert!(
        differences > 10,
        "le déplacement du centre doit modifier la zone centrale ({differences})"
    );
    assert!(warped.get(0, 0).a >= 250, "coin haut-gauche reste opaque");
    assert!(warped.get(23, 23).a >= 250, "coin bas-droite reste opaque");
}

#[test]
fn selection_hors_masque_conserve_la_base() {
    let base = patterned(16, 16);
    let selection = TileGrid::from_fn(16, 16, |x, _| {
        if x < 8 {
            Rgba8::new(255, 255, 255, 255)
        } else {
            Rgba8::TRANSPARENT
        }
    });
    let mut points = regular_points(0.0, 0.0, 16.0, 16.0);
    points[0] = (3.0, 0.0);
    let request = RasterWarpRequest {
        bounds: Rect::new(0, 0, 16, 16),
        points,
        selection: Some(std::sync::Arc::new(selection)),
    };
    let warped = PixelResolver::warp_raster_layer(&base, &request).expect("déformation");
    for y in 0..16 {
        for x in 8..16 {
            assert_eq!(
                warped.get(x, y),
                base.get(x, y),
                "hors sélection ({x},{y}) doit rester identique"
            );
        }
    }
    let mut changed_inside = false;
    for y in 0..16 {
        for x in 0..8 {
            if warped.get(x, y) != base.get(x, y) {
                changed_inside = true;
            }
        }
    }
    assert!(changed_inside, "la zone sélectionnée doit être déformée");
}

#[test]
fn requetes_invalides_sont_ignorees() {
    let base = solid(8, 8, Rgba8::WHITE);
    let mut points = regular_points(0.0, 0.0, 8.0, 8.0);
    let mut request = RasterWarpRequest {
        bounds: Rect::new(0, 0, 8, 8),
        points: points.clone(),
        selection: None,
    };
    request.points.pop();
    assert!(PixelResolver::warp_raster_layer(&base, &request).is_none());
    points[0] = (f32::NAN, 0.0);
    let invalid = RasterWarpRequest {
        bounds: Rect::new(0, 0, 8, 8),
        points,
        selection: None,
    };
    assert!(PixelResolver::warp_raster_layer(&base, &invalid).is_none());
}
