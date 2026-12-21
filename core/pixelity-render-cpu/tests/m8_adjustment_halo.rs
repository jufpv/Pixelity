//! Contrat halo des calques de réglage spatiaux dans le rendu tuilé (P9/M9).
//!
//! Vérifie que `denoise`, `deband`, `sharpen` (et les autres opérateurs
//! spatiaux) sont évalués sur un tampon étendu avec halo, à l'origine document,
//! et que le résultat multi-tuiles est **exactement** celui du plein buffer,
//! y compris pour un enchaînement de réglages spatiaux et avec masque/opacité.

mod support;

use std::sync::Arc;

use pixelity_app::ports::{RenderRequest, Renderer};
use pixelity_core::{
    compose_document, compose_tile, AdjustmentOp, ColorProfile, ContentMap, DocModel, LinRgba,
    Rgba8, TileId, Viewport,
};
use pixelity_render_cpu::CpuRenderer;

const WIDTH: u32 = 300;
const HEIGHT: u32 = 300;

fn mire_pixel(x: u32, y: u32) -> Rgba8 {
    let horizontal = Rgba8::lerp(
        Rgba8::rgb(18, 36, 92),
        Rgba8::rgb(244, 192, 88),
        x as f32 / (WIDTH - 1) as f32,
    );
    let vertical = Rgba8::lerp(
        horizontal,
        Rgba8::rgb(52, 184, 128),
        (y as f32 / (HEIGHT - 1) as f32) * 0.55,
    );
    if ((x / 11) + (y / 13)) % 2 == 0 {
        vertical
    } else {
        Rgba8::lerp(vertical, Rgba8::rgb(22, 26, 34), 0.2)
    }
}

fn base_linear() -> Vec<LinRgba> {
    (0..HEIGHT)
        .flat_map(|y| (0..WIDTH).map(move |x| (x, y)))
        .map(|(x, y)| mire_pixel(x, y).to_linear_premultiplied())
        .collect()
}

fn encode_linear(buffer: &[LinRgba]) -> Vec<u8> {
    let mut pixels = Vec::with_capacity(buffer.len() * 4);
    for pixel in buffer {
        let encoded = Rgba8::from_linear_premultiplied(*pixel);
        pixels.extend_from_slice(&[encoded.r, encoded.g, encoded.b, encoded.a]);
    }
    pixels
}

fn assemble_tiles(doc: &DocModel) -> Vec<u8> {
    let mut pixels = vec![0u8; (WIDTH * HEIGHT * 4) as usize];
    for row in 0..2u32 {
        for column in 0..2u32 {
            let tile = compose_tile(doc, TileId::new(column, row)).expect("tuile couverte");
            let x0 = column * 256;
            let y0 = row * 256;
            let usable_width = (WIDTH - x0).min(256);
            let usable_height = (HEIGHT - y0).min(256);
            for local_y in 0..usable_height {
                let destination = ((y0 + local_y) as usize * WIDTH as usize + x0 as usize) * 4;
                let source = local_y as usize * 256 * 4;
                let length = usable_width as usize * 4;
                pixels[destination..destination + length]
                    .copy_from_slice(&tile.as_bytes()[source..source + length]);
            }
        }
    }
    pixels
}

fn assert_same_pixels(actual: &[u8], expected: &[u8], context: &str) {
    assert_eq!(
        actual.len(),
        expected.len(),
        "{context} : tailles différentes"
    );
    if let Some(index) = actual
        .iter()
        .zip(expected.iter())
        .position(|(left, right)| left != right)
    {
        let pixel = index / 4;
        let x = pixel as u32 % WIDTH;
        let y = pixel as u32 / WIDTH;
        let delta = actual[index].abs_diff(expected[index]);
        panic!(
            "{context} : premier écart en ({x}, {y}) canal {} : {} vs {} (Δ {delta})",
            index % 4,
            actual[index],
            expected[index]
        );
    }
}

fn render_with_cpu(doc: &DocModel) -> Vec<u8> {
    let mut renderer = CpuRenderer::new();
    let request = RenderRequest {
        viewport: Viewport::fit(WIDTH, HEIGHT, WIDTH, HEIGHT),
        dirty: Vec::new(),
    };
    renderer
        .render_viewport(doc, &request)
        .expect("rendu viewport")
        .pixels
}

fn document_with(
    adjustments: Vec<(&str, AdjustmentOp)>,
    mask: Option<Arc<pixelity_core::TileGrid>>,
    opacity: f32,
) -> DocModel {
    let mut content = ContentMap::new();
    content.set_raster("mire", support::grid(WIDTH, HEIGHT, mire_pixel));
    if let Some(mask) = &mask {
        for (id, _) in &adjustments {
            content.set_mask(*id, Arc::clone(mask));
        }
    }
    // `adjustments` est fourni bas → haut ; l'ordre du panneau est haut
    // d'abord, donc chaque nouveau calque est inséré en tête.
    let mut layers = vec![support::raster("mire")];
    let mut ops = Vec::new();
    for (id, op) in adjustments {
        let mut layer = support::adjustment_layer(id);
        layer.opacity = opacity;
        layers.insert(0, layer);
        ops.push((id.to_string(), op));
    }
    support::adjustment_document(
        WIDTH,
        HEIGHT,
        ColorProfile::Srgb,
        &layers,
        &content,
        &ops,
        9,
    )
}

