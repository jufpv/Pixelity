//! Garde-fous structurels : toutes les mutations pixel de la session passent
//! par le résolveur unique `PixelResolver` et aucun algorithme raster n'est
//! dupliqué dans `session.rs`.

use std::fs;
use std::path::Path;

#[test]
fn la_session_delegue_toutes_les_actions_pixel_au_resolveur_unique() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/session.rs");
    let source = fs::read_to_string(&path).expect("session.rs lisible");
    let production = source
        .split("#[cfg(test)]\nmod tests")
        .next()
        .expect("partie production");

    for expected in [
        "PixelResolver::begin_stroke",
        "PixelResolver::crop_raster_layer",
        "PixelResolver::crop_mask_layer",
        "PixelResolver::transform_selection_mask",
        "PixelResolver::resample_coverage_grid",
        "PixelResolver::rasterize_effects",
        "PixelResolver::background_mask",
        "PixelResolver::super_resolution_raster",
        "PixelResolver::compose_source_grid",
        "PixelResolver::filled_grid",
    ] {
        assert!(
            production.contains(expected),
            "la session doit utiliser {expected}"
        );
    }

    for forbidden in [
        "enum StrokeEngine",
        "PaintStroke::new_unbounded",
        "RetouchStroke::new_unbounded",
        "apply_effect_stack(",
        "background_mask_with_options(",
        "super_resolution_grid(",
        "fn resample_coverage_grid(",
        "fn grid_from_frame(",
        "fn filled_tile_grid(",
        "Tile::transparent()",
    ] {
        assert!(
            !production.contains(forbidden),
            "algorithme pixel dupliqué dans la session : {forbidden}"
        );
    }
}
