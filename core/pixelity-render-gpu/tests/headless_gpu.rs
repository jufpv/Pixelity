//! Tests headless GPU : initialisation, parité CPU vs GPU sur mires simples,
//! viewport/crop, masques, transformations et erreurs typées.
//!
//! Si aucun adaptateur GPU n'est disponible sur la machine (CI sans GPU,
//! conteneur sans pilote Vulkan/Metal/GLES), chaque test affiche un message de
//! saut et réussit sans bloquer : `GpuRenderer::new()` renvoie alors une
//! erreur `NoAdapter`/`DeviceRequest`.

use std::sync::Arc;

use pixelity_app::ports::{RenderRequest, Renderer};
use std::collections::BTreeSet;

use pixelity_app::demo;
use pixelity_core::{
    compare_images, compose_document, descriptor, AdjustmentInfo, AdjustmentOp, Affine, Bevel,
    BlendMode, ColorProfile, ContentMap, ControlStore, DocModel, DropShadow, EffectInstance, Fill,
    FillRule, Glow, GradientStop, InnerShadow, Layer, LayerKind, LayerStyle, PathNode, PathStroke,
    Rect, Rgba8, Satin, StrokePosition, StyleStroke, Subpath, TextData, TileGrid, Vec2, VectorData,
    VectorPath, Viewport,
};
use pixelity_render_cpu::CpuRenderer;
use pixelity_render_gpu::{GpuError, GpuRenderer};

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

