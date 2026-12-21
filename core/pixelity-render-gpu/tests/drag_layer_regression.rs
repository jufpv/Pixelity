//! Régressions du déplacement de calque (Disposition) avec le canevas
//! résident et la composition directe.

use std::sync::Arc;

use pixelity_app::ports::{Frame, RenderRequest, Renderer};
use pixelity_core::{
    compare_images, Affine, ContentMap, DocModel, Layer, LayerKind, Rect, Rgba8, TileGrid, Viewport,
};
use pixelity_render_cpu::CpuRenderer;
use pixelity_render_gpu::{DisplayOptions, GpuRenderer};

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

fn grid(width: u32, height: u32, pixel: impl FnMut(u32, u32) -> Rgba8) -> Arc<TileGrid> {
    Arc::new(TileGrid::from_fn(width, height, pixel))
}

fn assert_gpu_parity(expected: &Frame, actual: &Frame, context: &str) {
    assert_eq!(expected.width, actual.width, "{context} : largeur");
    assert_eq!(expected.height, actual.height, "{context} : hauteur");
    let metrics = compare_images(&expected.pixels, &actual.pixels)
        .unwrap_or_else(|| panic!("{context} : métriques indisponibles"));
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
        metrics.delta_e_mean <= 1.5,
        "{context} : ΔE00 moyen {:.3} > 1,5 (canal max {max_channel})",
        metrics.delta_e_mean
    );
    assert!(
        metrics.ssim >= 0.995,
        "{context} : SSIM {:.4} < 0,995 (canal max {max_channel})",
        metrics.ssim
    );
    assert!(
        max_channel <= 6,
        "{context} : écart canal max {max_channel} > 6"
    );
}

/// Un grand saut de drag dont la dirty-rect couvre tous les chunks force la
/// composition directe (sans mise à jour du canevas résident). Le petit pas
/// suivant ne doit pas mettre à jour partiellement un canevas resté à
/// l'ancienne position du calque (fantômes de calque / damier incohérent).
#[test]
fn drag_fast_jump_then_small_step_does_not_use_stale_canvas() {
    let Some(mut renderer) = gpu_or_skip() else {
        return;
    };
    let Some(mut reference) = gpu_or_skip() else {
        return;
    };
    let (width, height) = (2048u32, 2048u32);
    let backdrop = grid(width, height, |x, y| {
        Rgba8::new((20 + x / 8) as u8, (40 + y / 8) as u8, 120, 255)
    });
    let image = grid(600, 600, |x, y| {
        if x < 20 || y < 20 || x >= 580 || y >= 580 {
            Rgba8::TRANSPARENT
        } else {
            Rgba8::new(
                (x / 3) as u8,
                (y / 3) as u8,
                200,
                (80 + (x + y) % 176) as u8,
            )
        }
    });
    let mut content = ContentMap::new();
    content.set_raster("fond", backdrop);
    content.set_raster("image", image);
    let viewport = Viewport {
        x: 0.0,
        y: 0.0,
        width: width as f64,
        height: height as f64,
        out_width: 512,
        out_height: 512,
    };
    let make_doc = |dx: f32, dy: f32, revision: u64| {
        let layer_backdrop = Layer::new("fond", "Fond", LayerKind::Raster);
        let mut layer_image = Layer::new("image", "Image", LayerKind::Raster);
        layer_image.transform = Affine::translation(80.0 + dx, 60.0 + dy);
        DocModel::from_layers(
            width,
            height,
            &[layer_image, layer_backdrop],
            &content,
            revision,
        )
    };

    let doc_a = make_doc(0.0, 0.0, 100);
    let _ = renderer
        .render_viewport_cached(
            &doc_a,
            &RenderRequest {
                viewport,
                dirty: Vec::new(),
            },
        )
        .unwrap();
    let _ = reference
        .render_viewport_cached(
            &doc_a,
            &RenderRequest {
                viewport,
                dirty: Vec::new(),
            },
        )
        .unwrap();

    // Grand saut : old ∪ new couvre tous les chunks → fallback Legacy.
    let doc_b = make_doc(1200.0, 1200.0, 101);
    let dirty_b = vec![Rect::new(79, 59, 602, 602)
        .union(&Rect::new(79 + 1200, 59 + 1200, 602, 602))
        .clip(width, height)];
    renderer.set_moving_layer(Some("image"));
    let frame_b = renderer
        .render_viewport_cached(
            &doc_b,
            &RenderRequest {
                viewport,
                dirty: dirty_b,
            },
        )
        .unwrap();
    let expected_b = reference
        .render_viewport(
            &doc_b,
            &RenderRequest {
                viewport,
                dirty: Vec::new(),
            },
        )
        .unwrap();
    assert_gpu_parity(&expected_b, &frame_b, "grand saut de drag");

    // Petit pas suivant : dirty partielle. Elle ne doit pas corrompre la frame
    // avec un canevas resté à la position initiale.
    let doc_c = make_doc(1210.0, 1210.0, 102);
    let dirty_c = vec![Rect::new(79 + 1200, 59 + 1200, 602, 602)
        .union(&Rect::new(79 + 1210, 59 + 1210, 602, 602))
        .clip(width, height)];
    renderer.set_moving_layer(Some("image"));
    let frame_c = renderer
        .render_viewport_cached(
            &doc_c,
            &RenderRequest {
                viewport,
                dirty: dirty_c,
            },
        )
        .unwrap();
    let expected_c = reference
        .render_viewport(
            &doc_c,
            &RenderRequest {
                viewport,
                dirty: Vec::new(),
            },
        )
        .unwrap();
    assert_gpu_parity(&expected_c, &frame_c, "petit pas après grand saut");
}

