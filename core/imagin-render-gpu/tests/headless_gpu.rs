//! Tests headless GPU : initialisation, parité CPU vs GPU sur mires simples,
//! viewport/crop, masques, transformations et erreurs typées.
//!
//! Si aucun adaptateur GPU n'est disponible sur la machine (CI sans GPU,
//! conteneur sans pilote Vulkan/Metal/GLES), chaque test affiche un message de
//! saut et réussit sans bloquer : `GpuRenderer::new()` renvoie alors une
//! erreur `NoAdapter`/`DeviceRequest`.

use std::sync::Arc;

use imagin_app::ports::{RenderRequest, Renderer};
use imagin_core::{
    compare_images, compose_document, Affine, BlendMode, ContentMap, DocModel, Layer, LayerKind,
    Rgba8, TileGrid, Viewport,
};
use imagin_render_gpu::{GpuError, GpuRenderer};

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

trait FrameAccess {
    fn width(&self) -> u32;
    fn height(&self) -> u32;
    fn revision(&self) -> u64;
    fn pixels(&self) -> &[u8];
}

impl FrameAccess for imagin_core::Frame {
    fn width(&self) -> u32 {
        self.width
    }
    fn height(&self) -> u32 {
        self.height
    }
    fn revision(&self) -> u64 {
        self.revision
    }
    fn pixels(&self) -> &[u8] {
        &self.pixels
    }
}

impl FrameAccess for imagin_app::ports::Frame {
    fn width(&self) -> u32 {
        self.width
    }
    fn height(&self) -> u32 {
        self.height
    }
    fn revision(&self) -> u64 {
        self.revision
    }
    fn pixels(&self) -> &[u8] {
        &self.pixels
    }
}

fn frame_pixel(frame: &impl FrameAccess, x: u32, y: u32) -> Rgba8 {
    let offset = ((y * frame.width() + x) as usize) * 4;
    let pixels = frame.pixels();
    Rgba8::new(
        pixels[offset],
        pixels[offset + 1],
        pixels[offset + 2],
        pixels[offset + 3],
    )
}

/// Compare deux frames RGBA8 : métriques perceptuelles (ΔE00/SSIM) et écart
/// maximal par canal (alpha compris).
fn assert_parity(expected: &impl FrameAccess, actual: &impl FrameAccess, context: &str) {
    assert_eq!(expected.width(), actual.width(), "{context} : largeur");
    assert_eq!(expected.height(), actual.height(), "{context} : hauteur");
    assert_eq!(
        expected.revision(),
        actual.revision(),
        "{context} : révision"
    );
    assert_eq!(
        expected.pixels().len(),
        actual.pixels().len(),
        "{context} : taille du tampon"
    );
    let metrics = compare_images(expected.pixels(), actual.pixels())
        .unwrap_or_else(|| panic!("{context} : métriques indisponibles"));
    let mut max_channel = 0i32;
    let mut first_diff = None;
    for (index, (left, right)) in expected
        .pixels()
        .chunks_exact(4)
        .zip(actual.pixels().chunks_exact(4))
        .enumerate()
    {
        for channel in 0..4 {
            let delta = (left[channel] as i32 - right[channel] as i32).abs();
            if delta > 0 && first_diff.is_none() {
                first_diff = Some((index, left.to_vec(), right.to_vec()));
            }
            max_channel = max_channel.max(delta);
        }
    }
    assert!(
        metrics.delta_e_mean <= 1.5,
        "{context} : ΔE00 moyen {:.3} > 1,5 (écart canal max {max_channel}, premier écart {first_diff:?})",
        metrics.delta_e_mean
    );
    assert!(
        metrics.delta_e_max <= 4.0,
        "{context} : ΔE00 max {:.3} > 4,0 (écart canal max {max_channel}, premier écart {first_diff:?})",
        metrics.delta_e_max
    );
    assert!(
        metrics.ssim >= 0.995,
        "{context} : SSIM {:.4} < 0,995 (écart canal max {max_channel})",
        metrics.ssim
    );
    assert!(
        max_channel <= 3,
        "{context} : écart canal max {max_channel} > 3 (premier écart {first_diff:?})"
    );
}

fn assert_transparent(frame: &impl FrameAccess, context: &str) {
    assert!(
        frame.pixels().iter().all(|byte| *byte == 0),
        "{context} : frame attendue entièrement transparente"
    );
}

fn document(width: u32, height: u32, layers: &[Layer], content: &ContentMap) -> DocModel {
    DocModel::from_layers(width, height, layers, content, 7)
}

// --- initialisation / capacités -------------------------------------------

