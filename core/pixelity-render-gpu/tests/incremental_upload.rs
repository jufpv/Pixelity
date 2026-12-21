//! Tests headless des uploads incrémentaux de textures de calques/masques :
//! une nouvelle `Arc<TileGrid>` partageant des tuiles inchangées avec la
//! précédente ne ré-uploade que les rectangles de tuiles modifiés ou retirés.

use std::sync::Arc;

use pixelity_app::ports::{Frame, Renderer};
use pixelity_core::{ContentMap, DocModel, Layer, LayerKind, Rgba8, TileGrid, TileId, TILE_SIZE};
use pixelity_render_cpu::CpuRenderer;
use pixelity_render_gpu::GpuRenderer;

fn gpu_or_skip() -> Option<GpuRenderer> {
    match GpuRenderer::new() {
        Ok(renderer) => Some(renderer),
        Err(error) if error.is_unavailable() => {
            eprintln!("SKIP test GPU : aucun adaptateur headless ({error})");
            None
        }
        Err(error) => panic!("initialisation GPU inattendue : {error}"),
    }
}

fn frame_pixel(frame: &Frame, x: u32, y: u32) -> Rgba8 {
    let offset = ((y * frame.width + x) as usize) * 4;
    let p = &frame.pixels;
    Rgba8::new(p[offset], p[offset + 1], p[offset + 2], p[offset + 3])
}

fn assert_close(actual: Rgba8, expected: Rgba8, context: &str) {
    for (label, a, b) in [
        ("r", actual.r, expected.r),
        ("g", actual.g, expected.g),
        ("b", actual.b, expected.b),
        ("a", actual.a, expected.a),
    ] {
        assert!(
            (a as i32 - b as i32).abs() <= 3,
            "{context} : canal {label} {a} != {b} (attendu {expected:?}, obtenu {actual:?})"
        );
    }
}

fn assert_cpu_parity(doc: &DocModel, actual: &Frame, context: &str) {
    let expected = CpuRenderer::new()
        .render_document(doc)
        .expect("frame CPU de référence");
    assert_eq!(expected.width, actual.width, "{context} : largeur");
    assert_eq!(expected.height, actual.height, "{context} : hauteur");
    let mut max_channel = 0i32;
    for (left, right) in expected
        .pixels
        .chunks_exact(4)
        .zip(actual.pixels.chunks_exact(4))
    {
        for channel in 0..4 {
            max_channel = max_channel.max((left[channel] as i32 - right[channel] as i32).abs());
        }
    }
    assert!(
        max_channel <= 3,
        "{context} : écart canal max CPU/GPU {max_channel} > 3"
    );
}

fn raster_layer(id: &str) -> Layer {
    Layer::new(id, id, LayerKind::Raster)
}

fn doc_with_content(width: u32, height: u32, id: &str, grid: Arc<TileGrid>, rev: u64) -> DocModel {
    let mut content = ContentMap::new();
    content.set_raster(id, grid);
    DocModel::from_layers(width, height, &[raster_layer(id)], &content, rev)
}

