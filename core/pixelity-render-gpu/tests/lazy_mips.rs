//! Tests headless des mipmaps paresseux du canevas résident : une mise à jour
//! partielle en 1:1/nearest ou bilinéaire ne régénère aucun mip, un zoom
//! arrière ne régénère que les niveaux réellement requis (avec marge), et les
//! niveaux plus profonds sont rattrapés paresseusement sans pixels périmés.

use std::sync::Arc;

use pixelity_app::ports::{Frame, RenderRequest, Renderer};
use pixelity_core::{
    compare_images, ContentMap, DocModel, Layer, LayerKind, Rect, Rgba8, TileGrid, Viewport,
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

fn raster_layer(id: &str) -> Layer {
    Layer::new(id, id, LayerKind::Raster)
}

fn make_doc(grid: &Arc<TileGrid>, revision: u64) -> DocModel {
    let mut content = ContentMap::new();
    content.set_raster("peinture", Arc::clone(grid));
    DocModel::from_layers(
        grid.width(),
        grid.height(),
        &[raster_layer("peinture")],
        &content,
        revision,
    )
}

fn paint_rect(grid: &mut TileGrid, rect: Rect, color: Rgba8) {
    let x0 = rect.x.max(0);
    let y0 = rect.y.max(0);
    let x1 = rect.right().min(grid.width() as i32);
    let y1 = rect.bottom().min(grid.height() as i32);
    for y in y0..y1 {
        for x in x0..x1 {
            grid.set(x, y, color);
        }
    }
}

fn frame_pixel(frame: &Frame, x: u32, y: u32) -> Rgba8 {
    let offset = ((y * frame.width + x) as usize) * 4;
    let p = &frame.pixels;
    Rgba8::new(p[offset], p[offset + 1], p[offset + 2], p[offset + 3])
}

fn max_channel_diff(left: &Frame, right: &Frame) -> i32 {
    assert_eq!(left.width, right.width, "largeur de frame");
    assert_eq!(left.height, right.height, "hauteur de frame");
    assert_eq!(left.pixels.len(), right.pixels.len(), "taille de frame");
    left.pixels
        .iter()
        .zip(right.pixels.iter())
        .map(|(a, b)| (*a as i32 - *b as i32).abs())
        .max()
        .unwrap_or(0)
}

fn assert_frames_close(expected: &Frame, actual: &Frame, tolerance: i32, context: &str) {
    let diff = max_channel_diff(expected, actual);
    assert!(
        diff <= tolerance,
        "{context} : écart canal max {diff} > {tolerance}"
    );
}

fn assert_cpu_parity(doc: &DocModel, request: &RenderRequest, actual: &Frame, context: &str) {
    let expected = CpuRenderer::new()
        .render_viewport(doc, request)
        .expect("frame CPU de référence");
    assert_eq!(expected.width, actual.width, "{context} : largeur");
    assert_eq!(expected.height, actual.height, "{context} : hauteur");
    let metrics = compare_images(&expected.pixels, &actual.pixels)
        .unwrap_or_else(|| panic!("{context} : métriques indisponibles"));
    let diff = max_channel_diff(&expected, actual);
    assert!(
        metrics.delta_e_mean <= 1.5,
        "{context} : ΔE00 moyen {:.3} > 1,5 (canal max {diff})",
        metrics.delta_e_mean
    );
    assert!(
        metrics.delta_e_max <= 4.0,
        "{context} : ΔE00 max {:.3} > 4,0 (canal max {diff})",
        metrics.delta_e_max
    );
    assert!(
        metrics.ssim >= 0.995,
        "{context} : SSIM {:.4} < 0,995 (canal max {diff})",
        metrics.ssim
    );
    assert!(diff <= 3, "{context} : écart canal max CPU/GPU {diff} > 3");
}

fn base_grid(width: u32, height: u32) -> Arc<TileGrid> {
    Arc::new(TileGrid::from_fn(width, height, move |x, y| {
        Rgba8::new(
            (30 + x * 180 / width.max(1)) as u8,
            (40 + y * 160 / height.max(1)) as u8,
            (90 + ((x + y) % 64) * 2) as u8,
            255,
        )
    }))
}

fn zoom_request(
    width: u32,
    height: u32,
    out_width: u32,
    out_height: u32,
    dirty: Vec<Rect>,
) -> RenderRequest {
    RenderRequest {
        viewport: Viewport {
            x: 0.0,
            y: 0.0,
            width: f64::from(width),
            height: f64::from(height),
            out_width,
            out_height,
        },
        dirty,
    }
}

#[test]
fn editions_multiples_en_nearest_puis_zoom_paresseux_profond() {
    let Some(mut renderer) = gpu_or_skip() else {
        return;
    };
    let Some(mut reference) = gpu_or_skip() else {
        return;
    };
    let (width, height) = (1024, 768);
    let grid = base_grid(width, height);
    let one_to_one = RenderRequest {
        viewport: Viewport::fit(width, height, width, height),
        dirty: Vec::new(),
    };

    let doc0 = make_doc(&grid, 100);
    let frame0 = renderer
        .render_viewport_cached(&doc0, &one_to_one)
        .expect("canevas initial 1:1");
    assert_cpu_parity(&doc0, &one_to_one, &frame0, "initial 1:1 nearest");
    assert_eq!(renderer.canvas_cache_builds(), 1);
    assert_eq!(renderer.canvas_partial_updates(), 0);
    // 1024×768 : 11 niveaux (0..10), une construction complète génère 10 mips.
    let mips_initial = renderer.canvas_mip_updates();
    assert_eq!(mips_initial, 10);
    let hits_initial = renderer.canvas_cache_hits();

    // Trois échantillons de trait dans trois régions disjointes, à 1:1 avec
    // le filtre Auto (nearest exact) : aucun mip ne doit être régénéré.
    let edits = [
        (Rect::new(64, 48, 128, 96), Rgba8::new(250, 40, 40, 255)),
        (Rect::new(400, 300, 160, 120), Rgba8::new(40, 230, 60, 255)),
        (Rect::new(700, 500, 96, 160), Rgba8::new(50, 80, 250, 255)),
    ];
    let mut grid = (*grid).clone();
    let mut doc = doc0;
    let mut last_frame = frame0;
    for (index, (dirty, color)) in edits.iter().enumerate() {
        paint_rect(&mut grid, *dirty, *color);
        let grid = Arc::new(grid.clone());
        let revision = 101 + index as u64;
        doc = make_doc(&grid, revision);
        let request = RenderRequest {
            viewport: one_to_one.viewport,
            dirty: vec![*dirty],
        };
        let frame = renderer
            .render_viewport_cached(&doc, &request)
            .expect("mise à jour partielle 1:1");
        assert_eq!(
            renderer.canvas_cache_builds(),
            1,
            "pas de reconstruction pendant les éditions"
        );
        assert_eq!(
            renderer.canvas_mip_updates(),
            mips_initial,
            "édition {} à 1:1 nearest : aucun mip ne doit être régénéré",
            index + 1
        );
        assert_eq!(renderer.canvas_partial_updates(), index as u64 + 1);
        assert_eq!(
            frame_pixel(&frame, dirty.x as u32 + 8, dirty.y as u32 + 8),
            *color,
            "pixel édité {} visible en nearest",
            index + 1
        );
        if index > 0 {
            let (previous, previous_color) = edits[index - 1];
            assert_eq!(
                frame_pixel(&frame, previous.x as u32 + 8, previous.y as u32 + 8),
                previous_color,
                "édition précédente conservée"
            );
        }
        last_frame = frame;
    }
    assert_cpu_parity(&doc, &one_to_one, &last_frame, "après trois partiels 1:1");
    let hits_before_zoom = renderer.canvas_cache_hits();
    assert_eq!(hits_before_zoom, hits_initial);

    // Zoom arrière ×8 (128×96) : Auto passe en trilinéaire, lod = 3, cible 4
    // (niveaux 1..=4), soit 4 passes au lieu de 10. Les trois éditions sont
    // rattrapées depuis les rectangles sales accumulés.
    let zoom1 = zoom_request(width, height, 128, 96, Vec::new());
    let frame_zoom1 = renderer
        .render_viewport_cached(&doc, &zoom1)
        .expect("zoom ×8 paresseux");
    let mips_after_zoom1 = renderer.canvas_mip_updates();
    assert_eq!(
        mips_after_zoom1 - mips_initial,
        4,
        "lod 3 : seuls les niveaux 1..=4 sont régénérés"
    );
    assert_eq!(renderer.canvas_cache_builds(), 1);
    assert_eq!(renderer.canvas_partial_updates(), 3);
    assert_eq!(renderer.canvas_cache_hits(), hits_before_zoom + 1);
    let ref_zoom1 = reference
        .render_viewport_cached(&doc, &zoom1)
        .expect("référence zoom ×8");
    assert_frames_close(
        &ref_zoom1,
        &frame_zoom1,
        2,
        "zoom ×8 : aucun pixel périmé après partiels accumulés",
    );

    // Zoom ×32 (32×24) : lod = 5, cible 6 → seuls les niveaux 5 et 6 restent
    // à rattraper (2 passes).
    let zoom2 = zoom_request(width, height, 32, 24, Vec::new());
    let frame_zoom2 = renderer
        .render_viewport_cached(&doc, &zoom2)
        .expect("zoom ×32 paresseux");
    let mips_after_zoom2 = renderer.canvas_mip_updates();
    assert_eq!(
        mips_after_zoom2 - mips_after_zoom1,
        2,
        "niveaux 5 et 6 rattrapés"
    );
    assert_eq!(renderer.canvas_cache_builds(), 1);
    let ref_zoom2 = reference
        .render_viewport_cached(&doc, &zoom2)
        .expect("référence zoom ×32");
    assert_frames_close(&ref_zoom2, &frame_zoom2, 2, "zoom ×32 sans pixel périmé");

    // Zoom ×256 (4×3) : lod = 8, cible 9 → niveaux 7..=9 (3 passes).
    let zoom3 = zoom_request(width, height, 4, 3, Vec::new());
    let frame_zoom3 = renderer
        .render_viewport_cached(&doc, &zoom3)
        .expect("zoom ×256 paresseux");
    let mips_after_zoom3 = renderer.canvas_mip_updates();
    assert_eq!(
        mips_after_zoom3 - mips_after_zoom2,
        3,
        "niveaux 7..=9 rattrapés"
    );
    assert_eq!(renderer.canvas_cache_builds(), 1);
    let ref_zoom3 = reference
        .render_viewport_cached(&doc, &zoom3)
        .expect("référence zoom ×256");
    assert_frames_close(&ref_zoom3, &frame_zoom3, 2, "zoom ×256 sans pixel périmé");

    // Tout en bas de la chaîne (1×1) : dernier niveau 10 rattrapé.
    let zoom4 = zoom_request(width, height, 1, 1, Vec::new());
    let frame_zoom4 = renderer
        .render_viewport_cached(&doc, &zoom4)
        .expect("zoom 1×1 paresseux");
    let mips_after_zoom4 = renderer.canvas_mip_updates();
    assert_eq!(
        mips_after_zoom4 - mips_after_zoom3,
        1,
        "dernier niveau 10 rattrapé"
    );
    let ref_zoom4 = reference
        .render_viewport_cached(&doc, &zoom4)
        .expect("référence zoom 1×1");
    assert_frames_close(&ref_zoom4, &frame_zoom4, 2, "zoom 1×1 sans pixel périmé");
    assert_eq!(renderer.canvas_cache_builds(), 1);
}

#[test]
fn filtre_bilinear_et_partiel_zoome_limitent_les_mips_au_necessaire() {
    let Some(mut renderer) = gpu_or_skip() else {
        return;
    };
    let Some(mut reference) = gpu_or_skip() else {
        return;
    };
    let (width, height) = (1024, 768);
    let grid = base_grid(width, height);
    let mut doc = make_doc(&grid, 1);
    let one_to_one = RenderRequest {
        viewport: Viewport::fit(width, height, width, height),
        dirty: Vec::new(),
    };
    renderer
        .render_viewport_cached(&doc, &one_to_one)
        .expect("canevas initial");
    assert_eq!(renderer.canvas_mip_updates(), 10);

    let mut grid = (*grid).clone();
    // Édition 1 à 1:1 nearest : 0 mip.
    let edit1 = Rect::new(32, 32, 96, 96);
    paint_rect(&mut grid, edit1, Rgba8::new(255, 20, 20, 255));
    let grid1 = Arc::new(grid.clone());
    doc = make_doc(&grid1, 2);
    renderer
        .render_viewport_cached(
            &doc,
            &RenderRequest {
                viewport: one_to_one.viewport,
                dirty: vec![edit1],
            },
        )
        .expect("partiel 1:1");
    assert_eq!(renderer.canvas_mip_updates(), 10, "1:1 nearest = 0 mip");

    // Édition 2 pendant un affichage zoomé ×3.2 (320×240, Auto → trilinéaire,
    // lod ≈ 1.68, cible 3) : seuls les niveaux 1..=3 sont régénérés.
    let zoomed_viewport = zoom_request(width, height, 320, 240, Vec::new());
    let edit2 = Rect::new(320, 200, 128, 128);
    paint_rect(&mut grid, edit2, Rgba8::new(20, 240, 40, 255));
    let grid2 = Arc::new(grid.clone());
    doc = make_doc(&grid2, 3);
    let frame_partial_zoomed = renderer
        .render_viewport_cached(
            &doc,
            &RenderRequest {
                viewport: zoomed_viewport.viewport,
                dirty: vec![edit2],
            },
        )
        .expect("partiel zoomé");
    assert_eq!(
        renderer.canvas_mip_updates(),
        13,
        "partiel zoomé ×3.2 : niveaux 1..=3 seulement"
    );
    assert_eq!(renderer.canvas_cache_builds(), 1);
    assert_eq!(renderer.canvas_partial_updates(), 2);
    let ref_partial_zoomed = reference
        .render_viewport_cached(&doc, &zoomed_viewport)
        .expect("référence partiel zoomé");
    assert_frames_close(
        &ref_partial_zoomed,
        &frame_partial_zoomed,
        2,
        "partiel zoomé : mips nécessaires à jour",
    );

    // Édition 3 en bilinéaire (niveau 0 uniquement) : 0 mip.
    let bilinear_options = DisplayOptions {
        filter: DisplayFilter::Bilinear,
        ..DisplayOptions::default()
    };
    let edit3 = Rect::new(640, 420, 128, 128);
    paint_rect(&mut grid, edit3, Rgba8::new(240, 220, 30, 255));
    let grid3 = Arc::new(grid.clone());
    doc = make_doc(&grid3, 4);
    let frame_bilinear = renderer
        .render_viewport_cached_with_options(
            &doc,
            &RenderRequest {
                viewport: zoomed_viewport.viewport,
                dirty: vec![edit3],
            },
            &bilinear_options,
        )
        .expect("partiel bilinéaire");
    assert_eq!(
        renderer.canvas_mip_updates(),
        13,
        "bilinéaire : aucun mip régénéré"
    );
    assert_eq!(renderer.canvas_cache_builds(), 1);
    let ref_bilinear = reference
        .render_viewport_cached_with_options(&doc, &zoomed_viewport, &bilinear_options)
        .expect("référence bilinéaire");
    assert_frames_close(
        &ref_bilinear,
        &frame_bilinear,
        2,
        "bilinéaire : niveau 0 à jour",
    );

    // Édition 4 en nearest : 0 mip également.
    let nearest_options = DisplayOptions {
        filter: DisplayFilter::Nearest,
        ..DisplayOptions::default()
    };
    let edit4 = Rect::new(96, 560, 160, 96);
    paint_rect(&mut grid, edit4, Rgba8::new(120, 40, 230, 255));
    let grid4 = Arc::new(grid);
    doc = make_doc(&grid4, 5);
    let frame_nearest = renderer
        .render_viewport_cached_with_options(
            &doc,
            &RenderRequest {
                viewport: zoomed_viewport.viewport,
                dirty: vec![edit4],
            },
            &nearest_options,
        )
        .expect("partiel nearest");
    assert_eq!(renderer.canvas_mip_updates(), 13, "nearest : aucun mip");
    assert_eq!(renderer.canvas_cache_builds(), 1);
    let ref_nearest = reference
        .render_viewport_cached_with_options(&doc, &zoomed_viewport, &nearest_options)
        .expect("référence nearest");
    assert_frames_close(&ref_nearest, &frame_nearest, 2, "nearest : niveau 0 à jour");

    // Retour en Auto trilinéaire zoomé ×8 (128×96) sans dirty : les niveaux
    // 1..=4 sont rattrapés paresseusement en incluant les éditions 3 et 4
    // faites hors mips ; aucune zone ne doit rester périmée.
    let zoom_deep = zoom_request(width, height, 128, 96, Vec::new());
    let frame_deep = renderer
        .render_viewport_cached(&doc, &zoom_deep)
        .expect("zoom profond paresseux");
    assert_eq!(
        renderer.canvas_mip_updates(),
        17,
        "rattrapage niveaux 1..=4 après éditions hors mips"
    );
    assert_eq!(renderer.canvas_cache_builds(), 1);
    let ref_deep = reference
        .render_viewport_cached(&doc, &zoom_deep)
        .expect("référence zoom profond");
    assert_frames_close(
        &ref_deep,
        &frame_deep,
        2,
        "zoom profond : toutes les éditions reflétées, aucun pixel périmé",
    );
}