#[test]
fn initialisation_headless_et_capacites() {
    let Some(renderer) = gpu_or_skip() else {
        return;
    };
    let capabilities = renderer.capabilities();
    assert!(capabilities.max_texture_dimension_2d >= 2048);
    assert!(capabilities.supports_blend(BlendMode::Normal));
    assert!(capabilities.supports_blend(BlendMode::PassThrough));
    assert!(!capabilities.supports_blend(BlendMode::Multiply));
    assert!(capabilities.output_format.contains("RGBA8"));
    assert!(!capabilities.adapter_name.is_empty());
    assert_eq!(imagin_render_gpu::ROLE, "rendu temps réel wgpu");
}

#[test]
fn document_vide_rendu_transparent() {
    let Some(mut renderer) = gpu_or_skip() else {
        return;
    };
    let doc = DocModel::empty(32, 24, 3);
    let frame = renderer.render_document(&doc).expect("frame vide");
    assert_eq!((frame.width, frame.height), (32, 24));
    assert_eq!(frame.revision, 3);
    assert_transparent(&frame, "document vide");
}

// --- parité CPU vs GPU ----------------------------------------------------

#[test]
fn parite_source_over_opacite_et_alpha() {
    let Some(mut renderer) = gpu_or_skip() else {
        return;
    };
    let (width, height) = (64, 48);
    let backdrop = grid(width, height, |x, y| {
        Rgba8::new(
            (x * 255 / width) as u8,
            (y * 255 / height) as u8,
            ((x + y) * 255 / (width + height)) as u8,
            255,
        )
    });
    let foreground = grid(width, height, |x, y| {
        if x < 8 || y < 6 {
            Rgba8::TRANSPARENT
        } else {
            Rgba8::new(230, (40 + x * 3) as u8, (220 - y * 2) as u8, 128)
        }
    });
    let mut content = ContentMap::new();
    content.set_raster("fond", Arc::clone(&backdrop));
    content.set_raster("source", Arc::clone(&foreground));
    let mut source = raster_layer("source");
    source.opacity = 0.75;
    let layers = [source, raster_layer("fond")];
    let doc = document(width, height, &layers, &content);

    let expected = compose_document(&doc);
    let actual = renderer.render_document(&doc).expect("rendu GPU");
    assert_parity(&expected, &actual, "source-over + opacité");
    assert!(renderer.last_draw_count() >= 2);
}

#[test]
fn parite_masque_alpha_gradient() {
    let Some(mut renderer) = gpu_or_skip() else {
        return;
    };
    let (width, height) = (64, 64);
    let backdrop = grid(width, height, |_, _| Rgba8::rgb(18, 52, 96));
    let foreground = grid(width, height, |x, y| {
        Rgba8::new((40 + x * 3) as u8, (210 - y * 2) as u8, 120, 255)
    });
    let mask = grid(width, height, |x, y| {
        let value = ((x * 255 / width) + (y * 128 / height)).min(255) as u8;
        Rgba8::new(value, value, value, 255)
    });
    let mut content = ContentMap::new();
    content.set_raster("fond", Arc::clone(&backdrop));
    content.set_raster("source", Arc::clone(&foreground));
    content.set_mask("source", Arc::clone(&mask));
    let layers = [raster_layer("source"), raster_layer("fond")];
    let doc = document(width, height, &layers, &content);

    let expected = compose_document(&doc);
    let actual = renderer.render_document(&doc).expect("rendu GPU");
    assert_parity(&expected, &actual, "masque alpha");
}

#[test]
fn parite_transformations_affines() {
    let Some(mut renderer) = gpu_or_skip() else {
        return;
    };
    let (width, height) = (64, 64);
    let content_grid = grid(width, height, |x, y| {
        if (x / 8 + y / 8) % 2 == 0 {
            Rgba8::rgb(220, 60, 40)
        } else {
            Rgba8::new(40, 120, 230, 180)
        }
    });

    // Translation entière : échantillonnage exact au pixel.
    let mut content = ContentMap::new();
    content.set_raster("calque", Arc::clone(&content_grid));
    let mut translated = raster_layer("calque");
    translated.transform = Affine::translation(9.0, -5.0);
    let doc = document(width, height, &[translated], &content);
    let expected = compose_document(&doc);
    let actual = renderer.render_document(&doc).expect("rendu GPU");
    assert_parity(&expected, &actual, "translation entière");

    // Translation fractionnaire + échelle : échantillonnage bilinéaire.
    let mut scaled = raster_layer("calque");
    scaled.transform = Affine::translation(2.5, 1.25) * Affine::scale(0.8);
    let doc = document(width, height, &[scaled], &content);
    let expected = compose_document(&doc);
    let actual = renderer.render_document(&doc).expect("rendu GPU");
    assert_parity(&expected, &actual, "transformation bilinéaire");
}

