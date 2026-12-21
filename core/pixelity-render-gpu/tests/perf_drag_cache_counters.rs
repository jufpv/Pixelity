//! Garde-fous de performance du pipeline de déplacement de calque (M9).
//!
//! Vérifie que les caches GPU « sous le calque déplacé » (backdrop) et
//! « suffixe au-dessus » ne sont construits qu'une fois par geste, puis
//! réutilisés pour chaque frame de translation, et invalidés proprement en fin
//! de geste. Les compteurs `drag_cache_builds()` / `suffix_cache_builds()` et
//! `used_drag_cache()` sont exposés par `GpuRenderer` à des fins de diagnostic
//! et de test.
//!
//! Comme les autres tests headless, le test est ignoré explicitement (sortie
//! 0 avec message SKIP) si aucun adaptateur GPU n'est disponible.

use std::sync::Arc;

use pixelity_app::ports::{RenderRequest, Renderer};
use pixelity_core::{Affine, ContentMap, DocModel, Layer, LayerKind, Rgba8, TileGrid, Viewport};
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

fn grid(width: u32, height: u32, pixel: impl FnMut(u32, u32) -> Rgba8) -> Arc<TileGrid> {
    Arc::new(TileGrid::from_fn(width, height, pixel))
}

fn raster_layer(id: &str) -> Layer {
    Layer::new(id, id, LayerKind::Raster)
}

fn document(width: u32, height: u32, layers: &[Layer], content: &ContentMap) -> DocModel {
    DocModel::from_layers(width, height, layers, content, 7)
}

#[test]
fn caches_sous_et_suffixe_reutilises_pendant_le_drag_puis_invalides() {
    let Some(mut renderer) = gpu_or_skip() else {
        return;
    };
    let (width, height) = (128, 96);
    let backdrop = grid(width, height, |x, y| {
        Rgba8::new((18 + x * 2) as u8, (36 + y * 2) as u8, 110, 255)
    });
    let moving = grid(32, 24, |x, y| {
        Rgba8::new((110 + x * 4) as u8, 44, (220 - y * 5) as u8, 220)
    });
    // Deux calques Normal au-dessus du calque déplacé : le suffixe doit être
    // composé une seule fois puis fusionné en une passe par frame.
    let top_band = grid(width, height, |_x, y| {
        if y < 18 {
            Rgba8::new(240, 230, 60, 180)
        } else {
            Rgba8::TRANSPARENT
        }
    });
    let top_corner = grid(width, height, |x, y| {
        if x >= width - 24 && y >= height - 24 {
            Rgba8::new(30, 210, 180, 200)
        } else {
            Rgba8::TRANSPARENT
        }
    });
    let mut content = ContentMap::new();
    content.set_raster("fond", Arc::clone(&backdrop));
    content.set_raster("mobile", Arc::clone(&moving));
    content.set_raster("haut-bande", Arc::clone(&top_band));
    content.set_raster("haut-coin", Arc::clone(&top_corner));

    let layers_for = |offset: f32| {
        let mut mobile = raster_layer("mobile");
        mobile.transform = Affine::translation(offset, 12.0);
        [
            raster_layer("haut-coin"),
            raster_layer("haut-bande"),
            mobile,
            raster_layer("fond"),
        ]
    };
    let viewport = Viewport::fit(width, height, width, height);
    let request = RenderRequest {
        viewport,
        dirty: Vec::new(),
    };

    renderer.set_moving_layer(Some("mobile"));

    // 6 frames de translation : une seule construction de chaque cache.
    let mut frames = Vec::new();
    for step in 0..6 {
        let offset = 8.0 + step as f32 * 5.0;
        let doc = document(width, height, &layers_for(offset), &content);
        let frame = renderer
            .render_viewport(&doc, &request)
            .expect("frame GPU pendant le drag");
        assert_eq!((frame.width, frame.height), (width, height));
        assert!(frame.pixels.iter().any(|byte| *byte != 0));
        assert!(
            renderer.used_drag_cache(),
            "le cache du fond doit être actif à l'étape {step}"
        );
        assert_eq!(
            renderer.drag_cache_builds(),
            1,
            "le cache du fond ne doit être construit qu'une fois (étape {step})"
        );
        assert_eq!(
            renderer.suffix_cache_builds(),
            1,
            "le cache du suffixe ne doit être construit qu'une fois (étape {step})"
        );
        frames.push(frame.pixels);
    }
    for pair in frames.windows(2) {
        assert_ne!(
            pair[0], pair[1],
            "chaque translation doit déplacer le calque"
        );
    }
    eprintln!("PERF gpu_drag_cache drag_builds=1 suffix_builds=1 frames=6 used_drag_cache=true");

    // Fin de geste : aucun cache n'est reconstruit pour la frame finale.
    renderer.set_moving_layer(None);
    let doc = document(width, height, &layers_for(33.0), &content);
    let final_frame = renderer
        .render_viewport(&doc, &request)
        .expect("frame finale GPU");
    assert!(!renderer.used_drag_cache());
    assert_eq!(renderer.drag_cache_builds(), 1);
    assert_eq!(renderer.suffix_cache_builds(), 1);
    assert!(final_frame.pixels.iter().any(|byte| *byte != 0));

    // Un nouveau geste réutilise les checkpoints du cache incrémental
    // persistant (aucune reconstruction tant que le contexte reste valide).
    renderer.set_moving_layer(Some("mobile"));
    for step in 0..2 {
        let offset = 20.0 + step as f32 * 4.0;
        let doc = document(width, height, &layers_for(offset), &content);
        let frame = renderer
            .render_viewport(&doc, &request)
            .expect("frame GPU second geste");
        assert!(frame.pixels.iter().any(|byte| *byte != 0));
        assert!(renderer.used_drag_cache());
        assert_eq!(renderer.drag_cache_builds(), 1);
        assert_eq!(renderer.suffix_cache_builds(), 1);
    }
    eprintln!(
        "PERF gpu_drag_cache second_geste drag_builds=1 suffix_builds=1 frames=2 (checkpoints réutilisés)"
    );
}