#[test]
fn stroke_incremental_updates_only_changed_tiles() {
    let Some(mut renderer) = gpu_or_skip() else {
        return;
    };
    let (width, height) = (600, 300);
    let base = Arc::new(TileGrid::from_fn(width, height, |x, y| {
        Rgba8::new((x % 256) as u8, (y % 256) as u8, 100, 255)
    }));

    // Première frame : un seul upload complet du contenu du calque.
    let doc0 = doc_with_content(width, height, "paint", Arc::clone(&base), 1);
    let frame0 = renderer.render_document(&doc0).expect("frame initiale");
    assert_cpu_parity(&doc0, &frame0, "frame initiale");
    assert_eq!(renderer.texture_full_uploads(), 1);
    assert_eq!(renderer.texture_incremental_updates(), 0);
    assert_eq!(
        renderer.texture_uploaded_bytes(),
        u64::from(width) * u64::from(height) * 4
    );
    assert_eq!(renderer.texture_cache_entries(), 1);
    let after_initial = renderer.texture_uploaded_bytes();

    // Simule un échantillon de trait : nouvelle Arc<TileGrid> clonée (tuiles
    // partagées), un seul pixel modifié dans la tuile (1, 0).
    let mut stroke_one = (*base).clone();
    stroke_one.set(300, 100, Rgba8::rgb(250, 10, 20));
    let stroke_one = Arc::new(stroke_one);
    assert!(Arc::ptr_eq(
        base.tile(TileId::new(0, 0)).expect("tuile partagée"),
        stroke_one.tile(TileId::new(0, 0)).expect("tuile partagée")
    ));
    assert!(!Arc::ptr_eq(
        base.tile(TileId::new(1, 0)).expect("ancienne tuile"),
        stroke_one.tile(TileId::new(1, 0)).expect("nouvelle tuile")
    ));
    let doc1 = doc_with_content(width, height, "paint", Arc::clone(&stroke_one), 2);
    let frame1 = renderer.render_document(&doc1).expect("frame trait 1");
    assert_cpu_parity(&doc1, &frame1, "frame trait 1");
    assert_close(
        frame_pixel(&frame1, 300, 100),
        Rgba8::rgb(250, 10, 20),
        "pixel modifié du trait 1",
    );
    // Pixel inchangé d'une autre tuile : valeur conservée.
    assert_close(
        frame_pixel(&frame1, 20, 40),
        frame_pixel(&frame0, 20, 40),
        "pixel inchangé du trait 1",
    );
    assert_eq!(
        renderer.texture_full_uploads(),
        1,
        "pas de ré-upload complet pendant le trait"
    );
    assert_eq!(renderer.texture_incremental_updates(), 1);
    let tile_bytes = u64::from(TILE_SIZE) * u64::from(TILE_SIZE) * 4;
    assert_eq!(
        renderer.texture_uploaded_bytes(),
        after_initial + tile_bytes,
        "seule la tuile modifiée est uploadée"
    );
    assert_eq!(renderer.texture_cache_entries(), 1);
    let after_stroke_one = renderer.texture_uploaded_bytes();

    // Deuxième échantillon : autre tuile modifiée, l'ancienne reste partagée.
    let mut stroke_two = (*stroke_one).clone();
    stroke_two.set(20, 40, Rgba8::rgb(30, 220, 40));
    let stroke_two = Arc::new(stroke_two);
    assert!(Arc::ptr_eq(
        stroke_one.tile(TileId::new(1, 0)).expect("tuile partagée"),
        stroke_two.tile(TileId::new(1, 0)).expect("tuile partagée")
    ));
    let doc2 = doc_with_content(width, height, "paint", Arc::clone(&stroke_two), 3);
    let frame2 = renderer.render_document(&doc2).expect("frame trait 2");
    assert_cpu_parity(&doc2, &frame2, "frame trait 2");
    assert_close(
        frame_pixel(&frame2, 300, 100),
        Rgba8::rgb(250, 10, 20),
        "pixel conservé du trait 1",
    );
    assert_close(
        frame_pixel(&frame2, 20, 40),
        Rgba8::rgb(30, 220, 40),
        "pixel modifié du trait 2",
    );
    assert_eq!(renderer.texture_full_uploads(), 1);
    assert_eq!(renderer.texture_incremental_updates(), 2);
    assert_eq!(
        renderer.texture_uploaded_bytes(),
        after_stroke_one + tile_bytes
    );
    let after_stroke_two = renderer.texture_uploaded_bytes();

    // Tuile retirée : elle doit être effacée en transparent, en incrémental.
    let mut erased = (*stroke_two).clone();
    erased.remove_tile(TileId::new(2, 0));
    let erased = Arc::new(erased);
    let doc3 = doc_with_content(width, height, "paint", Arc::clone(&erased), 4);
    let frame3 = renderer.render_document(&doc3).expect("frame effacement");
    assert_cpu_parity(&doc3, &frame3, "frame effacement");
    let erased_pixel = frame_pixel(&frame3, 550, 50);
    assert_eq!(erased_pixel.a, 0, "tuile retirée effacée en transparent");
    // Tuile de bord (colonne 2) : largeur restante = 600 - 512 = 88, hauteur 256.
    let edge_bytes = 88u64 * 256 * 4;
    assert_eq!(renderer.texture_full_uploads(), 1);
    assert_eq!(renderer.texture_incremental_updates(), 3);
    assert_eq!(
        renderer.texture_uploaded_bytes(),
        after_stroke_two + edge_bytes
    );
    assert_eq!(renderer.texture_cache_entries(), 1);
}