/// Déplacement d'un calque image transparent dans un grand document avec
/// damier de transparence : les mises à jour partielles du canevas résident
/// doivent rester identiques à un canevas reconstruit à neuf.
#[test]
fn drag_transparent_layer_checkerboard_big_doc_matches_fresh() {
    let Some(mut renderer) = gpu_or_skip() else {
        return;
    };
    let Some(mut fresh) = gpu_or_skip() else {
        return;
    };
    let (width, height) = (3000u32, 4000u32);
    let image = grid(2200, 2800, |x, y| {
        if x < 40 || y < 40 || x >= 2160 || y >= 2760 {
            Rgba8::TRANSPARENT
        } else {
            let cx = x as i32 - 1100;
            let cy = y as i32 - 1500;
            if cx * cx + cy * cy < 200 * 200 {
                Rgba8::new(255, 230, 120, 255)
            } else {
                Rgba8::new(
                    (60 + x / 16) as u8,
                    (80 + y / 24) as u8,
                    (180 - x / 30) as u8,
                    255,
                )
            }
        }
    });
    let mut content = ContentMap::new();
    content.set_raster("image", image);
    let viewport = Viewport {
        x: 0.0,
        y: 0.0,
        width: width as f64,
        height: height as f64,
        out_width: 768,
        out_height: 1024,
    };
    let options = DisplayOptions {
        checkerboard: true,
        checker_size: 24.0,
        ..DisplayOptions::default()
    };
    let make_doc = |dx: u32, dy: u32, revision: u64| {
        let mut layer = Layer::new("image", "Image", LayerKind::Raster);
        layer.transform = Affine::translation((200 + dx) as f32, (250 + dy) as f32);
        DocModel::from_layers(width, height, &[layer], &content, revision)
    };
    let doc = make_doc(0, 0, 100);
    let _ = renderer
        .render_viewport_cached_with_options(
            &doc,
            &RenderRequest {
                viewport,
                dirty: Vec::new(),
            },
            &options,
        )
        .unwrap();
    let _ = fresh
        .render_viewport_cached_with_options(
            &doc,
            &RenderRequest {
                viewport,
                dirty: Vec::new(),
            },
            &options,
        )
        .unwrap();

    let mut old_bounds = Rect::new(199, 249, 2202, 2802);
    let mut revision = 100;
    let partial_before = renderer.canvas_partial_updates();
    for step in 1..=14u32 {
        let dx = step * 35;
        let dy = step * 25;
        revision += 1;
        let doc = make_doc(dx, dy, revision);
        let new_bounds = Rect::new(199 + dx as i32, 249 + dy as i32, 2202, 2802);
        let dirty = vec![old_bounds.union(&new_bounds)];
        renderer.set_moving_layer(Some("image"));
        let actual = renderer
            .render_viewport_cached_with_options(&doc, &RenderRequest { viewport, dirty }, &options)
            .unwrap();
        let expected = fresh
            .render_viewport_cached_with_options(
                &doc,
                &RenderRequest {
                    viewport,
                    dirty: Vec::new(),
                },
                &options,
            )
            .unwrap();
        assert_gpu_parity(&expected, &actual, &format!("drag transparent pas {step}"));
        old_bounds = new_bounds;
    }
    assert!(
        renderer.canvas_partial_updates() > partial_before,
        "le scénario doit exercer les mises à jour partielles du canevas"
    );
}