#[test]
fn parite_viewport_pan_et_crop_document() {
    let Some(mut renderer) = gpu_or_skip() else {
        return;
    };
    let (width, height) = (96, 64);
    let pattern = grid(width, height, |x, y| {
        Rgba8::new((x * 2) as u8, (y * 3) as u8, ((x ^ y) * 5) as u8, 255)
    });
    let mut content = ContentMap::new();
    content.set_raster("calque", Arc::clone(&pattern));
    let doc = document(width, height, &[raster_layer("calque")], &content);

    // Pan 1:1 : la sortie doit être la sous-région exacte du rendu CPU.
    let full_cpu = compose_document(&doc);
    let viewport = Viewport {
        x: 16.0,
        y: 8.0,
        width: 32.0,
        height: 24.0,
        out_width: 32,
        out_height: 24,
    };
    let request = RenderRequest {
        viewport,
        dirty: Vec::new(),
    };
    let gpu = renderer
        .render_viewport(&doc, &request)
        .expect("rendu viewport GPU");
    let mut expected_pixels = Vec::with_capacity(32 * 24 * 4);
    for y in 8..32 {
        let start = ((y * width + 16) as usize) * 4;
        expected_pixels.extend_from_slice(&full_cpu.pixels[start..start + 32 * 4]);
    }
    let expected = imagin_app::ports::Frame {
        width: 32,
        height: 24,
        pixels: expected_pixels,
        revision: doc.revision,
        dirty: Vec::new(),
    };
    assert_parity(&expected, &gpu, "viewport pan 1:1");
    assert_eq!(gpu.dirty.len(), 1);
    assert_eq!(gpu.dirty[0].width, 32);

    // Viewport hors document : frame transparente sans erreur.
    let outside = RenderRequest {
        viewport: Viewport {
            x: 500.0,
            y: 500.0,
            width: 16.0,
            height: 16.0,
            out_width: 16,
            out_height: 16,
        },
        dirty: Vec::new(),
    };
    let frame = renderer
        .render_viewport(&doc, &outside)
        .expect("viewport hors document");
    assert_transparent(&frame, "viewport hors document");
}

#[test]
fn parite_vue_de_document_recadree() {
    let Some(mut renderer) = gpu_or_skip() else {
        return;
    };
    // Sortie 32x24, source 48x40, vue = translation (8, 4) sortie → source.
    let content_grid = grid(48, 40, |x, y| {
        Rgba8::new((x * 5) as u8, (y * 6) as u8, ((x + y) * 3) as u8, 255)
    });
    let mut content = ContentMap::new();
    content.set_raster("calque", Arc::clone(&content_grid));
    let layers = vec![raster_layer("calque")];
    let doc = DocModel::from_layers_with_view(
        32,
        24,
        48,
        40,
        Affine::translation(8.0, 4.0),
        &layers,
        &content,
        9,
    );
    let expected = compose_document(&doc);
    let actual = renderer.render_document(&doc).expect("rendu GPU");
    assert_parity(&expected, &actual, "vue recadrée");
}

#[test]
fn erreur_typee_pour_mode_de_fusion_non_supporte() {
    let Some(mut renderer) = gpu_or_skip() else {
        return;
    };
    let content_grid = grid(16, 16, |_, _| Rgba8::rgb(120, 80, 200));
    let mut content = ContentMap::new();
    content.set_raster("calque", Arc::clone(&content_grid));
    let mut layer = raster_layer("calque");
    layer.blend = BlendMode::Multiply.label().to_string();
    let doc = document(16, 16, &[layer], &content);
    let viewport = Viewport::fit(16, 16, 16, 16);
    let error = renderer
        .try_render_viewport(
            &doc,
            &RenderRequest {
                viewport,
                dirty: Vec::new(),
            },
        )
        .expect_err("mode non supporté");
    assert_eq!(
        error,
        GpuError::UnsupportedBlendMode {
            mode: "multiply".to_string()
        }
    );
    assert_eq!(error.code(), "gpu_unsupported");

    // Via le port Renderer, l'erreur devient une SessionError typée.
    let port_error = renderer.render_document(&doc).expect_err("port");
    assert_eq!(port_error.code, "gpu_unsupported");
}

#[test]
fn couleur_unie_et_transparence_sans_derive() {
    let Some(mut renderer) = gpu_or_skip() else {
        return;
    };
    let content_grid = grid(32, 16, |x, _| {
        if x < 16 {
            Rgba8::new(255, 0, 0, 255)
        } else {
            Rgba8::TRANSPARENT
        }
    });
    let mut content = ContentMap::new();
    content.set_raster("calque", Arc::clone(&content_grid));
    let doc = document(32, 16, &[raster_layer("calque")], &content);
    let frame = renderer.render_document(&doc).expect("rendu GPU");
    assert_eq!(frame_pixel(&frame, 3, 4), Rgba8::new(255, 0, 0, 255));
    assert_eq!(frame_pixel(&frame, 20, 4), Rgba8::TRANSPARENT);
}
