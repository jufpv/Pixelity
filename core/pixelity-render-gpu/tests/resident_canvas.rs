//! Tests headless du canevas composite résident, des mipmaps GPU et de la
//! passe d'affichage (pan/zoom/rotation/damier), avec parité CPU.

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

fn frame_pixel(frame: &Frame, x: u32, y: u32) -> Rgba8 {
    let offset = ((y * frame.width + x) as usize) * 4;
    let p = &frame.pixels;
    Rgba8::new(p[offset], p[offset + 1], p[offset + 2], p[offset + 3])
}

fn assert_parity(expected: &Frame, actual: &Frame, context: &str) {
    assert_eq!(expected.width, actual.width, "{context} : largeur");
    assert_eq!(expected.height, actual.height, "{context} : hauteur");
    assert_eq!(expected.revision, actual.revision, "{context} : révision");
    assert_eq!(
        expected.pixels.len(),
        actual.pixels.len(),
        "{context} : taille du tampon"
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

fn two_layer_document(width: u32, height: u32, revision: u64) -> DocModel {
    let backdrop = grid(width, height, |x, y| {
        Rgba8::new(
            (30 + x * 180 / width) as u8,
            (40 + y * 160 / height) as u8,
            (90 + ((x + y) % 64) * 2) as u8,
            255,
        )
    });
    let overlay = grid(width, height, |x, y| {
        if x < 6 || y < 5 || x >= width - 4 || y >= height - 3 {
            Rgba8::TRANSPARENT
        } else if (x / 10 + y / 10) % 2 == 0 {
            Rgba8::new(230, 70, 40, 210)
        } else {
            Rgba8::new(50, 190, 230, 160)
        }
    });
    let mut content = ContentMap::new();
    content.set_raster("fond", backdrop);
    content.set_raster("forme", overlay);
    document(
        width,
        height,
        &[raster_layer("forme"), raster_layer("fond")],
        &content,
        revision,
    )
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

fn cpu_viewport(doc: &DocModel, request: &RenderRequest) -> Frame {
    CpuRenderer::new()
        .render_viewport(doc, request)
        .expect("frame CPU de référence")
}

#[test]
fn rendu_complet_cached_parite_et_chaine_de_mips() {
    let Some(mut renderer) = gpu_or_skip() else {
        return;
    };
    let doc = two_layer_document(64, 48, 11);
    let request = RenderRequest {
        viewport: Viewport::fit(64, 48, 64, 48),
        dirty: Vec::new(),
    };
    let frame = renderer
        .render_viewport_cached(&doc, &request)
        .expect("première frame cached");
    let expected = cpu_viewport(&doc, &request);
    assert_parity(&expected, &frame, "rendu complet cached");
    assert_eq!(renderer.canvas_cache_builds(), 1);
    assert_eq!(renderer.canvas_cache_hits(), 0);
    assert_eq!(renderer.canvas_cache_drops(), 0);
    // 64×48 : niveaux 64×48, 32×24, 16×12, 8×6, 4×3, 2×1, 1×1 → 6 mips.
    assert_eq!(renderer.canvas_mip_updates(), 6);
    assert!(renderer.last_frame_used_canvas_cache());
    assert_eq!(renderer.last_draw_count(), 2);

    // Deuxième frame identique : un seul passage d'affichage, aucune
    // recomposition ni régénération de mips.
    let again = renderer
        .render_viewport_cached(&doc, &request)
        .expect("seconde frame cached");
    assert_parity(&expected, &again, "seconde frame cached");
    assert_eq!(renderer.canvas_cache_builds(), 1);
    assert_eq!(renderer.canvas_cache_hits(), 1);
    assert_eq!(renderer.canvas_mip_updates(), 6);
    assert_eq!(renderer.last_draw_count(), 0);
    assert!(renderer.last_frame_used_canvas_cache());
}

#[test]
fn pan_et_zoom_reutilisent_le_canevas_sans_recomposition() {
    let Some(mut renderer) = gpu_or_skip() else {
        return;
    };
    // Dégradé lisse : les filtres bilinéaire/trilinéaire restent comparables
    // au rééchantillonnage CPU sans artéfacts de bord.
    let doc = smooth_document(128, 96, 21);
    let request = RenderRequest {
        viewport: Viewport::fit(128, 96, 128, 96),
        dirty: Vec::new(),
    };
    let full = renderer
        .render_viewport_cached(&doc, &request)
        .expect("frame pleine");
    assert_parity(&cpu_viewport(&doc, &request), &full, "128×96 cached");
    let mips = renderer.canvas_mip_updates();
    // 128×96 : 128,64,32,16,8,4,2,1 → 8 niveaux, 7 mips.
    assert_eq!(mips, 7);

    // Pan 1:1 entier : filtre Auto → nearest exact.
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
        .expect("pan cached");
    assert_parity(&cpu_viewport(&doc, &pan_request), &pan, "pan 1:1 cached");
    assert_eq!(renderer.canvas_cache_builds(), 1);
    assert_eq!(renderer.canvas_cache_hits(), 1);
    assert_eq!(renderer.canvas_mip_updates(), mips);
    assert_eq!(renderer.last_draw_count(), 0);

    // Zoom arrière (2:1) : échantillonnage trilinéaire sur les mips.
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
    let zoom_out = renderer
        .render_viewport_cached_with_options(
            &doc,
            &zoom_out_request,
            &DisplayOptions {
                filter: DisplayFilter::Trilinear,
                ..DisplayOptions::default()
            },
        )
        .expect("zoom arrière cached");
    assert_parity(
        &cpu_viewport(&doc, &zoom_out_request),
        &zoom_out,
        "zoom arrière trilinéaire cached",
    );
    assert_eq!(renderer.canvas_cache_builds(), 1);
    assert_eq!(renderer.canvas_cache_hits(), 2);
    assert_eq!(renderer.canvas_mip_updates(), mips);
    assert_eq!(renderer.last_draw_count(), 0);

    // Zoom avant (1:2) et pan fractionnaire : toujours le même canevas.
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
        .expect("zoom avant cached");
    assert_parity(
        &cpu_viewport(&doc, &zoom_in_request),
        &zoom_in,
        "zoom avant cached",
    );
    assert_eq!(renderer.canvas_cache_builds(), 1);
    assert_eq!(renderer.canvas_cache_hits(), 3);
    assert_eq!(renderer.canvas_mip_updates(), mips);
    assert_eq!(renderer.last_draw_count(), 0);
}

#[test]
fn changement_de_contenu_dirty_et_redimensionnement_invalident() {
    let Some(mut renderer) = gpu_or_skip() else {
        return;
    };
    let make_doc = |color: Rgba8, revision: u64| {
        let mut content = ContentMap::new();
        content.set_raster(
            "calque",
            grid(64, 48, move |x, y| {
                let delta = ((x + y) % 17) as u8;
                Rgba8::new(
                    color.r.saturating_add(delta),
                    color.g,
                    color.b.saturating_sub(delta),
                    color.a,
                )
            }),
        );
        document(64, 48, &[raster_layer("calque")], &content, revision)
    };
    let request = RenderRequest {
        viewport: Viewport::fit(64, 48, 64, 48),
        dirty: Vec::new(),
    };
    let doc_a = make_doc(Rgba8::rgb(40, 120, 220), 31);
    let frame_a = renderer
        .render_viewport_cached(&doc_a, &request)
        .expect("contenu A");
    assert_parity(&cpu_viewport(&doc_a, &request), &frame_a, "contenu A");
    assert_eq!(renderer.canvas_cache_builds(), 1);
    assert_eq!(renderer.canvas_cache_hits(), 0);
    let mips_after_a = renderer.canvas_mip_updates();

    // Contenu modifié (nouvelle grille + révision) : reconstruction du canevas
    // et de toute la chaîne de mips, y compris sans dirty explicite.
    let doc_b = make_doc(Rgba8::rgb(220, 70, 30), 32);
    let frame_b = renderer
        .render_viewport_cached(&doc_b, &request)
        .expect("contenu B");
    assert_parity(&cpu_viewport(&doc_b, &request), &frame_b, "contenu B");
    assert_ne!(frame_a.pixels, frame_b.pixels);
    assert_eq!(renderer.canvas_cache_builds(), 2);
    assert_eq!(renderer.canvas_cache_hits(), 0);
    assert_eq!(renderer.canvas_mip_updates(), mips_after_a * 2);
    assert_eq!(
        frame_pixel(&frame_b, 4, 4),
        frame_pixel(&cpu_viewport(&doc_b, &request), 4, 4)
    );

    // Même contenu mais zone sale non vide : le canevas est reconstruit.
    let dirty_request = RenderRequest {
        viewport: request.viewport,
        dirty: vec![pixelity_core::Rect::new(0, 0, 8, 8)],
    };
    let frame_dirty = renderer
        .render_viewport_cached(&doc_b, &dirty_request)
        .expect("dirty");
    assert_parity(
        &cpu_viewport(&doc_b, &dirty_request),
        &frame_dirty,
        "dirty rebuild",
    );
    assert_eq!(renderer.canvas_cache_builds(), 3);
    assert_eq!(renderer.canvas_cache_hits(), 0);

    // Révision inchangée mais contenu différent (nouvelle Arc) : détecté par
    // le plan canonique.
    let doc_same_rev = make_doc(Rgba8::rgb(30, 200, 90), 32);
    let frame_same_rev = renderer
        .render_viewport_cached(&doc_same_rev, &request)
        .expect("même révision");
    assert_parity(
        &cpu_viewport(&doc_same_rev, &request),
        &frame_same_rev,
        "contenu différent à révision égale",
    );
    assert_eq!(renderer.canvas_cache_builds(), 4);

    // Changement de dimensions : l'ancien canevas est abandonné.
    let mut resized_content = ContentMap::new();
    resized_content.set_raster(
        "calque",
        grid(32, 24, |x, y| {
            Rgba8::new((x * 8) as u8, (y * 10) as u8, 180, 255)
        }),
    );
    let resized = document(32, 24, &[raster_layer("calque")], &resized_content, 33);
    let resized_request = RenderRequest {
        viewport: Viewport::fit(32, 24, 32, 24),
        dirty: Vec::new(),
    };
    let frame_resized = renderer
        .render_viewport_cached(&resized, &resized_request)
        .expect("redimensionné");
    assert_parity(
        &cpu_viewport(&resized, &resized_request),
        &frame_resized,
        "redimensionnement",
    );
    assert_eq!(renderer.canvas_cache_builds(), 5);
    assert!(renderer.canvas_cache_drops() >= 1);
}

#[test]
fn damier_rotation_et_filtres_d_affichage() {
    let Some(mut renderer) = gpu_or_skip() else {
        return;
    };
    let mut content = ContentMap::new();
    content.set_raster(
        "centre",
        grid(32, 32, |x, y| {
            if (8..24).contains(&x) && (8..24).contains(&y) {
                Rgba8::new(240, 120, 40, 255)
            } else if (24..30).contains(&x) && (8..12).contains(&y) {
                Rgba8::new(40, 90, 230, 255)
            } else {
                Rgba8::TRANSPARENT
            }
        }),
    );
    let doc = document(32, 32, &[raster_layer("centre")], &content, 41);
    let request = RenderRequest {
        viewport: Viewport {
            x: -8.0,
            y: -8.0,
            width: 48.0,
            height: 48.0,
            out_width: 48,
            out_height: 48,
        },
        dirty: Vec::new(),
    };
    let plain = renderer
        .render_viewport_cached(&doc, &request)
        .expect("sans damier");
    assert_eq!(frame_pixel(&plain, 0, 0), Rgba8::TRANSPARENT);
    assert_eq!(frame_pixel(&plain, 24, 24), Rgba8::rgb(240, 120, 40));

    let checker = renderer
        .render_viewport_cached_with_options(
            &doc,
            &request,
            &DisplayOptions {
                filter: DisplayFilter::Auto,
                rotation_degrees: 0.0,
                checkerboard: true,
                checker_size: 4.0,
            },
        )
        .expect("damier");
    // Hors canevas et sous la transparence : damier opaque alterné.
    assert_eq!(frame_pixel(&checker, 0, 0).a, 255);
    assert_eq!(frame_pixel(&checker, 5, 0).a, 255);
    assert_ne!(frame_pixel(&checker, 0, 0), frame_pixel(&checker, 5, 0));
    assert_eq!(
        frame_pixel(&checker, 24, 24),
        Rgba8::rgb(240, 120, 40),
        "le contenu opaque reste intact au-dessus du damier"
    );

    // Rotation 90° autour du centre : le carré central reste au centre et
    // les coins hors canevas restent transparents sans damier.
    let rotated = renderer
        .render_viewport_cached_with_options(
            &doc,
            &request,
            &DisplayOptions {
                filter: DisplayFilter::Bilinear,
                rotation_degrees: 90.0,
                checkerboard: false,
                checker_size: 8.0,
            },
        )
        .expect("rotation");
    assert_eq!(frame_pixel(&rotated, 0, 0), Rgba8::TRANSPARENT);
    assert_eq!(frame_pixel(&rotated, 24, 24), Rgba8::rgb(240, 120, 40));
    assert_ne!(rotated.pixels, plain.pixels);

    // Les quatre filtres restent fonctionnels sur un zoom 2:1 ; le filtre
    // nearest conserve la parité exacte avec le rééchantillonnage CPU.
    let zoom_request = RenderRequest {
        viewport: Viewport {
            x: 4.0,
            y: 4.0,
            width: 16.0,
            height: 16.0,
            out_width: 32,
            out_height: 32,
        },
        dirty: Vec::new(),
    };
    for filter in [
        DisplayFilter::Nearest,
        DisplayFilter::Bilinear,
        DisplayFilter::Trilinear,
        DisplayFilter::Auto,
    ] {
        let actual = renderer
            .render_viewport_cached_with_options(
                &doc,
                &zoom_request,
                &DisplayOptions {
                    filter,
                    ..DisplayOptions::default()
                },
            )
            .expect("filtre");
        if filter == DisplayFilter::Nearest {
            assert_parity(
                &cpu_viewport(&doc, &zoom_request),
                &actual,
                "filtre nearest",
            );
        }
        assert_eq!(frame_pixel(&actual, 0, 0).a, 0);
        assert!(!actual.pixels.iter().all(|byte| *byte == 0));
    }
    // Toutes ces variations de caméra/options ont réutilisé le canevas.
    assert_eq!(renderer.canvas_cache_builds(), 1);
    assert_eq!(renderer.canvas_cache_hits(), 2 + 4);
}

#[test]
fn mise_a_jour_partielle_par_tuiles_et_mips_garde_la_parite() {
    let Some(mut renderer) = gpu_or_skip() else {
        return;
    };
    let Some(mut reference) = gpu_or_skip() else {
        return;
    };
    let (width, height) = (640, 512);
    let make_grid = |variant: u8| {
        grid(width, height, move |x, y| {
            let left = x < 64 && y < 64;
            if left && variant == 1 {
                Rgba8::new(250, 40, 40, 255)
            } else {
                Rgba8::new(
                    (30 + x / 3) as u8,
                    (40 + y / 2) as u8,
                    (90 + ((x + y) % 64) * 2) as u8,
                    255,
                )
            }
        })
    };
    let make_doc = |variant: u8, revision: u64| {
        let mut content = ContentMap::new();
        content.set_raster("fond", make_grid(variant));
        document(width, height, &[raster_layer("fond")], &content, revision)
    };
    let request = RenderRequest {
        viewport: Viewport::fit(width, height, width, height),
        dirty: Vec::new(),
    };
    let doc0 = make_doc(0, 70);
    let frame0 = renderer
        .render_viewport_cached(&doc0, &request)
        .expect("canevas initial");
    assert_parity(&cpu_viewport(&doc0, &request), &frame0, "initial");
    assert_eq!(renderer.canvas_cache_builds(), 1);
    assert_eq!(renderer.canvas_partial_updates(), 0);
    let mips_after_initial = renderer.canvas_mip_updates();

    // Modification localisée dans le chunk gauche (64×64 < chunk 512) :
    // seuls les chunks/mips concernés sont mis à jour, sans reconstruction.
    let doc1 = make_doc(1, 71);
    let dirty_request = RenderRequest {
        viewport: request.viewport,
        dirty: vec![pixelity_core::Rect::new(0, 0, 64, 64)],
    };
    let frame1 = renderer
        .render_viewport_cached(&doc1, &dirty_request)
        .expect("mise à jour partielle");
    assert_parity(
        &cpu_viewport(&doc1, &request),
        &frame1,
        "partiel tuile gauche",
    );
    assert_eq!(
        renderer.canvas_cache_builds(),
        1,
        "la mise à jour partielle ne doit pas reconstruire le canevas"
    );
    assert_eq!(renderer.canvas_partial_updates(), 1);
    assert_eq!(
        renderer.canvas_mip_updates(),
        mips_after_initial,
        "en 1:1 nearest, la mise à jour partielle ne régénère aucun mip (différée)"
    );
    assert_eq!(frame_pixel(&frame1, 8, 8), Rgba8::new(250, 40, 40, 255));
    assert_eq!(
        frame_pixel(&frame1, 520, 64),
        frame_pixel(&frame0, 520, 64),
        "le chunk droit non sale doit rester intact"
    );

    // Une frame caméra sans dirty réutilise ensuite le canevas mis à jour,
    // par le chemin rapide et sans recréer le bind group d'affichage.
    let hits_before = renderer.canvas_cache_hits();
    let fast_skips_before = renderer.canvas_fast_plan_skips();
    let bind_group_builds_before = renderer.display_bind_group_builds();
    let frame1_hit = renderer
        .render_viewport_cached(&doc1, &request)
        .expect("hit après partiel");
    assert_parity(
        &cpu_viewport(&doc1, &request),
        &frame1_hit,
        "hit après partiel",
    );
    assert_eq!(renderer.canvas_cache_hits(), hits_before + 1);
    assert_eq!(renderer.canvas_fast_plan_skips(), fast_skips_before + 1);
    assert_eq!(
        renderer.display_bind_group_builds(),
        bind_group_builds_before
    );
    assert_eq!(renderer.canvas_cache_builds(), 1);

    // Zoom arrière (mips niveau 1) : comparer à un canevas reconstruit à neuf
    // sur le même document avec le même filtre trilinéaire.
    let zoom = RenderRequest {
        viewport: Viewport {
            x: 0.0,
            y: 0.0,
            width: width as f32 as f64,
            height: height as f32 as f64,
            out_width: width / 2,
            out_height: height / 2,
        },
        dirty: Vec::new(),
    };
    let options = DisplayOptions {
        filter: DisplayFilter::Trilinear,
        ..DisplayOptions::default()
    };
    let partial_zoom = renderer
        .render_viewport_cached_with_options(&doc1, &zoom, &options)
        .expect("zoom mips partielles");
    assert!(
        renderer.canvas_mip_updates() > mips_after_initial,
        "le zoom arrière régénère paresseusement les mips requis"
    );
    let fresh_zoom = reference
        .render_viewport_cached_with_options(&doc1, &zoom, &options)
        .expect("zoom mips complètes");
    let mut max_diff = 0i32;
    for (a, b) in partial_zoom.pixels.iter().zip(fresh_zoom.pixels.iter()) {
        max_diff = max_diff.max((*a as i32 - *b as i32).abs());
    }
    assert!(
        max_diff <= 2,
        "les mips partielles doivent rester équivalentes au canevas complet (écart max {max_diff})"
    );

    // Pendant un drag actif, une dirty-rect partielle met aussi à jour le
    // canevas par tuiles/mips (pas de reconstruction complète).
    renderer.set_moving_layer(Some("fond"));
    let doc_drag = make_doc(0, 73);
    let drag_request = RenderRequest {
        viewport: request.viewport,
        dirty: vec![pixelity_core::Rect::new(0, 0, 64, 64)],
    };
    let drag_frame = renderer
        .render_viewport_cached(&doc_drag, &drag_request)
        .expect("drag partiel canevas");
    assert_parity(
        &cpu_viewport(&doc_drag, &request),
        &drag_frame,
        "drag partiel canevas",
    );
    assert_eq!(renderer.canvas_cache_builds(), 1);
    assert_eq!(renderer.canvas_partial_updates(), 2);
    renderer.set_moving_layer(None);
    let hit_after_drag = renderer
        .render_viewport_cached(&doc_drag, &request)
        .expect("hit après drag");
    assert_parity(
        &cpu_viewport(&doc_drag, &request),
        &hit_after_drag,
        "hit après drag",
    );
    assert_eq!(renderer.canvas_cache_builds(), 1);

    // Dirty couvrant tout le canevas : retour à une reconstruction complète.
    let full_dirty = RenderRequest {
        viewport: request.viewport,
        dirty: vec![pixelity_core::Rect::new(0, 0, width as i32, height as i32)],
    };
    let doc2 = make_doc(0, 72);
    let frame2 = renderer
        .render_viewport_cached(&doc2, &full_dirty)
        .expect("dirty plein canevas");
    assert_parity(
        &cpu_viewport(&doc2, &request),
        &frame2,
        "dirty plein canevas",
    );
    assert_eq!(
        renderer.canvas_cache_builds(),
        2,
        "un dirty plein canevas reconstruit entièrement"
    );
    assert_eq!(renderer.canvas_partial_updates(), 2);
}