/// La composition directe (sans canevas résident) et le calque déplacé
/// doivent produire la même image que le rendu CPU de référence (hors
/// damier, testé séparément dans `renderer::tests`).
#[test]
fn drag_composition_directe_reste_en_parite_cpu() {
    let Some(mut renderer) = gpu_or_skip() else {
        return;
    };
    let (width, height) = (640u32, 480u32);
    let backdrop = grid(width, height, |x, y| {
        Rgba8::new((30 + x / 4) as u8, (40 + y / 4) as u8, 90, 255)
    });
    let image = grid(256, 256, |x, y| {
        if x < 16 || y < 16 || x >= 240 || y >= 240 {
            Rgba8::TRANSPARENT
        } else {
            Rgba8::new(230, (y / 2) as u8, (x / 2) as u8, 220)
        }
    });
    let mut content = ContentMap::new();
    content.set_raster("fond", backdrop);
    content.set_raster("image", image);
    let viewport = Viewport {
        x: 0.0,
        y: 0.0,
        width: width as f64,
        height: height as f64,
        out_width: width,
        out_height: height,
    };
    let mut layer_image = Layer::new("image", "Image", LayerKind::Raster);
    layer_image.transform = Affine::translation(80.0, 60.0);
    let layer_backdrop = Layer::new("fond", "Fond", LayerKind::Raster);
    let doc = DocModel::from_layers(width, height, &[layer_image, layer_backdrop], &content, 50);
    let request = RenderRequest {
        viewport,
        dirty: vec![Rect::new(79, 59, 500, 500)],
    };
    renderer.set_moving_layer(Some("image"));
    let actual = renderer.render_viewport_cached(&doc, &request).unwrap();
    let expected = CpuRenderer::new().render_viewport(&doc, &request).unwrap();
    assert_gpu_parity(&expected, &actual, "composition directe calque déplacé");
}

#[test]
fn imported_photo_4032x3024_renders_ready_display() {
    let Some(mut renderer) = gpu_or_skip() else {
        return;
    };
    let (width, height) = (4032u32, 3024u32);
    // Photo opaque 12 MP : un seul calque raster plein cadre.
    let photo = grid(width, height, |x, y| {
        Rgba8::new(
            (40 + (x * 180 / width)) as u8,
            (30 + (y * 180 / height)) as u8,
            (120 + ((x / 32 + y / 32) % 64)) as u8,
            255,
        )
    });
    let mut content = ContentMap::new();
    content.set_raster("l-1", photo);
    let layer = Layer::new("l-1", "Image", LayerKind::Raster);
    let doc = DocModel::from_layers(width, height, &[layer], &content, 1);
    let viewport = Viewport {
        x: 0.0,
        y: 0.0,
        width: width as f64,
        height: height as f64,
        out_width: 2048,
        out_height: 1536,
    };
    let options = DisplayOptions {
        checkerboard: true,
        checker_size: 24.0,
        ..DisplayOptions::default()
    };
    let frame = renderer
        .render_viewport_cached_with_options(
            &doc,
            &RenderRequest {
                viewport,
                dirty: vec![Rect::from_size(width, height)],
            },
            &options,
        )
        .expect("import photo");
    assert_eq!((frame.width, frame.height), (2048, 1536));
    assert!(renderer.last_frame_used_canvas_cache());
    assert_eq!(renderer.canvas_cache_builds(), 1);
    // Pixel central opaque (pas de damier).
    let offset = ((768 * 2048 + 1024) * 4) as usize;
    assert_eq!(frame.pixels[offset + 3], 255);
    assert_ne!(frame.pixels[offset], frame.pixels[offset + 1]);
}
