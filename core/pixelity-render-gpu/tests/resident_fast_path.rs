//! Tests headless du chemin rapide du canevas résident (caméra seule) et de
//! la réutilisation des ressources d'affichage (tampon uniforme + bind group).

use std::sync::Arc;

use pixelity_app::ports::{Frame, RenderRequest, Renderer};
use pixelity_core::{
    compare_images, ContentMap, DocModel, Layer, LayerKind, Rgba8, TileGrid, Viewport,
};
use pixelity_render_cpu::CpuRenderer;
use pixelity_render_gpu::{DisplayFilter, DisplayOptions, GpuRenderer};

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

fn raster_layer(id: &str) -> Layer {
    Layer::new(id, id, LayerKind::Raster)
}

fn document(width: u32, height: u32, layers: &[Layer], content: &ContentMap, rev: u64) -> DocModel {
    DocModel::from_layers(width, height, layers, content, rev)
}

fn smooth_document(width: u32, height: u32, revision: u64) -> DocModel {
    let gradient = grid(width, height, |x, y| {
        Rgba8::new(
            (x * 255 / width.max(1)) as u8,
            (y * 255 / height.max(1)) as u8,
            (90 + (x + y) * 80 / (width + height).max(1)) as u8,
            255,
        )
    });
    let mut content = ContentMap::new();
    content.set_raster("degrade", gradient);
    document(
        width,
        height,
        &[raster_layer("degrade")],
        &content,
        revision,
    )
}

fn colored_document(width: u32, height: u32, color: Rgba8, revision: u64) -> DocModel {
    let mut content = ContentMap::new();
    content.set_raster(
        "calque",
        grid(width, height, move |x, y| {
            let delta = ((x + y) % 17) as u8;
            Rgba8::new(
                color.r.saturating_add(delta),
                color.g,
                color.b.saturating_sub(delta),
                color.a,
            )
        }),
    );
    document(width, height, &[raster_layer("calque")], &content, revision)
}

fn cpu_viewport(doc: &DocModel, request: &RenderRequest) -> Frame {
    CpuRenderer::new()
        .render_viewport(doc, request)
        .expect("frame CPU de référence")
}

fn assert_parity(expected: &Frame, actual: &Frame, context: &str) {
    assert_eq!(expected.width, actual.width, "{context} : largeur");
    assert_eq!(expected.height, actual.height, "{context} : hauteur");
    assert_eq!(
        expected.pixels.len(),
        actual.pixels.len(),
        "{context} : taille"
    );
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
        metrics.delta_e_max <= 4.0,
        "{context} : ΔE00 max {:.3} > 4,0 (canal max {max_channel})",
        metrics.delta_e_max
    );
    assert!(
        metrics.ssim >= 0.995,
        "{context} : SSIM {:.4} < 0,995 (canal max {max_channel})",
        metrics.ssim
    );
    assert!(
        max_channel <= 3,
        "{context} : écart canal max {max_channel} > 3"
    );
}