#[test]
fn content_and_mask_incremental_updates_do_not_collide() {
    let Some(mut renderer) = gpu_or_skip() else {
        return;
    };
    let (width, height) = (300, 300);
    let content_grid = Arc::new(TileGrid::from_fn(width, height, |_, _| {
        Rgba8::rgb(200, 50, 50)
    }));
    let mask_grid = Arc::new(TileGrid::from_fn(width, height, |_, _| {
        Rgba8::rgb(255, 255, 255)
    }));
    let make_doc = |content: Arc<TileGrid>, mask: Arc<TileGrid>, rev: u64| -> DocModel {
        let mut map = ContentMap::new();
        map.set_raster("layer", content);
        map.set_mask("layer", mask);
        let layers = [raster_layer("layer")];
        // `LayerNode::mask` est alimenté depuis `ContentMap::set_mask`.
        DocModel::from_layers(width, height, &layers, &map, rev)
    };

    let doc0 = make_doc(Arc::clone(&content_grid), Arc::clone(&mask_grid), 10);
    let frame0 = renderer
        .render_document(&doc0)
        .expect("frame masque initiale");
    assert_cpu_parity(&doc0, &frame0, "masque initial");
    assert_close(
        frame_pixel(&frame0, 10, 10),
        Rgba8::rgb(200, 50, 50),
        "pixel initial masqué",
    );
    assert_eq!(
        renderer.texture_full_uploads(),
        2,
        "contenu et masque = deux textures"
    );
    assert_eq!(renderer.texture_incremental_updates(), 0);
    assert_eq!(renderer.texture_cache_entries(), 2);
    let tile_bytes = u64::from(TILE_SIZE) * u64::from(TILE_SIZE) * 4;
    let initial_bytes = renderer.texture_uploaded_bytes();

    // Modifie uniquement le contenu : le masque partagé ne doit pas bouger.
    let mut content_change = (*content_grid).clone();
    content_change.set(10, 10, Rgba8::rgb(40, 80, 240));
    let content_changed = Arc::new(content_change);
    let doc1 = make_doc(Arc::clone(&content_changed), Arc::clone(&mask_grid), 11);
    let frame1 = renderer
        .render_document(&doc1)
        .expect("frame contenu modifié");
    assert_cpu_parity(&doc1, &frame1, "contenu modifié");
    assert_close(
        frame_pixel(&frame1, 10, 10),
        Rgba8::rgb(40, 80, 240),
        "nouveau contenu visible",
    );
    assert_eq!(renderer.texture_full_uploads(), 2);
    assert_eq!(renderer.texture_incremental_updates(), 1);
    assert_eq!(
        renderer.texture_uploaded_bytes(),
        initial_bytes + tile_bytes
    );
    assert_eq!(renderer.texture_cache_entries(), 2);

    // Modifie uniquement le masque : contenu partagé, un seul rectangle maj.
    let mut mask_change = (*mask_grid).clone();
    mask_change.set(10, 10, Rgba8::rgb(0, 0, 0));
    let mask_changed = Arc::new(mask_change);
    let doc2 = make_doc(Arc::clone(&content_changed), Arc::clone(&mask_changed), 12);
    let frame2 = renderer
        .render_document(&doc2)
        .expect("frame masque modifié");
    assert_cpu_parity(&doc2, &frame2, "masque modifié");
    assert_eq!(
        frame_pixel(&frame2, 10, 10).a,
        0,
        "mask noir masque le pixel"
    );
    assert_close(
        frame_pixel(&frame2, 100, 100),
        Rgba8::rgb(200, 50, 50),
        "reste du calque inchangé",
    );
    assert_eq!(renderer.texture_full_uploads(), 2);
    assert_eq!(renderer.texture_incremental_updates(), 2);
    assert_eq!(
        renderer.texture_uploaded_bytes(),
        initial_bytes + 2 * tile_bytes
    );
    assert_eq!(renderer.texture_cache_entries(), 2);
}
