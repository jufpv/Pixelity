//! Résolveur unique des actions pixel : partage COW, sparse, rognage et
//! rééchantillonnage déterministes.

use std::sync::Arc;

use pixelity_core::{
    selection, Affine, BrushSettings, Frame, PaintStrokeRequest, PixelResolver, PixelStrokeRequest,
    PointerSample, Rect, Rgba8, TileGrid, TileId, TILE_SIZE,
};

#[test]
fn grille_remplie_partage_la_meme_tuile() {
    let white = Rgba8::WHITE;
    let grid = PixelResolver::filled_grid(600, 300, white);
    assert_eq!(grid.tile_count(), 3 * 2);
    let first = grid
        .iter_tiles()
        .next()
        .map(|(_, tile)| Arc::clone(tile))
        .expect("tuile");
    for (_, tile) in grid.iter_tiles() {
        assert!(Arc::ptr_eq(&first, tile), "une seule allocation de tuile");
    }
    assert_eq!(grid.get(0, 0), white);
    assert_eq!(grid.get(599, 299), white);
}

#[test]
fn grid_from_frame_est_sparse_et_fidele() {
    let mut pixels = vec![0u8; 300 * 300 * 4];
    let set = |pixels: &mut Vec<u8>, x: usize, y: usize, color: Rgba8| {
        let offset = (y * 300 + x) * 4;
        pixels[offset..offset + 4].copy_from_slice(&[color.r, color.g, color.b, color.a]);
    };
    set(&mut pixels, 0, 0, Rgba8::rgb(255, 0, 0));
    set(&mut pixels, 260, 10, Rgba8::rgb(0, 255, 0));
    let frame = Frame {
        width: 300,
        height: 300,
        pixels,
        revision: 1,
    };
    let grid = PixelResolver::grid_from_frame(&frame);
    assert_eq!(grid.tile_count(), 2, "tuiles transparentes non stockées");
    assert_eq!(grid.get(0, 0), Rgba8::rgb(255, 0, 0));
    assert_eq!(grid.get(260, 10), Rgba8::rgb(0, 255, 0));
    assert_eq!(grid.get(100, 100), Rgba8::TRANSPARENT);

    let invalid = Frame {
        width: 10,
        height: 10,
        pixels: Vec::new(),
        revision: 1,
    };
    assert!(PixelResolver::grid_from_frame(&invalid).is_empty());
}

#[test]
fn geste_pinceau_partage_les_tuiles_non_touchees() {
    let mut base = TileGrid::new_unbounded();
    let far_color = Rgba8::rgb(0, 255, 0);
    base.set(10, 10, Rgba8::rgb(0, 0, 255));
    let (far_x, far_y) = ((2 * TILE_SIZE) as i32 + 5, (2 * TILE_SIZE) as i32 + 5);
    base.set(far_x, far_y, far_color);
    let base = Arc::new(base);
    let far_id = TileId::of_pixel(far_x as u32, far_y as u32);
    let base_far = base
        .iter_tiles()
        .find(|(id, _)| *id == far_id)
        .map(|(_, tile)| Arc::clone(tile))
        .expect("tuile éloignée");

    let settings = BrushSettings {
        size: 8.0,
        hardness: 1.0,
        opacity: 1.0,
        flow: 1.0,
        spacing: 0.2,
        pressure_sensitivity: 0.0,
        smoothing: 0.0,
        ..BrushSettings::default()
    };
    let request = PixelStrokeRequest::Paint(PaintStrokeRequest {
        settings,
        color: Rgba8::rgb(255, 0, 0),
        selection: None,
    });
    let sample = |x, y| PointerSample {
        x,
        y,
        pressure: 1.0,
        tilt_x: 0.0,
        tilt_y: 0.0,
    };
    let (mut session, dirty_begin) =
        PixelResolver::begin_stroke(Some(Arc::clone(&base)), request, sample(10.0, 10.0));
    let dirty_update = session.update(sample(16.0, 10.0));
    let dirty_finish = session.finish();
    assert!(
        dirty_begin.union(&dirty_update).union(&dirty_finish).area() < 100 * 100,
        "la zone sale d'un petit trait reste locale"
    );
    assert_eq!(base.get(10, 10), Rgba8::rgb(0, 0, 255), "base immuable");
    assert_eq!(session.target().get(far_x, far_y), far_color);
    let target_far = session
        .target()
        .iter_tiles()
        .find(|(id, _)| *id == far_id)
        .map(|(_, tile)| Arc::clone(tile))
        .expect("tuile éloignée");
    assert!(
        Arc::ptr_eq(&base_far, &target_far),
        "les tuiles non touchées restent partagées"
    );
    assert!(
        session.target().get(10, 10).a > 0,
        "le trait a peint le pixel cible"
    );
    assert_eq!(session.base().get(10, 10), Rgba8::rgb(0, 0, 255));
}

#[test]
fn transformation_de_selection_identite_sans_copie() {
    let mask = Arc::new(PixelResolver::filled_grid(64, 64, Rgba8::WHITE));
    let same = PixelResolver::transform_selection_mask(&mask, 64, 64, Affine::IDENTITY);
    assert!(Arc::ptr_eq(&mask, &same));

    let translated =
        PixelResolver::transform_selection_mask(&mask, 64, 64, Affine::translation(4.0, 6.0));
    assert!(!Arc::ptr_eq(&mask, &translated));
    assert_eq!(translated.get(0, 0), Rgba8::WHITE);
    assert_eq!(translated.get(-4, 0), Rgba8::WHITE);
    assert_eq!(translated.get(60, 0), Rgba8::TRANSPARENT);
    let _ = selection::summary(&translated);
}

#[test]
fn rognage_raster_et_masque_respectent_la_fenetre() {
    let mut grid = TileGrid::new_unbounded();
    grid.set(5, 5, Rgba8::rgb(255, 0, 0));
    grid.set(30, 5, Rgba8::rgb(0, 255, 0));
    let cropped =
        PixelResolver::crop_raster_layer(&grid, Affine::IDENTITY, Rect::new(0, 0, 20, 20));
    assert_eq!(cropped.get(5, 5), Rgba8::rgb(255, 0, 0));
    assert_eq!(cropped.get(30, 5), Rgba8::TRANSPARENT);
    assert_eq!(cropped.content_rect(), Rect::new(5, 5, 1, 1));

    let (mask, local_rect) =
        PixelResolver::crop_mask_layer(None, 32, 32, Affine::IDENTITY, Rect::new(0, 0, 10, 8));
    assert_eq!(local_rect, Rect::new(0, 0, 10, 8));
    assert_eq!(mask.get(5, 5), Rgba8::WHITE);
    assert_eq!(mask.get(15, 15), Rgba8::TRANSPARENT);
}

#[test]
fn reechantillonnage_de_couverture_est_deterministe() {
    let source = TileGrid::from_fn(2, 2, |x, y| {
        if x == 0 && y == 0 {
            Rgba8::WHITE
        } else {
            Rgba8::TRANSPARENT
        }
    });
    let same = PixelResolver::resample_coverage_grid(&source, 2, 2, 2, 2);
    assert_eq!(same, source);
    let doubled = PixelResolver::resample_coverage_grid(&source, 2, 2, 4, 4);
    assert_eq!(doubled.width(), 4);
    assert_eq!(doubled.height(), 4);
    assert_eq!(doubled.get(0, 0), Rgba8::WHITE);
    assert!(doubled.get(1, 1).r > 0 && doubled.get(1, 1).r < 255);
    assert_eq!(doubled.get(3, 3), Rgba8::TRANSPARENT);
}