#[test]
fn enchainement_reglages_spatiaux_exact_plein_buffer() {
    let deband = support::adjustment_op("deband", "adj:test", |controls| {
        controls.set_number("adj:test", "strength", 0.85);
        controls.set_number("adj:test", "preserveDetail", 0.35);
    });
    let denoise = support::adjustment_op("denoise", "adj:test", |controls| {
        controls.set_number("adj:test", "luminance", 0.55);
        controls.set_number("adj:test", "chroma", 0.35);
        controls.set_number("adj:test", "detail", 0.45);
        controls.set_choice("adj:test", "engine", "Rapide");
    });
    let sharpen = support::adjustment_op("sharpen", "adj:test", |controls| {
        controls.set_number("adj:test", "amount", 0.7);
        controls.set_number("adj:test", "radius", 1.4);
        controls.set_number("adj:test", "threshold", 0.01);
        controls.set_number("adj:test", "halo", 1.0);
    });
    let doc = document_with(
        vec![
            ("adj-deband", deband.clone()),
            ("adj-denoise", denoise.clone()),
            ("adj-sharpen", sharpen.clone()),
        ],
        None,
        1.0,
    );
    let frame = compose_document(&doc);
    assert_same_pixels(&frame.pixels, &assemble_tiles(&doc), "assemble_tiles");
    assert_same_pixels(&frame.pixels, &render_with_cpu(&doc), "renderer");

    // Référence plein buffer : même ordre bas → haut sur le tampon linéaire.
    let mut full = base_linear();
    deband.apply_buffer(&mut full, WIDTH, HEIGHT);
    denoise.apply_buffer(&mut full, WIDTH, HEIGHT);
    sharpen.apply_buffer(&mut full, WIDTH, HEIGHT);
    let expected = encode_linear(&full);
    assert_same_pixels(
        &frame.pixels,
        &expected,
        "enchaînement spatial tuilé vs plein buffer",
    );
}

#[test]
fn reglage_spatial_masque_et_opacite_sans_couture() {
    let op = support::adjustment_op("denoise", "adj:test", |controls| {
        controls.set_number("adj:test", "luminance", 0.6);
        controls.set_number("adj:test", "chroma", 0.45);
        controls.set_number("adj:test", "detail", 0.4);
        controls.set_choice("adj:test", "engine", "Qualité");
    });
    let mask = support::grid(WIDTH, HEIGHT, |x, y| {
        let value = if (x / 24 + y / 24) % 3 == 0 {
            0
        } else if x < 180 {
            255
        } else {
            ((x * 255) / (WIDTH - 1)) as u8
        };
        Rgba8::rgb(value, value, value)
    });
    let opacity = 0.75f32;
    let doc = document_with(
        vec![("adj-denoise", op.clone())],
        Some(mask.clone()),
        opacity,
    );
    let frame = compose_document(&doc);
    assert_same_pixels(
        &frame.pixels,
        &assemble_tiles(&doc),
        "assemble_tiles masqué",
    );
    assert_same_pixels(&frame.pixels, &render_with_cpu(&doc), "renderer masqué");

    let base = base_linear();
    let mut adjusted = base.clone();
    op.apply_buffer(&mut adjusted, WIDTH, HEIGHT);
    let mut expected = Vec::with_capacity(base.len());
    for y in 0..HEIGHT {
        for x in 0..WIDTH {
            let index = (y * WIDTH + x) as usize;
            let original = base[index];
            let source = adjusted[index];
            let mask_value = mask.get(x as i32, y as i32).r as f32 / 255.0;
            let factor = (opacity * mask_value).clamp(0.0, 1.0);
            let target = LinRgba {
                r: source.r.clamp(0.0, original.a),
                g: source.g.clamp(0.0, original.a),
                b: source.b.clamp(0.0, original.a),
                a: original.a,
            };
            let mixed = original.lerp(target, factor);
            let alpha = mixed.a.clamp(0.0, 1.0);
            expected.push(LinRgba {
                r: mixed.r.clamp(0.0, alpha),
                g: mixed.g.clamp(0.0, alpha),
                b: mixed.b.clamp(0.0, alpha),
                a: alpha,
            });
        }
    }
    assert_same_pixels(
        &frame.pixels,
        &encode_linear(&expected),
        "masque et opacité tuilés vs plein buffer",
    );
}