#[test]
fn chemin_rapide_camera_seule_et_reutilisation_des_ressources_d_affichage() {
    let Some(mut renderer) = gpu_or_skip() else {
        return;
    };
    let doc = smooth_document(128, 96, 21);
    let full_request = RenderRequest {
        viewport: Viewport::fit(128, 96, 128, 96),
        dirty: Vec::new(),
    };
    let full = renderer
        .render_viewport_cached(&doc, &full_request)
        .expect("frame initiale");
    assert_parity(&cpu_viewport(&doc, &full_request), &full, "initiale");
    assert_eq!(renderer.canvas_cache_builds(), 1);
    assert_eq!(renderer.canvas_cache_hits(), 0);
    assert_eq!(renderer.canvas_fast_plan_skips(), 0);
    assert_eq!(renderer.prepared_asset_builds(), 0);
    assert_eq!(renderer.display_bind_group_builds(), 1);
    assert_eq!(renderer.display_bind_group_reuses(), 0);
    let mips = renderer.canvas_mip_updates();

    // Pan 1:1 entier : hit rapide, aucun plan reconstruit, bind group réutilisé.
    let pan_request = RenderRequest {
        viewport: Viewport {
            x: 24.0,
            y: 12.0,
            width: 64.0,
            height: 48.0,
            out_width: 64,
            out_height: 48,
        },
        dirty: Vec::new(),
    };
    let pan = renderer
        .render_viewport_cached(&doc, &pan_request)
        .expect("pan rapide");
    assert_parity(&cpu_viewport(&doc, &pan_request), &pan, "pan rapide 1:1");
    assert_eq!(renderer.canvas_cache_builds(), 1);
    assert_eq!(renderer.canvas_cache_hits(), 1);
    assert_eq!(renderer.canvas_fast_plan_skips(), 1);
    assert_eq!(renderer.canvas_mip_updates(), mips);
    assert_eq!(renderer.last_draw_count(), 0);
    assert!(renderer.last_frame_used_canvas_cache());
    assert_eq!(renderer.display_bind_group_builds(), 1);
    assert_eq!(renderer.display_bind_group_reuses(), 1);

    // Zoom arrière trilinéaire : hit rapide, mips déjà complets, même bind group.
    let zoom_out_request = RenderRequest {
        viewport: Viewport {
            x: 0.0,
            y: 0.0,
            width: 128.0,
            height: 96.0,
            out_width: 64,
            out_height: 48,
        },
        dirty: Vec::new(),
    };
    let zoom_out_options = DisplayOptions {
        filter: DisplayFilter::Trilinear,
        ..DisplayOptions::default()
    };
    let zoom_out = renderer
        .render_viewport_cached_with_options(&doc, &zoom_out_request, &zoom_out_options)
        .expect("zoom arrière rapide");
    assert_parity(
        &cpu_viewport(&doc, &zoom_out_request),
        &zoom_out,
        "zoom arrière rapide trilinéaire",
    );
    assert_eq!(renderer.canvas_cache_builds(), 1);
    assert_eq!(renderer.canvas_cache_hits(), 2);
    assert_eq!(renderer.canvas_fast_plan_skips(), 2);
    assert_eq!(renderer.canvas_mip_updates(), mips);
    assert_eq!(renderer.display_bind_group_builds(), 1);
    assert_eq!(renderer.display_bind_group_reuses(), 2);

    // Zoom avant fractionnaire : hit rapide et parité CPU.
    let zoom_in_request = RenderRequest {
        viewport: Viewport {
            x: 24.5,
            y: 10.25,
            width: 64.0,
            height: 48.0,
            out_width: 128,
            out_height: 96,
        },
        dirty: Vec::new(),
    };
    let zoom_in = renderer
        .render_viewport_cached(&doc, &zoom_in_request)
        .expect("zoom avant rapide");
    assert_parity(
        &cpu_viewport(&doc, &zoom_in_request),
        &zoom_in,
        "zoom avant rapide",
    );
    assert_eq!(renderer.canvas_cache_hits(), 3);
    assert_eq!(renderer.canvas_fast_plan_skips(), 3);
    assert_eq!(renderer.display_bind_group_builds(), 1);
    assert_eq!(renderer.display_bind_group_reuses(), 3);

    // Rotation + damier : le bind group réutilisé doit recevoir les nouveaux
    // uniformes via `write_buffer` et produire exactement le même rendu qu'un
    // renderer neuf qui vient de créer son bind group.
    let rotated_request = RenderRequest {
        viewport: Viewport {
            x: -8.0,
            y: -8.0,
            width: 160.0,
            height: 112.0,
            out_width: 96,
            out_height: 72,
        },
        dirty: Vec::new(),
    };
    let rotated_options = DisplayOptions {
        filter: DisplayFilter::Bilinear,
        rotation_degrees: 37.0,
        checkerboard: true,
        checker_size: 12.0,
    };
    let rotated = renderer
        .render_viewport_cached_with_options(&doc, &rotated_request, &rotated_options)
        .expect("rotation rapide");
    let mut fresh = gpu_or_skip().expect("second renderer GPU");
    let reference = fresh
        .render_viewport_cached_with_options(&doc, &rotated_request, &rotated_options)
        .expect("rotation référence");
    assert_eq!(
        rotated.pixels, reference.pixels,
        "rotation/damier identiques après réutilisation du bind group"
    );
    assert_eq!(renderer.canvas_cache_builds(), 1);
    assert_eq!(renderer.canvas_fast_plan_skips(), 4);
    assert_eq!(renderer.display_bind_group_builds(), 1);
    assert_eq!(renderer.display_bind_group_reuses(), 4);
    // Le renderer neuf a construit son propre canevas/bind group.
    assert_eq!(fresh.canvas_cache_builds(), 1);
    assert_eq!(fresh.display_bind_group_builds(), 1);

    // Frame répétée : hit rapide et pixels stables.
    let repeated = renderer
        .render_viewport_cached_with_options(&doc, &rotated_request, &rotated_options)
        .expect("répétition rapide");
    assert_eq!(repeated.pixels, rotated.pixels);
    assert_eq!(renderer.canvas_fast_plan_skips(), 5);
    assert_eq!(renderer.display_bind_group_reuses(), 5);
}