impl FrameAccess for pixelity_core::Frame {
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

impl FrameAccess for pixelity_app::ports::Frame {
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

fn adjustment_op(
    id: &str,
    owner_id: &str,
    configure: impl FnOnce(&mut ControlStore),
) -> AdjustmentOp {
    let descriptor = descriptor(id).unwrap_or_else(|| panic!("réglage inconnu : {id}"));
    let info = AdjustmentInfo::new(
        descriptor.id,
        descriptor.name,
        descriptor.category,
        descriptor.summary,
    );
    let mut controls = ControlStore::new();
    configure(&mut controls);
    AdjustmentOp::resolve(&info, owner_id, &controls)
}

fn adjustment_document(
    width: u32,
    height: u32,
    layers: &[Layer],
    content: &ContentMap,
    adjustments: &[(String, AdjustmentOp)],
    revision: u64,
) -> DocModel {
    DocModel::from_layers_with_render(
        width,
        height,
        width,
        height,
        Affine::IDENTITY,
        ColorProfile::Srgb,
        layers,
        content,
        adjustments,
        revision,
    )
}

fn cpu_frame(doc: &DocModel) -> pixelity_app::ports::Frame {
    CpuRenderer::new()
        .render_document(doc)
        .expect("frame CPU de référence")
}

fn rect_path(x: f32, y: f32, width: f32, height: f32) -> VectorPath {
    VectorPath {
        subpaths: vec![Subpath {
            nodes: vec![
                PathNode::corner(Vec2::new(x, y)),
                PathNode::corner(Vec2::new(x + width, y)),
                PathNode::corner(Vec2::new(x + width, y + height)),
                PathNode::corner(Vec2::new(x, y + height)),
            ],
            closed: true,
        }],
    }
}

fn solid_vector(path: VectorPath, color: Rgba8) -> VectorData {
    VectorData {
        shape: None,
        path,
        fill: Some(Fill::Solid(color)),
        stroke: None,
        fill_rule: FillRule::NonZero,
        fills: Vec::new(),
        strokes: Vec::new(),
    }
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
    assert!(capabilities.supports_blend(BlendMode::Multiply));
    assert!(capabilities.supports_blend(BlendMode::Hue));
    assert!(capabilities.supports_blend(BlendMode::Color));
    assert_eq!(capabilities.blend_modes.len(), BlendMode::ALL.len());
    assert!(capabilities.output_format.contains("RGBA8"));
    assert!(!capabilities.adapter_name.is_empty());
    assert_eq!(pixelity_render_gpu::ROLE, "rendu temps réel wgpu");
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
fn resolve_premultiplie_parite_avec_le_contrat_droit() {
    let Some(mut renderer) = gpu_or_skip() else {
        return;
    };
    let (width, height) = (64, 48);
    let foreground = grid(width, height, |x, y| {
        if x < 8 || y < 6 {
            Rgba8::TRANSPARENT
        } else {
            let alpha = (24 + (x * 4 + y * 2) % 232) as u8;
            Rgba8::new(230, (40 + x * 3) as u8, (220 - y * 2) as u8, alpha)
        }
    });
    let mut content = ContentMap::new();
    content.set_raster("source", Arc::clone(&foreground));
    let doc = document(width, height, &[raster_layer("source")], &content);

    let straight = renderer.render_document(&doc).expect("rendu GPU droit");
    assert!(!straight.premultiplied);
    renderer.set_premultiplied_output(true);
    let premultiplied = renderer
        .render_document(&doc)
        .expect("rendu GPU prémultiplié");
    assert!(premultiplied.premultiplied);
    assert_eq!(premultiplied.pixels.len(), straight.pixels.len());

    let mut max_delta = 0i32;
    for (straight_px, premul_px) in straight
        .pixels
        .chunks_exact(4)
        .zip(premultiplied.pixels.chunks_exact(4))
    {
        let alpha = straight_px[3] as u32;
        let expected = [
            ((straight_px[0] as u32 * alpha + 127) / 255) as i32,
            ((straight_px[1] as u32 * alpha + 127) / 255) as i32,
            ((straight_px[2] as u32 * alpha + 127) / 255) as i32,
            alpha as i32,
        ];
        for channel in 0..4 {
            max_delta = max_delta.max((premul_px[channel] as i32 - expected[channel]).abs());
        }
        if alpha == 0 {
            assert_eq!(premul_px, &[0, 0, 0, 0], "transparent doit rester nul");
        }
        assert!(
            premul_px[..3]
                .iter()
                .all(|channel| *channel as u32 <= alpha.max(1)),
            "canal prémultiplié supérieur à l'alpha"
        );
    }
    assert!(
        max_delta <= 2,
        "parité prémultipliée GPU : écart max {max_delta} > 2"
    );
    // Retour au contrat droit sans réutiliser la cible prémultipliée.
    renderer.set_premultiplied_output(false);
    let straight_again = renderer
        .render_document(&doc)
        .expect("rendu GPU droit après prémultiplié");
    assert!(!straight_again.premultiplied);
    assert_eq!(straight_again.pixels, straight.pixels);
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
fn parite_opacite_remplissage_et_parametres_masque() {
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
    let mut source = raster_layer("source");
    source.fill_opacity = 0.6;
    source.mask_density = 0.7;
    source.mask_feather = 1.5;
    source.mask_inverted = true;
    let layers = [source, raster_layer("fond")];
    let doc = document(width, height, &layers, &content);

    let expected = compose_document(&doc);
    let actual = renderer.render_document(&doc).expect("rendu GPU");
    assert_parity(&expected, &actual, "opacité de remplissage et masque PSD");
}

fn vector_mask_rect(x: f32, y: f32, width: f32, height: f32) -> VectorData {
    VectorData {
        shape: None,
        path: rect_path(x, y, width, height),
        fill: None,
        stroke: None,
        fill_rule: FillRule::NonZero,
        fills: Vec::new(),
        strokes: Vec::new(),
    }
}

#[test]
fn parite_fill_opacity_avec_styles_effets_fill_et_clipping() {
    let Some(mut renderer) = gpu_or_skip() else {
        return;
    };
    let (width, height) = (96, 72);

    // Cas 1 : calque raster stylé (contour + ombre) avec effet non destructif
    // et fill_opacity intermédiaire. L'asset CPU pré-atténue le contenu avant
    // style/effet ; le GPU ne doit pas réappliquer fill_opacity une seconde
    // fois (uniforme à 1 pour les nœuds dont l'asset est préparé).
    let backdrop = grid(width, height, |x, y| {
        Rgba8::new((24 + x) as u8, (40 + y * 2) as u8, 96, 255)
    });
    let shape = grid(width, height, |x, y| {
        if (18..58).contains(&x) && (14..46).contains(&y) {
            Rgba8::new((200 + x) as u8, 90, 40, 230)
        } else {
            Rgba8::TRANSPARENT
        }
    });
    let mut content = ContentMap::new();
    content.set_raster("fond", Arc::clone(&backdrop));
    content.set_raster("forme", Arc::clone(&shape));

    let style = LayerStyle {
        stroke: Some(StyleStroke {
            color: Rgba8::rgb(250, 220, 40),
            width: 4.0,
            position: StrokePosition::Outside,
        }),
        shadows: vec![DropShadow {
            color: Rgba8::new(0, 0, 0, 190),
            offset_x: 9.0,
            offset_y: 7.0,
            blur: 2.0,
            spread: 0.0,
        }],
        fill: None,

        ..LayerStyle::default()
    };
    let mut controls = ControlStore::new();
    controls.set_number("effect:fx-post", "levels", 5.0);
    let styled = Layer::new("forme", "Forme stylée", LayerKind::Raster)
        .with_styles(style.clone())
        .with_effects(vec![EffectInstance::new("fx-post", "posterize")])
        .with_fill_opacity(0.55);
    let doc = DocModel::from_layers(width, height, &[styled, raster_layer("fond")], &content, 51)
        .with_effect_controls(controls);
    let expected = cpu_frame(&doc);
    let actual = renderer.render_document(&doc).expect("rendu GPU stylé");
    assert_parity(&expected, &actual, "fill_opacity + style + effet");

    // Cas 2 : calque Fill stylé avec masque vectoriel et fill_opacity.
    let fill_mask = VectorData {
        shape: None,
        path: rect_path(14.0, 12.0, 36.0, 28.0),
        fill: None,
        stroke: None,
        fill_rule: FillRule::NonZero,

        fills: Vec::new(),
        strokes: Vec::new(),
    };
    let fill_layer = Layer::new("remplir", "Remplissage", LayerKind::Fill)
        .with_fill(Fill::Solid(Rgba8::rgb(50, 190, 110)))
        .with_vector_mask(fill_mask)
        .with_styles(style.clone())
        .with_fill_opacity(0.5);
    let fill_layers = vec![fill_layer, raster_layer("fond")];
    let mut fill_content = ContentMap::new();
    fill_content.set_raster("fond", Arc::clone(&backdrop));
    let fill_doc = DocModel::from_layers(width, height, &fill_layers, &fill_content, 52);
    let expected = cpu_frame(&fill_doc);
    let actual = renderer.render_document(&fill_doc).expect("rendu GPU Fill");
    assert_parity(&expected, &actual, "fill_opacity + calque Fill stylé");

    // Cas 3 : grappe écrêtée dans un groupe isolé, base stylée avec
    // fill_opacity (l'alpha de la base écrêtée doit refléter le contenu
    // atténué) et calque écrêté au-dessus.
    let clipped_content = grid(width, height, |x, y| {
        if (x / 5 + y / 5) % 2 == 0 {
            Rgba8::new(240, 80, (40 + y * 2) as u8, 190)
        } else {
            Rgba8::TRANSPARENT
        }
    });
    let mut clipped = Layer::new("ecrante", "Écrêté", LayerKind::Raster);
    clipped.depth = 1;
    clipped.clipping = true;
    let mut base = Layer::new("base", "Base", LayerKind::Raster)
        .with_styles(style)
        .with_fill_opacity(0.6);
    base.depth = 1;
    let mut group = Layer::new("grp", "Groupe isolé", LayerKind::Group);
    group.opacity = 0.8;
    let mut clip_content = ContentMap::new();
    clip_content.set_raster("fond", Arc::clone(&backdrop));
    clip_content.set_raster("base", Arc::clone(&shape));
    clip_content.set_raster("ecrante", clipped_content);
    let clip_layers = [group, clipped, base, raster_layer("fond")];
    let clip_doc = DocModel::from_layers(width, height, &clip_layers, &clip_content, 53);
    let expected = cpu_frame(&clip_doc);
    let actual = renderer
        .render_document(&clip_doc)
        .expect("rendu GPU clipping fill_opacity");
    assert_parity(&expected, &actual, "fill_opacity + style + clipping/groupe");
}

#[test]
fn parite_masque_vectoriel_calque_et_parametres() {
    let Some(mut renderer) = gpu_or_skip() else {
        return;
    };
    let (width, height) = (64, 64);
    let backdrop = grid(width, height, |_, _| Rgba8::rgb(18, 52, 96));
    let foreground = grid(width, height, |x, y| {
        Rgba8::new((40 + x * 3) as u8, (210 - y * 2) as u8, 120, 255)
    });
    let mut content = ContentMap::new();
    content.set_raster("fond", Arc::clone(&backdrop));
    content.set_raster("source", Arc::clone(&foreground));
    let mut source =
        raster_layer("source").with_vector_mask(vector_mask_rect(16.0, 12.0, 32.0, 24.0));
    source.mask_density = 0.7;
    source.mask_feather = 1.5;
    source.mask_inverted = true;
    let layers = [source, raster_layer("fond")];
    let doc = document(width, height, &layers, &content);

    let expected = cpu_frame(&doc);
    let actual = renderer.render_document(&doc).expect("rendu GPU");
    assert_parity(&expected, &actual, "masque vectoriel calque + paramètres");
}

#[test]
fn parite_masque_vectoriel_groupe() {
    let Some(mut renderer) = gpu_or_skip() else {
        return;
    };
    let (width, height) = (64, 64);
    let child_content = grid(width, height, |x, y| {
        Rgba8::new((220 - x) as u8, (60 + y) as u8, 140, 255)
    });
    let mut content = ContentMap::new();
    content.set_raster("enfant", Arc::clone(&child_content));
    let mut group = Layer::new("groupe", "Groupe masqué", LayerKind::Group)
        .with_vector_mask(vector_mask_rect(12.0, 8.0, 40.0, 32.0));
    group.mask_feather = 1.0;
    let child = Layer::new("enfant", "Enfant", LayerKind::Raster).with_depth(1);
    let doc = document(width, height, &[group, child], &content);

    let expected = cpu_frame(&doc);
    let actual = renderer.render_document(&doc).expect("rendu GPU");
    assert_parity(&expected, &actual, "masque vectoriel groupe");
}

#[test]
fn parite_masque_vectoriel_combine_et_desactive() {
    let Some(mut renderer) = gpu_or_skip() else {
        return;
    };
    let (width, height) = (64, 64);
    let foreground = grid(width, height, |x, y| {
        Rgba8::new((30 + x * 2) as u8, (90 + y * 2) as u8, 200, 255)
    });
    let bitmap = grid(width, height, |x, _| {
        let value = (x * 4).min(255) as u8;
        Rgba8::new(255 - value, 255 - value, 255 - value, 255)
    });
    let mut content = ContentMap::new();
    content.set_raster("combine", Arc::clone(&foreground));
    content.set_mask("combine", bitmap);
    content.set_raster("desactive", Arc::clone(&foreground));

    let combine = raster_layer("combine").with_vector_mask(vector_mask_rect(8.0, 8.0, 48.0, 48.0));
    let mut desactive =
        raster_layer("desactive").with_vector_mask(vector_mask_rect(8.0, 8.0, 48.0, 48.0));
    desactive.mask_disabled = true;
    desactive.opacity = 0.5;
    let doc = document(width, height, &[desactive, combine], &content);

    let expected = cpu_frame(&doc);
    let actual = renderer.render_document(&doc).expect("rendu GPU");
    assert_parity(&expected, &actual, "masque vectoriel combiné + désactivé");
}

#[test]
fn parite_reglages_psd_courbes_et_niveaux() {
    let Some(mut renderer) = gpu_or_skip() else {
        return;
    };
    let (width, height) = (64, 48);
    let mire = grid(width, height, |x, y| {
        Rgba8::new(
            (20 + x * 3) as u8,
            (40 + y * 4) as u8,
            ((x + y) * 2 % 255) as u8,
            255,
        )
    });
    let mut content = ContentMap::new();
    content.set_raster("mire", Arc::clone(&mire));
    let layers = [
        Layer::new("adj-curves", "Courbes PSD", LayerKind::Adjustment),
        Layer::new("adj-levels", "Niveaux PSD", LayerKind::Adjustment),
        raster_layer("mire"),
    ];
    let adjustments = vec![
        (
            "adj-curves".to_string(),
            adjustment_op("curves", "adj:curves", |controls| {
                controls.set_choice("adj:curves", "interpolation", "Monotone");
                for (index, (x, y)) in [(0.0, 0.0), (0.5, 0.56), (1.0, 1.0)].iter().enumerate() {
                    controls.set_number("adj:curves", &format!("psd.curves.rgb.{index}.x"), *x);
                    controls.set_number("adj:curves", &format!("psd.curves.rgb.{index}.y"), *y);
                }
                for (index, (x, y)) in [(0.0, 0.02), (1.0, 0.98)].iter().enumerate() {
                    controls.set_number("adj:curves", &format!("psd.curves.red.{index}.x"), *x);
                    controls.set_number("adj:curves", &format!("psd.curves.red.{index}.y"), *y);
                }
            }),
        ),
        (
            "adj-levels".to_string(),
            adjustment_op("levels", "adj:levels", |controls| {
                controls.set_number("adj:levels", "psd.levels.rgb.inBlack", 0.02);
                controls.set_number("adj:levels", "psd.levels.rgb.inWhite", 0.98);
                controls.set_number("adj:levels", "psd.levels.green.gamma", 1.15);
                controls.set_number("adj:levels", "psd.levels.blue.outWhite", 0.92);
            }),
        ),
    ];
    let doc = adjustment_document(width, height, &layers, &content, &adjustments, 3);
    let expected = compose_document(&doc);
    let actual = renderer.render_document(&doc).expect("rendu GPU");
    assert_parity(&expected, &actual, "courbes et niveaux PSD");
}

#[test]
fn parite_etalonnage_et_noir_et_blanc_psd() {
    let Some(mut renderer) = gpu_or_skip() else {
        return;
    };
    let (width, height) = (64, 48);
    let mire = grid(width, height, |x, y| {
        Rgba8::new(
            (40 + x * 3) as u8,
            (60 + y * 3) as u8,
            (90 + (x + y)) as u8,
            255,
        )
    });
    let mut content = ContentMap::new();
    content.set_raster("mire", Arc::clone(&mire));
    let layers = [
        Layer::new("adj-balance", "Étalonnage PSD", LayerKind::Adjustment),
        Layer::new("adj-bw", "Noir et blanc PSD", LayerKind::Adjustment),
        raster_layer("mire"),
    ];
    let adjustments = vec![
        (
            "adj-balance".to_string(),
            adjustment_op("colorBalance", "adj:balance", |controls| {
                controls.set_number("adj:balance", "psd.colorBalance.shadows.cyanRed", 0.15);
                controls.set_number(
                    "adj:balance",
                    "psd.colorBalance.midtones.magentaGreen",
                    -0.1,
                );
                controls.set_number(
                    "adj:balance",
                    "psd.colorBalance.highlights.yellowBlue",
                    0.12,
                );
            }),
        ),
        (
            "adj-bw".to_string(),
            adjustment_op("monochrome", "adj:bw", |controls| {
                controls.set_number("adj:bw", "psd.bw.red", 0.15);
                controls.set_number("adj:bw", "psd.bw.blue", -0.12);
                controls.set_number("adj:bw", "psd.bw.green", 0.08);
            }),
        ),
    ];
    let doc = adjustment_document(width, height, &layers, &content, &adjustments, 4);
    let expected = compose_document(&doc);
    let actual = renderer.render_document(&doc).expect("rendu GPU");
    assert_parity(&expected, &actual, "étalonnage et noir et blanc PSD");
}

#[test]
fn parite_calques_de_remplissage_et_masques_vectoriels() {
    let Some(mut renderer) = gpu_or_skip() else {
        return;
    };
    let (width, height) = (64, 48);
    let mut content = ContentMap::new();
    content.set_raster(
        "fond",
        grid(width, height, |x, y| {
            Rgba8::rgb((30 + x * 2) as u8, (60 + y * 2) as u8, 120)
        }),
    );
    let gradient = Fill::LinearGradient {
        start: Vec2::new(16.0, 12.0),
        end: Vec2::new(48.0, 36.0),
        stops: vec![
            pixelity_core::GradientStop {
                offset: 0.0,
                color: Rgba8::rgb(250, 80, 30),
            },
            pixelity_core::GradientStop {
                offset: 1.0,
                color: Rgba8::new(30, 90, 240, 180),
            },
        ],
    };
    let mask = VectorData {
        shape: None,
        path: rect_path(16.0, 12.0, 32.0, 24.0),
        fill: None,
        stroke: None,
        fill_rule: FillRule::NonZero,

        fills: Vec::new(),
        strokes: Vec::new(),
    };
    let layers = [
        Layer::new("fill", "Remplissage dégradé", LayerKind::Fill)
            .with_fill(gradient)
            .with_vector_mask(mask)
            .with_clipping(false),
        Layer::new("uni", "Aplat", LayerKind::Fill)
            .with_fill(Fill::Solid(Rgba8::new(20, 180, 120, 120))),
        raster_layer("fond"),
    ];
    let doc = DocModel::from_layers_with_render(
        width,
        height,
        width,
        height,
        Affine::IDENTITY,
        ColorProfile::Srgb,
        &layers,
        &content,
        &[],
        5,
    );
    let expected = cpu_frame(&doc);
    let actual = renderer.render_document(&doc).expect("rendu GPU");
    assert_parity(&expected, &actual, "calques de remplissage");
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
    let expected = pixelity_app::ports::Frame {
        width: 32,
        height: 24,
        pixels: expected_pixels,
        revision: doc.revision,
        dirty: Vec::new(),
        premultiplied: false,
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
fn parite_tous_les_modes_de_fusion() {
    let Some(mut renderer) = gpu_or_skip() else {
        return;
    };
    let (width, height) = (48, 40);
    let backdrop = grid(width, height, |x, y| {
        if (x / 6 + y / 5) % 2 == 0 {
            Rgba8::new(40 + (x * 4) as u8, 60 + (y * 4) as u8, 150, 255)
        } else {
            Rgba8::new(200, (30 + y * 4) as u8, (40 + x * 3) as u8, 255)
        }
    });
    let foreground = grid(width, height, |x, y| {
        let alpha = if x < 4 || y < 3 {
            0
        } else if (x + y) % 5 == 0 {
            128
        } else {
            220
        };
        Rgba8::new(
            (30 + x * 5) as u8,
            (20 + y * 5) as u8,
            (90 + (x ^ y) * 3) as u8,
            alpha,
        )
    });
    let mut content = ContentMap::new();
    content.set_raster("fond", Arc::clone(&backdrop));
    content.set_raster("source", Arc::clone(&foreground));
    for mode in BlendMode::ALL {
        let mut layer = raster_layer("source");
        layer.blend = mode.label().to_string();
        let layers = [layer, raster_layer("fond")];
        let doc = document(width, height, &layers, &content);
        let expected = compose_document(&doc);
        let actual = renderer
            .render_document(&doc)
            .unwrap_or_else(|error| panic!("mode {} : {error}", mode.id()));
        assert_parity(&expected, &actual, &format!("fusion {}", mode.id()));
    }
}

#[test]
fn parite_clipping_calques_et_groupes() {
    let Some(mut renderer) = gpu_or_skip() else {
        return;
    };
    let (width, height) = (64, 48);
    let backdrop = grid(width, height, |x, y| {
        Rgba8::new(
            (24 + x * 3) as u8,
            (40 + y * 4) as u8,
            (90 + ((x + y) * 2) % 120) as u8,
            255,
        )
    });
    let base = grid(width, height, |x, y| {
        let dx = x as f32 - 30.0;
        let dy = y as f32 - 24.0;
        if dx * dx + dy * dy <= 17.0 * 17.0 {
            Rgba8::new((60 + x * 3) as u8, (180 + y) as u8, 70, 210)
        } else if (10..20).contains(&x) && (30..44).contains(&y) {
            Rgba8::new(220, 90, 40, 150)
        } else {
            Rgba8::TRANSPARENT
        }
    });
    let base_mask = grid(width, height, |x, y| {
        let value = (120 + (x * 100 / width) + (y * 35 / height)).min(255) as u8;
        Rgba8::new(value, value, value, 255)
    });
    let clip_low = grid(width, height, |x, y| {
        let alpha = if (x + y) % 5 == 0 { 0 } else { 200u8 };
        Rgba8::new((x * 4) as u8, (200 + y) as u8, 120, alpha)
    });
    let clip_high = grid(width, height, |x, y| {
        if (x / 4 + y / 4) % 2 == 0 {
            Rgba8::new(240, 100, (60 + y * 4) as u8, 170)
        } else {
            Rgba8::TRANSPARENT
        }
    });
    let clip_alt = grid(width, height, |x, y| {
        Rgba8::new(
            (110 + x * 2) as u8,
            70,
            (220 + y) as u8,
            if y < 8 { 0 } else { 190 },
        )
    });
    let child_a = grid(width, height, |x, y| {
        if x < 10 || y < 6 {
            Rgba8::TRANSPARENT
        } else {
            Rgba8::new(230, (80 + x) as u8, (40 + y * 2) as u8, 160)
        }
    });
    let child_b = grid(width, height, |x, y| {
        if (x + y) % 3 == 0 {
            Rgba8::new(30, 190, 220, 180)
        } else {
            Rgba8::TRANSPARENT
        }
    });
    let mut content = ContentMap::new();
    content.set_raster("fond", Arc::clone(&backdrop));
    content.set_raster("base", Arc::clone(&base));
    content.set_mask("base", Arc::clone(&base_mask));
    content.set_raster("clip_low", Arc::clone(&clip_low));
    content.set_raster("clip_high", Arc::clone(&clip_high));
    content.set_raster("clip_alt", Arc::clone(&clip_alt));
    content.set_raster("child_a", Arc::clone(&child_a));
    content.set_raster("child_b", Arc::clone(&child_b));

    // Cas 1 : base + deux calques écrêtés (dont un transformé et un en mode
    // Produit) au-dessus d'un fond, avec masque et opacité sur la base.
    let mut base_layer = raster_layer("base");
    base_layer.opacity = 0.85;
    let mut clip_low_layer = raster_layer("clip_low");
    clip_low_layer.clipping = true;
    clip_low_layer.transform = Affine::translation(2.5, -1.0);
    let mut clip_high_layer = raster_layer("clip_high");
    clip_high_layer.clipping = true;
    clip_high_layer.blend = BlendMode::Multiply.label().to_string();
    let doc = document(
        width,
        height,
        &[
            clip_high_layer,
            clip_low_layer,
            base_layer,
            raster_layer("fond"),
        ],
        &content,
    );
    let expected = cpu_frame(&doc);
    let actual = renderer
        .render_document(&doc)
        .expect("rendu GPU clipping simple");
    assert_parity(&expected, &actual, "clipping calques simples");
    let cached = renderer
        .render_viewport_cached(
            &doc,
            &RenderRequest {
                viewport: Viewport::fit(width, height, width, height),
                dirty: Vec::new(),
            },
        )
        .expect("rendu GPU clipping canevas résident");
    assert_parity(&expected, &cached, "clipping calques canevas résident");

    // Cas 2 : grappe écrêtée interne à un groupe isolé (opacité < 1).
    let mut group = Layer::new("grp", "Groupe écrêté", LayerKind::Group);
    group.opacity = 0.9;
    let mut inner_high = raster_layer("clip_high");
    inner_high.depth = 1;
    inner_high.clipping = true;
    let mut inner_low = raster_layer("clip_low");
    inner_low.depth = 1;
    inner_low.clipping = true;
    let mut inner_base = raster_layer("base");
    inner_base.depth = 1;
    let doc = document(
        width,
        height,
        &[
            group,
            inner_high,
            inner_low,
            inner_base,
            raster_layer("fond"),
        ],
        &content,
    );
    let expected = cpu_frame(&doc);
    let actual = renderer
        .render_document(&doc)
        .expect("rendu GPU clipping dans groupe isolé");
    assert_parity(&expected, &actual, "clipping grappe dans groupe isolé");

    // Cas 3 : groupe isolé entier écrêté par la base inférieure ; l'écrêtage
    // s'applique à chacun de ses enfants comme côté CPU.
    let mut clipped_group = Layer::new("grp_outer", "Groupe écrêté", LayerKind::Group);
    clipped_group.opacity = 0.85;
    clipped_group.clipping = true;
    let mut group_child_b = raster_layer("child_b");
    group_child_b.depth = 1;
    let mut group_child_a = raster_layer("child_a");
    group_child_a.depth = 1;
    group_child_a.blend = BlendMode::Screen.label().to_string();
    let doc = document(
        width,
        height,
        &[
            clipped_group,
            group_child_b,
            group_child_a,
            raster_layer("base"),
            raster_layer("fond"),
        ],
        &content,
    );
    let expected = cpu_frame(&doc);
    let actual = renderer
        .render_document(&doc)
        .expect("rendu GPU groupe écrêté");
    assert_parity(&expected, &actual, "clipping groupe isolé écrêté");

    // Cas 4 : groupe aplati comme base de grappe et autre groupe aplati
    // écrêté au-dessus.
    let mut flat_clip = Layer::new("flat_clip", "Groupe aplati écrêté", LayerKind::Group);
    flat_clip.clipping = true;
    let mut flat_clip_a = raster_layer("clip_high");
    flat_clip_a.depth = 1;
    let mut flat_clip_b = raster_layer("clip_alt");
    flat_clip_b.depth = 1;
    let flat_base = Layer::new("flat_base", "Groupe aplati base", LayerKind::Group);
    let mut flat_base_a = raster_layer("base");
    flat_base_a.depth = 1;
    let mut flat_base_b = raster_layer("child_a");
    flat_base_b.depth = 1;
    flat_base_b.opacity = 0.6;
    let doc = document(
        width,
        height,
        &[
            flat_clip,
            flat_clip_a,
            flat_clip_b,
            flat_base,
            flat_base_a,
            flat_base_b,
            raster_layer("fond"),
        ],
        &content,
    );
    let expected = cpu_frame(&doc);
    let actual = renderer
        .render_document(&doc)
        .expect("rendu GPU groupes aplatis écrêtés");
    assert_parity(&expected, &actual, "clipping groupes aplatis");
}

#[test]
fn erreurs_typees_profil_racine_et_reglage_spatial() {
    let Some(mut renderer) = gpu_or_skip() else {
        return;
    };
    let content_grid = grid(16, 16, |_, _| Rgba8::rgb(120, 80, 200));
    let mut content = ContentMap::new();
    content.set_raster("calque", Arc::clone(&content_grid));
    let doc = document(16, 16, &[raster_layer("calque")], &content);
    let viewport = Viewport::fit(16, 16, 16, 16);
    let request = RenderRequest {
        viewport,
        dirty: Vec::new(),
    };

    // Profil non sRGB : erreur typée.
    let mut p3 = doc.clone();
    p3.profile = ColorProfile::DisplayP3;
    let error = renderer
        .try_render_viewport(&p3, &request)
        .expect_err("profil non sRGB");
    assert_eq!(error.code(), "gpu_unsupported");
    assert!(matches!(error, GpuError::UnsupportedProfile { .. }));

    // Masque racine : erreur typée.
    let mut rooted = doc.clone();
    rooted.root.mask = Some(grid(16, 16, |_, _| Rgba8::WHITE));
    let error = renderer
        .try_render_viewport(&rooted, &request)
        .expect_err("masque racine");
    assert_eq!(
        error,
        GpuError::UnsupportedFeature {
            feature: "root-mask"
        }
    );

    // Réglage spatial (netteté par défaut non neutre) : erreur typée.
    let sharpen = adjustment_op("sharpen", "adj:sharp", |_| {});
    let mut adj_layer = Layer::new("adj", "Netteté", LayerKind::Adjustment);
    adj_layer.opacity = 1.0;
    let sharp_doc = DocModel::from_layers_with_render(
        16,
        16,
        16,
        16,
        Affine::IDENTITY,
        ColorProfile::Srgb,
        &[adj_layer, raster_layer("calque")],
        &content,
        &[("adj".to_string(), sharpen)],
        7,
    );
    let error = renderer
        .try_render_viewport(&sharp_doc, &request)
        .expect_err("réglage spatial");
    assert_eq!(
        error,
        GpuError::UnsupportedFeature {
            feature: "adjustment-spatial"
        }
    );
    let port_error = renderer.render_document(&sharp_doc).expect_err("port");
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

#[test]
fn parite_groupes_isoles_masque_opacite_et_fusion() {
    let Some(mut renderer) = gpu_or_skip() else {
        return;
    };
    let (width, height) = (64, 48);
    let backdrop = grid(width, height, |x, y| {
        Rgba8::new((30 + x * 3) as u8, (50 + y * 4) as u8, 120, 255)
    });
    let lower = grid(width, height, |x, y| {
        if x < 6 || y < 5 {
            Rgba8::TRANSPARENT
        } else {
            Rgba8::new(220, (60 + x * 2) as u8, (40 + y * 3) as u8, 190)
        }
    });
    let upper = grid(width, height, |x, y| {
        if x < 12 || y < 10 {
            Rgba8::TRANSPARENT
        } else {
            Rgba8::new((40 + y * 3) as u8, 200, (80 + x * 2) as u8, 230)
        }
    });
    let mask = grid(width, height, |x, y| {
        let value = ((x * 255 / width) + ((height - 1 - y) * 128 / height)).min(255) as u8;
        Rgba8::new(value, value, value, 255)
    });
    let mut content = ContentMap::new();
    content.set_raster("fond", Arc::clone(&backdrop));
    content.set_raster("bas", Arc::clone(&lower));
    content.set_raster("haut", Arc::clone(&upper));
    content.set_mask("grp", Arc::clone(&mask));

    // Cas 1 : groupe Normal avec opacité < 1 (isolation sans masque).
    let mut group = Layer::new("grp", "Groupe", LayerKind::Group);
    group.opacity = 0.7;
    let mut child_lower = raster_layer("bas");
    child_lower.depth = 1;
    let mut child_upper = raster_layer("haut");
    child_upper.depth = 1;
    child_upper.opacity = 0.8;
    let layers = [
        group.clone(),
        child_upper.clone(),
        child_lower.clone(),
        raster_layer("fond"),
    ];
    let doc = document(width, height, &layers, &content);
    let expected = compose_document(&doc);
    let actual = renderer
        .render_document(&doc)
        .expect("groupe isolé opacité");
    assert_parity(&expected, &actual, "groupe isolé opacité");

    // Cas 2 : groupe en mode Produit avec masque (isolation complète).
    group.opacity = 1.0;
    group.blend = BlendMode::Multiply.label().to_string();
    let layers = [group, child_upper, child_lower, raster_layer("fond")];
    let doc = document(width, height, &layers, &content);
    let expected = compose_document(&doc);
    let actual = renderer
        .render_document(&doc)
        .expect("groupe isolé masque+fusion");
    assert_parity(&expected, &actual, "groupe isolé masque+fusion");

    // Cas 3 : groupe Traversant avec opacité < 1 reste isolé et rend en Normal.
    let mut traversant = Layer::new("grp", "Groupe", LayerKind::Group);
    traversant.blend = BlendMode::PassThrough.label().to_string();
    traversant.opacity = 0.55;
    let mut child_upper = raster_layer("haut");
    child_upper.depth = 1;
    let mut child_lower = raster_layer("bas");
    child_lower.depth = 1;
    let layers = [traversant, child_upper, child_lower, raster_layer("fond")];
    let doc = document(width, height, &layers, &content);
    let expected = compose_document(&doc);
    let actual = renderer
        .render_document(&doc)
        .expect("groupe traversant isolé");
    assert_parity(&expected, &actual, "groupe traversant isolé");
}

#[test]
fn parite_texte_vecteur_styles_et_effets() {
    let Some(mut renderer) = gpu_or_skip() else {
        return;
    };
    let (width, height) = (128, 96);
    let backdrop = grid(width, height, |x, y| {
        if (x / 8 + y / 8) % 2 == 0 {
            Rgba8::rgb(22, 30, 48)
        } else {
            Rgba8::rgb(38, 48, 70)
        }
    });

    let vector = VectorData {
        shape: None,
        path: rect_path(12.0, 14.0, 40.0, 28.0),
        fill: Some(Fill::Solid(Rgba8::rgb(60, 150, 235))),
        stroke: Some(PathStroke {
            color: Rgba8::rgb(250, 220, 60),
            width: 3.0,
            cap: pixelity_core::LineCap::Round,
            join: pixelity_core::LineJoin::Round,
            dash: Vec::new(),

            gradient: None,

            opacity: 1.0,
        }),
        fill_rule: FillRule::NonZero,

        fills: Vec::new(),
        strokes: Vec::new(),
    };
    let styles = LayerStyle {
        stroke: Some(StyleStroke {
            color: Rgba8::rgb(240, 60, 40),
            width: 4.0,
            position: StrokePosition::Outside,
        }),
        shadows: vec![DropShadow {
            color: Rgba8::new(0, 0, 0, 170),
            offset_x: 5.0,
            offset_y: 4.0,
            blur: 3.0,
            spread: 0.0,
        }],
        fill: None,

        ..LayerStyle::default()
    };
    let mut vector_layer = Layer::new("vec", "Forme", LayerKind::Vector)
        .with_vector(vector)
        .with_styles(styles)
        .with_effects(vec![EffectInstance::new("fx-post", "posterize")]);

    let text = TextData {
        content: "Pixelity".to_string(),
        font_family: "Inter".to_string(),
        font_size: 34.0,
        color: Rgba8::rgb(250, 245, 230),
        position: Vec2::new(14.0, 54.0),
        ..TextData::default()
    };
    let mut text_layer = Layer::new("txt", "Titre", LayerKind::Text)
        .with_text(text)
        .with_effects(vec![EffectInstance::new("fx-sepia", "sepia")]);
    text_layer.opacity = 0.9;

    // Un calque raster stylé et à effet pour couvrir aussi ce chemin.
    let raster_styled = Layer::new("ras", "Raster stylé", LayerKind::Raster)
        .with_styles(LayerStyle {
            stroke: Some(StyleStroke {
                color: Rgba8::rgb(120, 255, 180),
                width: 3.0,
                position: StrokePosition::Center,
            }),
            shadows: Vec::new(),
            fill: Some(Fill::Solid(Rgba8::new(255, 120, 20, 120))),

            ..LayerStyle::default()
        })
        .with_effects(vec![EffectInstance::new("fx-gauss", "gaussian")]);
    vector_layer.opacity = 0.95;

    let mut content = ContentMap::new();
    content.set_raster("fond", Arc::clone(&backdrop));
    content.set_raster(
        "ras",
        Arc::new(TileGrid::from_fn(128, 96, |x, y| {
            if (68..108).contains(&x) && (12..44).contains(&y) {
                Rgba8::rgb(200, 80, 160)
            } else {
                Rgba8::TRANSPARENT
            }
        })),
    );
    let mut controls = ControlStore::new();
    controls.set_number("effect:fx-post", "levels", 4.0);
    controls.set_number("effect:fx-gauss", "radius", 2.5);
    let layers = [
        raster_styled.clone(),
        text_layer.clone(),
        vector_layer.clone(),
        raster_layer("fond"),
    ];
    let mut doc = document(width, height, &layers, &content).with_effect_controls(controls);
    doc.revision = 21;

    let expected = cpu_frame(&doc);
    let actual = renderer
        .render_document(&doc)
        .expect("rendu GPU texte/vecteur/styles/effets");
    assert_parity(&expected, &actual, "texte/vecteur/styles/effets");
}

#[test]
fn parite_reglage_color_balance_lut() {
    let Some(mut renderer) = gpu_or_skip() else {
        return;
    };
    let (width, height) = (96, 80);
    let mire = grid(width, height, |x, y| {
        let value = 0.06 + 0.9 * (y as f32 / height as f32);
        let column = x * 7 / width;
        let hue = match column {
            0 => 0.0,
            1 => 30.0,
            2 => 60.0,
            3 => 120.0,
            4 => 180.0,
            5 => 240.0,
            _ => 300.0,
        };
        let c = value;
        let (r, g, b) = hsv_to_rgb(hue, 0.7, c);
        Rgba8::new(
            (r * 255.0).round() as u8,
            (g * 255.0).round() as u8,
            (b * 255.0).round() as u8,
            255,
        )
    });
    let mut content = ContentMap::new();
    content.set_raster("echelle", Arc::clone(&mire));
    content.set_mask(
        "adj-sh",
        Arc::new(TileGrid::from_fn(width, height, |x, y| {
            let value = ((x * 200 / width) + (y * 55 / height)) as u8;
            Rgba8::new(value, value, value, 255)
        })),
    );

    let mut hi = Layer::new(
        "adj-hi",
        "Étalonnage hautes lumières",
        LayerKind::Adjustment,
    );
    hi.opacity = 0.85;
    let mut sh = Layer::new("adj-sh", "Étalonnage ombres", LayerKind::Adjustment);
    sh.opacity = 0.7;
    sh.transform = Affine::translation(2.0, 0.0);
    let layers = [hi, sh, raster_layer("echelle")];
    let adjustments = vec![
        (
            "adj-hi".to_string(),
            adjustment_op("colorBalance", "adj:hi", |controls| {
                controls.set_choice("adj:hi", "range", "Hautes lumières");
                controls.set_number("adj:hi", "hue", 40.0);
                controls.set_number("adj:hi", "amount", 0.5);
                controls.set_number("adj:hi", "preserveLuminosity", 1.0);
            }),
        ),
        (
            "adj-sh".to_string(),
            adjustment_op("colorBalance", "adj:sh", |controls| {
                controls.set_choice("adj:sh", "range", "Ombres");
                controls.set_number("adj:sh", "hue", 220.0);
                controls.set_number("adj:sh", "amount", 0.45);
                controls.set_number("adj:sh", "preserveLuminosity", 1.0);
            }),
        ),
    ];
    let doc = adjustment_document(width, height, &layers, &content, &adjustments, 31);
    let expected = compose_document(&doc);
    let actual = renderer
        .render_document(&doc)
        .expect("rendu GPU étalonnage");
    assert_parity(&expected, &actual, "colorBalance LUT + masque + opacité");
}

#[test]
fn parite_demo_painted_hills_sans_repli() {
    let Some(mut renderer) = gpu_or_skip() else {
        return;
    };
    let (width, height) = (384, 192);
    let mut content = ContentMap::new();
    let mut generated = BTreeSet::new();
    let produced = demo::ensure_region(
        &mut content,
        &mut generated,
        width,
        height,
        pixelity_core::Rect::from_size(width, height),
    );
    assert!(produced > 0);

    let mut background = raster_layer(demo::BACKGROUND_LAYER);
    background.name = "Arrière-plan".to_string();
    let mut foreground = raster_layer(demo::FOREGROUND_LAYER);
    foreground.name = "Détourage".to_string();
    let mut grade = Layer::new("l-adjust", "Réglage — Étalonnage", LayerKind::Adjustment);
    grade.opacity = 0.85;
    let adjustments = vec![(
        "l-adjust".to_string(),
        adjustment_op("colorBalance", "adj:1", |controls| {
            controls.set_choice("adj:1", "range", "Hautes lumières");
            controls.set_number("adj:1", "hue", 38.0);
            controls.set_number("adj:1", "amount", 0.42);
            controls.set_number("adj:1", "preserveLuminosity", 1.0);
        }),
    )];
    let layers = [grade, foreground, background];
    let doc = adjustment_document(width, height, &layers, &content, &adjustments, 41);
    let expected = cpu_frame(&doc);
    let actual = renderer
        .render_document(&doc)
        .expect("Painted Hills doit rester rendu par le GPU");
    assert_parity(&expected, &actual, "démo Painted Hills + étalonnage");
}

#[test]
fn deplacement_de_calque_entre_deux_frames_garde_les_assets_et_les_pixels() {
    let Some(mut renderer) = gpu_or_skip() else {
        return;
    };
    let (width, height) = (96, 72);
    let backdrop = grid(width, height, |_, _| Rgba8::rgb(18, 26, 44));
    let mut content = ContentMap::new();
    content.set_raster("fond", Arc::clone(&backdrop));

    let mut shape = Layer::new("forme", "Forme", LayerKind::Vector)
        .with_vector(solid_vector(
            rect_path(0.0, 0.0, 16.0, 16.0),
            Rgba8::rgb(235, 45, 30),
        ))
        .with_styles(LayerStyle {
            stroke: Some(StyleStroke {
                color: Rgba8::rgb(250, 230, 90),
                width: 2.0,
                position: StrokePosition::Inside,
            }),
            shadows: Vec::new(),
            fill: None,

            ..LayerStyle::default()
        });
    shape.transform = Affine::translation(20.0, 10.0);
    let make_doc = |transform: Affine, revision: u64| {
        let mut layer = shape.clone();
        layer.transform = transform;
        let layers = [layer, raster_layer("fond")];
        let mut doc = document(width, height, &layers, &content);
        doc.revision = revision;
        doc
    };

    let doc1 = make_doc(Affine::translation(20.0, 10.0), 51);
    let frame1 = renderer.render_document(&doc1).expect("frame 1 GPU");
    let cpu1 = cpu_frame(&doc1);
    assert_parity(&cpu1, &frame1, "frame 1 avant déplacement");
    assert_eq!(frame_pixel(&frame1, 28, 18), Rgba8::rgb(235, 45, 30));
    assert_eq!(frame_pixel(&frame1, 48, 32), Rgba8::rgb(18, 26, 44));
    let builds_after_first = renderer.prepared_asset_builds();
    assert!(
        builds_after_first >= 1,
        "la forme vectorielle doit avoir été préparée une fois"
    );

    // Frame 2 : translation de (+16, +12) ; seul l'uniforme change.
    let doc2 = make_doc(Affine::translation(36.0, 22.0), 52);
    let frame2 = renderer.render_document(&doc2).expect("frame 2 GPU");
    let cpu2 = cpu_frame(&doc2);
    assert_parity(&cpu2, &frame2, "frame 2 après déplacement");
    assert_eq!(
        renderer.prepared_asset_builds(),
        builds_after_first,
        "une translation ne doit pas relancer la préparation CPU de l'asset"
    );
    // Ancien emplacement libéré, nouvel emplacement occupé.
    assert_eq!(frame_pixel(&frame2, 28, 18), Rgba8::rgb(18, 26, 44));
    assert_eq!(frame_pixel(&frame2, 48, 32), Rgba8::rgb(235, 45, 30));
    assert_eq!(frame_pixel(&frame1, 48, 32), Rgba8::rgb(18, 26, 44));

    // Frame 3 : déplacement fractionnaire, parité bilinéaire et cache stable.
    let doc3 = make_doc(Affine::translation(40.5, 25.25), 53);
    let frame3 = renderer.render_document(&doc3).expect("frame 3 GPU");
    let cpu3 = cpu_frame(&doc3);
    assert_parity(&cpu3, &frame3, "frame 3 déplacement fractionnaire");
    assert_eq!(renderer.prepared_asset_builds(), builds_after_first);
}

#[test]
fn cache_sous_calque_deplace_reste_en_parite_et_reduit_les_passes() {
    let Some(mut renderer) = gpu_or_skip() else {
        return;
    };
    let (width, height) = (96, 72);
    let backdrop = grid(width, height, |x, y| {
        Rgba8::new((20 + x * 2) as u8, (40 + y * 2) as u8, 120, 255)
    });
    let moving = grid(24, 24, |x, y| {
        Rgba8::new((120 + x * 5) as u8, 40, (220 - y * 4) as u8, 255)
    });
    let top = grid(width, height, |x, y| {
        if x < 12 && y < 12 {
            Rgba8::new(240, 230, 60, 180)
        } else {
            Rgba8::TRANSPARENT
        }
    });
    let mut content = ContentMap::new();
    content.set_raster("fond", Arc::clone(&backdrop));
    content.set_raster("mobile", Arc::clone(&moving));
    content.set_raster("top", Arc::clone(&top));
    let layers_for = |offset: f32| {
        let mut mobile = raster_layer("mobile");
        mobile.transform = Affine::translation(offset, 8.0);
        [raster_layer("top"), mobile, raster_layer("fond")]
    };
    let doc1 = document(width, height, &layers_for(10.0), &content);
    let doc2 = document(width, height, &layers_for(24.0), &content);
    let viewport = Viewport::fit(width, height, width, height);
    let request = RenderRequest {
        viewport,
        dirty: Vec::new(),
    };

    renderer.set_moving_layer(Some("mobile"));
    let actual1 = renderer
        .render_viewport(&doc1, &request)
        .expect("frame 1 GPU");
    let expected1 = CpuRenderer::new()
        .render_viewport(&doc1, &request)
        .expect("frame 1 CPU");
    assert_parity(&expected1, &actual1, "fond en cache, frame 1");
    assert!(renderer.used_drag_cache());
    assert_eq!(renderer.drag_cache_builds(), 1);
    assert_eq!(renderer.suffix_cache_builds(), 1);

    let actual2 = renderer
        .render_viewport(&doc2, &request)
        .expect("frame 2 GPU");
    let expected2 = CpuRenderer::new()
        .render_viewport(&doc2, &request)
        .expect("frame 2 CPU");
    assert_parity(&expected2, &actual2, "fond en cache, frame 2");
    assert!(renderer.used_drag_cache());
    assert_eq!(
        renderer.drag_cache_builds(),
        1,
        "le fond statique ne doit pas être recomposé pendant le déplacement"
    );
    assert_eq!(
        renderer.suffix_cache_builds(),
        1,
        "les calques Normal au-dessus ne doivent pas être recomposés"
    );
    assert_ne!(actual1.pixels, actual2.pixels);

    renderer.set_moving_layer(None);
    let actual3 = renderer
        .render_viewport(&doc2, &request)
        .expect("frame finale GPU");
    assert_parity(&expected2, &actual3, "frame finale sans cache");
    assert!(!renderer.used_drag_cache());
}

fn stack_document(
    width: u32,
    height: u32,
    bottom: &Arc<TileGrid>,
    middle: &Arc<TileGrid>,
    top: &Arc<TileGrid>,
    revision: u64,
) -> DocModel {
    let mut content = ContentMap::new();
    content.set_raster("bottom", Arc::clone(bottom));
    content.set_raster("middle", Arc::clone(middle));
    content.set_raster("top", Arc::clone(top));
    let layers = [
        raster_layer("top"),
        raster_layer("middle"),
        raster_layer("bottom"),
    ];
    let mut doc = document(width, height, &layers, &content);
    doc.revision = revision;
    doc
}

fn full_request(width: u32, height: u32) -> RenderRequest {
    RenderRequest {
        viewport: Viewport::fit(width, height, width, height),
        dirty: Vec::new(),
    }
}

#[test]
fn cache_prefix_suffix_garde_la_parite_apres_editions_haut_milieu_bas() {
    let Some(mut renderer) = gpu_or_skip() else {
        return;
    };
    let Some(mut uncached) = gpu_or_skip() else {
        return;
    };
    uncached.set_cache_memory_budget(0);
    let (width, height) = (128, 96);
    let bottom0 = grid(width, height, |x, y| {
        Rgba8::new((20 + x * 2) as u8, (30 + y * 2) as u8, 120, 255)
    });
    let bottom1 = grid(width, height, |x, y| {
        Rgba8::new((60 + x) as u8, (10 + y * 3) as u8, 140, 255)
    });
    let bottom2 = grid(width, height, |x, y| {
        Rgba8::new((10 + x * 3) as u8, (80 + y) as u8, 90, 255)
    });
    let middle = |variant: u8| {
        grid(32, 32, move |x, y| {
            if x < 4 || y < 4 {
                Rgba8::TRANSPARENT
            } else {
                Rgba8::new(
                    (120 + variant as u32 * 40) as u8,
                    (40 + y * 3) as u8,
                    60,
                    220,
                )
            }
        })
    };
    let top = |variant: u8| {
        grid(28, 28, move |x, y| {
            if x < 3 || y < 3 {
                Rgba8::TRANSPARENT
            } else {
                Rgba8::new(
                    220,
                    (80 + variant as u32 * 60) as u8,
                    (30 + x * 4) as u8,
                    200,
                )
            }
        })
    };
    let mid0 = middle(0);
    let mid1 = middle(1);
    let mid2 = middle(2);
    let top0 = top(0);
    let top1 = top(1);
    let request = full_request(width, height);

    let docs = [
        stack_document(width, height, &bottom0, &mid0, &top0, 10),
        stack_document(width, height, &bottom0, &mid0, &top1, 11),
        stack_document(width, height, &bottom0, &mid1, &top1, 12),
        stack_document(width, height, &bottom0, &mid2, &top1, 13),
        stack_document(width, height, &bottom1, &mid2, &top1, 14),
        stack_document(width, height, &bottom2, &mid2, &top1, 15),
    ];
    for (index, doc) in docs.iter().enumerate() {
        let cached = renderer
            .render_viewport(doc, &request)
            .expect("frame GPU avec cache");
        let fresh = uncached
            .render_viewport(doc, &request)
            .expect("frame GPU sans cache");
        assert_parity(&fresh, &cached, &format!("édition pile frame {index}"));
        let cpu = CpuRenderer::new()
            .render_viewport(doc, &request)
            .expect("frame CPU");
        assert_parity(&cpu, &cached, &format!("parité CPU frame {index}"));
        if index >= 1 {
            assert!(
                renderer.prefix_cache_hits() > 0,
                "un préfixe ou le snapshot complet doit être réutilisé"
            );
        }
    }
    assert!(
        renderer.prefix_cache_builds() > 0,
        "des checkpoints de préfixe doivent avoir été construits"
    );
    assert!(
        renderer.suffix_cache_hits() > 0,
        "le suffixe Normal inchangé doit être réutilisé"
    );
    assert!(renderer.cache_bytes() <= renderer.cache_budget_bytes());
    assert_eq!(uncached.cache_entries(), 0);
}

#[test]
fn cache_invalide_par_contexte_vue_viewport_et_profil() {
    let Some(mut renderer) = gpu_or_skip() else {
        return;
    };
    let (width, height) = (128, 96);
    let bottom = grid(width, height, |x, y| {
        Rgba8::new((30 + x * 2) as u8, (50 + y * 2) as u8, 150, 255)
    });
    let middle = grid(32, 32, |x, y| {
        Rgba8::new((40 + x * 4) as u8, 200, (40 + y * 4) as u8, 230)
    });
    let top = grid(24, 24, |x, y| {
        Rgba8::new(240, (80 + x * 3) as u8, (40 + y * 5) as u8, 180)
    });
    let base = stack_document(width, height, &bottom, &middle, &top, 20);
    let request = full_request(width, height);
    let cached = renderer.render_viewport(&base, &request).expect("frame 1");
    let cpu = cpu_frame(&base);
    assert_parity(&cpu, &cached, "contexte initial");
    let hits_before = renderer.prefix_cache_hits();

    // Propriété non-calque : transformation de vue du document.
    let mut view_doc = base.clone();
    view_doc.view = Affine::translation(7.0, 5.0);
    view_doc.revision = 21;
    let cached = renderer
        .render_viewport(&view_doc, &request)
        .expect("vue modifiée");
    assert_parity(&cpu_frame(&view_doc), &cached, "vue de document changée");
    assert_eq!(
        renderer.prefix_cache_hits(),
        hits_before,
        "un autre contexte de document ne doit pas réutiliser le cache"
    );

    // Propriété racine (opacité) et révision différente.
    let mut root_doc = view_doc.clone();
    root_doc.root.opacity = 0.6;
    root_doc.revision = 22;
    let cached = renderer
        .render_viewport(&root_doc, &request)
        .expect("propriété racine");
    assert_parity(&cpu_frame(&root_doc), &cached, "opacité racine changée");

    // Changement de viewport (pan/zoom) : la sortie ne doit pas réutiliser
    // les textures de l'ancien viewport.
    let zoom = RenderRequest {
        viewport: Viewport {
            x: 10.0,
            y: 8.0,
            width: 64.0,
            height: 48.0,
            out_width: 64,
            out_height: 48,
        },
        dirty: Vec::new(),
    };
    let cached = renderer
        .render_viewport(&root_doc, &zoom)
        .expect("viewport changé");
    let expected = CpuRenderer::new()
        .render_viewport(&root_doc, &zoom)
        .expect("viewport CPU");
    assert_parity(&expected, &cached, "viewport changé");

    // Profil non sRGB : l'erreur typée reste prioritaire sur tout cache.
    let mut p3 = base.clone();
    p3.profile = ColorProfile::DisplayP3;
    let error = renderer
        .try_render_viewport(&p3, &request)
        .expect_err("profil non sRGB");
    assert_eq!(
        error,
        GpuError::UnsupportedProfile {
            profile: "Display P3".to_string()
        }
    );
}

#[test]
fn cache_incremental_par_chunks_sales_garde_la_parite() {
    let Some(mut renderer) = gpu_or_skip() else {
        return;
    };
    let (width, height) = (640, 512);
    // 640 px de large = 2 chunks de 512 px alignés.
    let bottom = |left_variant: u8, right_variant: u8| {
        grid(width, height, move |x, y| {
            if x < 256 && y < 256 {
                Rgba8::new(
                    (40 + left_variant as u32 * 60) as u8,
                    (80 + y / 2) as u8,
                    160,
                    255,
                )
            } else if x >= 512 {
                Rgba8::new(
                    140,
                    (30 + right_variant as u32 * 70) as u8,
                    (90 + y / 3) as u8,
                    255,
                )
            } else {
                Rgba8::new((20 + x / 4) as u8, (40 + y / 4) as u8, 110, 255)
            }
        })
    };
    let top = |variant: u8| {
        grid(180, 120, move |x, y| {
            if x < 8 || y < 8 {
                Rgba8::TRANSPARENT
            } else {
                Rgba8::new(240, (60 + variant as u32 * 70) as u8, 30, 210)
            }
        })
    };
    let request = full_request(width, height);
    let doc0 = stack_document(
        width,
        height,
        &bottom(0, 0),
        &grid(32, 32, |_, _| Rgba8::TRANSPARENT),
        &top(0),
        30,
    );
    let first = renderer.render_viewport(&doc0, &request).expect("frame 0");
    let expected0 = cpu_frame(&doc0);
    assert_parity(&expected0, &first, "frame initiale plein cadre");
    assert!(!renderer.last_incremental());

    // Édition du fond uniquement dans le chunk gauche : dirty partiel.
    let doc1 = stack_document(
        width,
        height,
        &bottom(1, 0),
        &grid(32, 32, |_, _| Rgba8::TRANSPARENT),
        &top(0),
        31,
    );
    let partial_left = RenderRequest {
        viewport: request.viewport,
        dirty: vec![Rect::new(0, 0, 256, 256)],
    };
    let frame1 = renderer
        .render_viewport(&doc1, &partial_left)
        .expect("frame 1 partielle gauche");
    let expected1 = cpu_frame(&doc1);
    assert_parity(&expected1, &frame1, "partiel chunk gauche");
    assert!(renderer.last_incremental());
    assert_eq!(renderer.last_updated_chunks(), 1);

    // Édition du calque haut dans le chunk gauche, dirty partiel à nouveau.
    let doc2 = stack_document(
        width,
        height,
        &bottom(1, 0),
        &grid(32, 32, |_, _| Rgba8::TRANSPARENT),
        &top(1),
        32,
    );
    let frame2 = renderer
        .render_viewport(&doc2, &partial_left)
        .expect("frame 2 partielle gauche");
    let expected2 = cpu_frame(&doc2);
    assert_parity(&expected2, &frame2, "partiel gauche après édition haut");
    assert!(renderer.last_incremental());
    assert_eq!(renderer.last_updated_chunks(), 1);
    assert_eq!(
        frame_pixel(&frame2, 520, 64),
        frame_pixel(&frame1, 520, 64),
        "le chunk droit non sale doit être conservé"
    );

    // Édition du fond uniquement dans le chunk droit.
    let doc3 = stack_document(
        width,
        height,
        &bottom(1, 1),
        &grid(32, 32, |_, _| Rgba8::TRANSPARENT),
        &top(1),
        33,
    );
    let partial_right = RenderRequest {
        viewport: request.viewport,
        dirty: vec![Rect::new(512, 0, 128, 512)],
    };
    let frame3 = renderer
        .render_viewport(&doc3, &partial_right)
        .expect("frame 3 partielle droite");
    let expected3 = cpu_frame(&doc3);
    assert_parity(&expected3, &frame3, "partiel chunk droit");
    assert!(renderer.last_incremental());
    assert_eq!(renderer.last_updated_chunks(), 1);
    assert_eq!(frame_pixel(&frame3, 64, 64), frame_pixel(&frame2, 64, 64));
}

#[test]
fn cache_reutilise_un_snapshot_annule_comme_etat_antérieur() {
    let Some(mut renderer) = gpu_or_skip() else {
        return;
    };
    let Some(mut uncached) = gpu_or_skip() else {
        return;
    };
    uncached.set_cache_memory_budget(0);
    let (width, height) = (96, 72);
    let bottom = grid(width, height, |x, y| {
        Rgba8::new((50 + x * 2) as u8, (70 + y * 2) as u8, 130, 255)
    });
    let middle = grid(32, 32, |x, y| {
        Rgba8::new(200, (60 + x * 4) as u8, (40 + y * 4) as u8, 220)
    });
    let top_a = grid(24, 24, |x, y| {
        Rgba8::new(30, 180, (90 + x * 4 + y * 2) as u8, 190)
    });
    let top_b = grid(24, 24, |x, y| {
        Rgba8::new(220, (40 + x * 5) as u8, (60 + y * 5) as u8, 190)
    });
    let request = full_request(width, height);
    let doc_a = stack_document(width, height, &bottom, &middle, &top_a, 40);
    let doc_b = stack_document(width, height, &bottom, &middle, &top_b, 41);
    let mut doc_a_again = doc_a.clone();
    doc_a_again.revision = 99;

    for (label, doc) in [
        ("état A", &doc_a),
        ("état B", &doc_b),
        ("retour A", &doc_a_again),
    ] {
        let cached = renderer.render_viewport(doc, &request).expect("GPU caché");
        let fresh = uncached
            .render_viewport(doc, &request)
            .expect("GPU sans cache");
        assert_parity(&fresh, &cached, label);
        assert_parity(&cpu_frame(doc), &cached, label);
    }
    let builds_before = renderer.prefix_cache_builds();
    let hits_before = renderer.prefix_cache_hits();
    // Rejouer l'état A n'utilise aucun nouveau checkpoint : le précédent est
    // encore dans le cache LRU et le contexte ignore la révision seule.
    let cached = renderer
        .render_viewport(&doc_a_again, &request)
        .expect("état A rejoué");
    assert_parity(&cpu_frame(&doc_a_again), &cached, "état A rejoué");
    assert!(renderer.prefix_cache_hits() > hits_before);
    assert!(
        renderer.prefix_cache_builds() <= builds_before,
        "aucun checkpoint supplémentaire ne doit être construit pour un état déjà en cache"
    );
}

#[test]
fn cache_borne_par_budget_memoire_et_evince_en_lru() {
    let Some(mut renderer) = gpu_or_skip() else {
        return;
    };
    let (width, height) = (96, 72);
    let format = renderer.capabilities().intermediate_format;
    let bpp = if format == wgpu::TextureFormat::Rgba16Float {
        8
    } else {
        4
    };
    let surface_bytes = width as usize * height as usize * bpp;
    let budget = surface_bytes * 2;
    renderer.set_cache_memory_budget(budget);
    assert_eq!(renderer.cache_budget_bytes(), budget);

    let request = full_request(width, height);
    let top = |variant: u8| {
        grid(24, 24, move |x, y| {
            Rgba8::new(
                240,
                (40 + variant as u32 * 50) as u8,
                (30 + x * 4 + y * 2) as u8,
                220,
            )
        })
    };
    let bottom = grid(width, height, |x, y| {
        Rgba8::new((30 + x * 2) as u8, (60 + y * 2) as u8, 120, 255)
    });
    let middle = grid(20, 20, |x, y| {
        Rgba8::new(60, 200, (80 + x * 5 + y * 2) as u8, 200)
    });
    let variants = [top(0), top(1), top(2), top(3)];
    for (index, variant) in variants.iter().enumerate() {
        let doc = stack_document(width, height, &bottom, &middle, variant, 50 + index as u64);
        let frame = renderer.render_viewport(&doc, &request).expect("GPU borné");
        let expected = cpu_frame(&doc);
        assert_parity(&expected, &frame, &format!("budget LRU frame {index}"));
        assert!(
            renderer.cache_bytes() <= budget,
            "le cache doit rester sous le budget : {} > {}",
            renderer.cache_bytes(),
            budget
        );
        assert!(
            renderer.cache_entries() <= 2,
            "au plus deux surfaces de la taille d'une frame doivent être retenues"
        );
    }
    assert!(
        renderer.cache_evictions() > 0,
        "le petit budget doit provoquer des évictions LRU"
    );

    // Budget nul : aucune entrée retenue mais rendu toujours correct.
    let evictions_before = renderer.cache_evictions();
    renderer.set_cache_memory_budget(0);
    assert_eq!(renderer.cache_entries(), 0);
    assert_eq!(renderer.cache_bytes(), 0);
    let doc = stack_document(width, height, &bottom, &middle, &variants[0], 60);
    let frame = renderer
        .render_viewport(&doc, &request)
        .expect("GPU budget 0");
    assert_parity(&cpu_frame(&doc), &frame, "budget 0");
    assert_eq!(renderer.cache_entries(), 0);
    assert_eq!(renderer.cache_bytes(), 0);
    assert!(renderer.cache_evictions() > evictions_before);
}

#[test]
fn vecteur_etendu_hors_document_rendu_gpu_et_parite_cpu() {
    let Some(mut renderer) = gpu_or_skip() else {
        return;
    };
    let orange = Rgba8::rgb(212, 97, 60);
    let request = RenderRequest {
        viewport: Viewport::fit(256, 256, 256, 256),
        dirty: Vec::new(),
    };
    for (path, dx, dy, probe, revision) in [
        (
            rect_path(0.0, 0.0, 400.0, 400.0),
            -100.0,
            -100.0,
            (220, 60),
            1,
        ),
        (
            rect_path(-100.0, -100.0, 400.0, 400.0),
            80.0,
            80.0,
            (5, 5),
            2,
        ),
    ] {
        let vector = solid_vector(path, orange);
        let mut layer = Layer::new("v", "Vecteur", LayerKind::Vector).with_vector(vector);
        layer.transform = Affine {
            a: 1.0,
            b: 0.0,
            c: 0.0,
            d: 1.0,
            e: dx,
            f: dy,
        };
        let doc = DocModel::from_layers(256, 256, &[layer], &ContentMap::new(), revision);
        let gpu = renderer
            .render_viewport(&doc, &request)
            .expect("viewport GPU");
        assert_eq!(
            frame_pixel(&gpu, probe.0, probe.1),
            orange,
            "le contenu vectoriel hors grille documentaire doit être rendu ({probe:?})"
        );
        let mut cpu = CpuRenderer::new();
        let expected = cpu.render_viewport(&doc, &request).expect("viewport CPU");
        assert_parity(&expected, &gpu, "vecteur étendu hors document");
    }
}

#[test]
fn grand_vecteur_transforme_espace_source_gpu_parite() {
    let Some(mut renderer) = gpu_or_skip() else {
        return;
    };
    let orange = Rgba8::rgb(212, 97, 60);
    let vector = solid_vector(rect_path(2000.0, 1000.0, 12000.0, 9000.0), orange);
    let mut layer = Layer::new("v", "Grand vecteur", LayerKind::Vector).with_vector(vector);
    layer.transform = Affine::translation(256.0, 192.0)
        * Affine::rotation(0.7)
        * Affine::scale_xy(-0.02, 0.02)
        * Affine::translation(-8000.0, -5500.0);
    let doc = DocModel::from_layers(512, 384, &[layer], &ContentMap::new(), 1);
    let request = RenderRequest {
        viewport: Viewport::fit(512, 384, 512, 384),
        dirty: Vec::new(),
    };
    let gpu = renderer
        .render_viewport(&doc, &request)
        .expect("viewport GPU");
    assert_eq!(frame_pixel(&gpu, 256, 192), orange);
    assert_eq!(frame_pixel(&gpu, 195, 140), orange);
    assert_eq!(frame_pixel(&gpu, 40, 40), Rgba8::TRANSPARENT);
    let mut cpu = CpuRenderer::new();
    let expected = cpu.render_viewport(&doc, &request).expect("viewport CPU");
    let mut filled = 0usize;
    let mut differing = 0usize;
    for (a, b) in gpu
        .pixels
        .chunks_exact(4)
        .zip(expected.pixels.chunks_exact(4))
    {
        if a[3] > 128 {
            filled += 1;
        }
        if a.iter()
            .zip(b.iter())
            .any(|(left, right)| (*left as i32 - *right as i32).abs() > 40)
        {
            differing += 1;
        }
    }
    assert!(filled > 20_000, "forme attendue visible : {filled} pixels");
    assert!(
        differing * 20 < filled,
        "parité GPU/CPU du grand vecteur pré-transformé : {differing} écarts pour {filled} pixels"
    );
}

fn hsv_to_rgb(hue: f32, saturation: f32, value: f32) -> (f32, f32, f32) {
    let h = hue.rem_euclid(360.0) / 60.0;
    let c = value * saturation;
    let x = c * (1.0 - ((h % 2.0) - 1.0).abs());
    let m = value - c;
    let (r, g, b) = match h as u32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    (r + m, g + m, b + m)
}

#[test]
fn parite_styles_etendus() {
    let Some(mut renderer) = gpu_or_skip() else {
        return;
    };
    let (width, height) = (128, 96);
    let backdrop = grid(width, height, |x, y| {
        Rgba8::new((18 + x) as u8, (26 + y) as u8, 52, 255)
    });
    let shape = grid(width, height, |x, y| {
        if (18..82).contains(&x) && (14..72).contains(&y) {
            Rgba8::new((180 + x / 2) as u8, 86, 64, 235)
        } else {
            Rgba8::TRANSPARENT
        }
    });
    let style = LayerStyle {
        stroke: Some(StyleStroke {
            color: Rgba8::rgb(250, 220, 40),
            width: 3.0,
            position: StrokePosition::Outside,
        }),
        strokes: vec![
            StyleStroke {
                color: Rgba8::rgb(250, 220, 40),
                width: 3.0,
                position: StrokePosition::Outside,
            },
            StyleStroke {
                color: Rgba8::rgb(90, 240, 170),
                width: 2.0,
                position: StrokePosition::Inside,
            },
        ],
        shadows: vec![DropShadow {
            color: Rgba8::new(0, 0, 0, 150),
            offset_x: 6.0,
            offset_y: 5.0,
            blur: 4.0,
            spread: 0.0,
        }],
        fill: Some(Fill::LinearGradient {
            start: Vec2::new(18.0, 14.0),
            end: Vec2::new(82.0, 72.0),
            stops: vec![
                GradientStop {
                    offset: 0.0,
                    color: Rgba8::new(255, 120, 80, 140),
                },
                GradientStop {
                    offset: 1.0,
                    color: Rgba8::new(60, 130, 255, 120),
                },
            ],
        }),
        inner_shadows: vec![InnerShadow {
            color: Rgba8::new(0, 0, 0, 180),
            offset_x: 4.0,
            offset_y: 3.0,
            blur: 3.0,
            spread: 1.0,
        }],
        outer_glow: Some(Glow {
            color: Rgba8::new(255, 190, 40, 190),
            blur: 8.0,
            spread: 1.0,
        }),
        inner_glow: Some(Glow {
            color: Rgba8::new(80, 220, 255, 160),
            blur: 6.0,
            spread: 2.0,
        }),
        bevel: Some(Bevel {
            size: 5.0,
            angle_degrees: 135.0,
            altitude: 40.0,
            soften: 1.0,
            highlight_color: Rgba8::new(255, 255, 255, 200),
            shadow_color: Rgba8::new(0, 0, 0, 190),
        }),
        satin: Some(Satin {
            color: Rgba8::new(240, 220, 255, 130),
            angle_degrees: 35.0,
            distance: 5.0,
            size: 9.0,
            blur: 3.0,
        }),
    };
    let styled = Layer::new("forme", "Forme étendue", LayerKind::Raster)
        .with_styles(style)
        .with_fill_opacity(0.85);
    let mut content = ContentMap::new();
    content.set_raster("fond", Arc::clone(&backdrop));
    content.set_raster("forme", Arc::clone(&shape));
    let layers = [styled, raster_layer("fond")];
    let mut doc = document(width, height, &layers, &content);
    doc.revision = 61;

    let expected = cpu_frame(&doc);
    let actual = renderer
        .render_document(&doc)
        .expect("rendu GPU styles étendus");
    assert_parity(&expected, &actual, "styles étendus combinés");
}

#[test]
fn parite_vecteurs_enrichis() {
    let Some(mut renderer) = gpu_or_skip() else {
        return;
    };
    let (width, height) = (128, 96);
    let backdrop = grid(width, height, |x, y| {
        if (x / 8 + y / 8) % 2 == 0 {
            Rgba8::rgb(20, 28, 44)
        } else {
            Rgba8::rgb(42, 52, 74)
        }
    });

    let first_stroke = PathStroke {
        color: Rgba8::rgb(245, 235, 210),
        width: 8.0,
        cap: pixelity_core::LineCap::Round,
        join: pixelity_core::LineJoin::Round,
        dash: Vec::new(),
        gradient: None,
        opacity: 0.55,
    };
    let second_stroke = PathStroke {
        color: Rgba8::rgb(255, 255, 255),
        width: 3.0,
        cap: pixelity_core::LineCap::Butt,
        join: pixelity_core::LineJoin::Miter,
        dash: vec![8.0, 4.0],
        gradient: Some(Fill::LinearGradient {
            start: Vec2::new(18.0, 16.0),
            end: Vec2::new(110.0, 80.0),
            stops: vec![
                GradientStop {
                    offset: 0.0,
                    color: Rgba8::rgb(255, 90, 60),
                },
                GradientStop {
                    offset: 1.0,
                    color: Rgba8::rgb(90, 180, 255),
                },
            ],
        }),
        opacity: 0.75,
    };
    let vector = VectorData {
        shape: None,
        path: rect_path(18.0, 16.0, 92.0, 64.0),
        fill: Some(Fill::Solid(Rgba8::rgb(30, 140, 220))),
        stroke: Some(first_stroke.clone()),
        fills: vec![
            Fill::Solid(Rgba8::rgb(225, 70, 45)),
            Fill::LinearGradient {
                start: Vec2::new(18.0, 16.0),
                end: Vec2::new(110.0, 80.0),
                stops: vec![
                    GradientStop {
                        offset: 0.0,
                        color: Rgba8::new(255, 210, 60, 170),
                    },
                    GradientStop {
                        offset: 1.0,
                        color: Rgba8::new(40, 220, 140, 210),
                    },
                ],
            },
        ],
        strokes: vec![first_stroke, second_stroke],
        fill_rule: FillRule::EvenOdd,
    };
    let mut vector_layer =
        Layer::new("vec", "Vecteur enrichi", LayerKind::Vector).with_vector(vector);
    vector_layer.opacity = 0.9;
    vector_layer.transform = Affine::translation(2.0, 1.0);

    let mut content = ContentMap::new();
    content.set_raster("fond", Arc::clone(&backdrop));
    let layers = [vector_layer, raster_layer("fond")];
    let mut doc = document(width, height, &layers, &content);
    doc.revision = 77;

    let expected = cpu_frame(&doc);
    let actual = renderer
        .render_document(&doc)
        .expect("rendu GPU vecteurs enrichis");
    assert_parity(&expected, &actual, "vecteurs enrichis multi-fills/strokes");
}