#[test]
fn contenu_modifie_a_revision_egale_invalide_le_chemin_rapide() {
    let Some(mut renderer) = gpu_or_skip() else {
        return;
    };
    let width = 64;
    let height = 48;
    let request = RenderRequest {
        viewport: Viewport::fit(width, height, width, height),
        dirty: Vec::new(),
    };
    let doc_a = colored_document(width, height, Rgba8::rgb(40, 120, 220), 32);
    let frame_a = renderer
        .render_viewport_cached(&doc_a, &request)
        .expect("contenu A");
    assert_parity(&cpu_viewport(&doc_a, &request), &frame_a, "contenu A");
    assert_eq!(renderer.canvas_cache_builds(), 1);
    assert_eq!(renderer.display_bind_group_builds(), 1);

    // Pan sur le même document : chemin rapide, même bind group.
    let pan_request = RenderRequest {
        viewport: Viewport {
            x: 8.0,
            y: 8.0,
            width: 32.0,
            height: 24.0,
            out_width: 32,
            out_height: 24,
        },
        dirty: Vec::new(),
    };
    let pan_a = renderer
        .render_viewport_cached(&doc_a, &pan_request)
        .expect("pan A");
    assert_parity(&cpu_viewport(&doc_a, &pan_request), &pan_a, "pan A");
    assert_eq!(renderer.canvas_fast_plan_skips(), 1);
    assert_eq!(renderer.display_bind_group_reuses(), 1);

    // Nouvelle grille à révision égale : l'empreinte change, le plan est
    // reconstruit et le bind group est recréé pour le nouveau canevas.
    let doc_b = colored_document(width, height, Rgba8::rgb(220, 70, 30), 32);
    let frame_b = renderer
        .render_viewport_cached(&doc_b, &request)
        .expect("contenu B même révision");
    assert_parity(
        &cpu_viewport(&doc_b, &request),
        &frame_b,
        "contenu B même révision",
    );
    assert_ne!(frame_a.pixels, frame_b.pixels);
    assert_eq!(renderer.canvas_cache_builds(), 2);
    assert_eq!(renderer.canvas_fast_plan_skips(), 1);
    assert_eq!(renderer.display_bind_group_builds(), 2);
    assert_eq!(renderer.display_bind_group_reuses(), 1);

    // Le nouveau canevas bénéficie ensuite du chemin rapide.
    let frame_b_again = renderer
        .render_viewport_cached(&doc_b, &request)
        .expect("hit B");
    assert_parity(
        &cpu_viewport(&doc_b, &request),
        &frame_b_again,
        "hit B après reconstruction",
    );
    assert_eq!(renderer.canvas_cache_builds(), 2);
    assert_eq!(renderer.canvas_fast_plan_skips(), 2);
    assert_eq!(renderer.display_bind_group_builds(), 2);
    assert_eq!(renderer.display_bind_group_reuses(), 2);
}
