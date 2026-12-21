//! Campagne hôte reproductible M9 : budgets `docs/PERFORMANCE.md` et opérations
//! M8 restantes, sur mires synthétiques déterministes.
//!
//! ```sh
//! cargo run --manifest-path core/pixelity-bench/m9/Cargo.toml --release --bin m9_bench -- --help
//! ```
//!
//! Le binaire mesure les scénarios en processus ; le script
//! `tools/m9_bench.py` ajoute les mesures externes (pic RSS du scénario
//! `memory24` et temps de démarrage « cold-ish » en processus neuf) puis écrit
//! un JSON unique. Le script `tools/m9_gate.py` vérifie budgets et régressions
//! (> 10 %) par rapport à une référence.
//!
//! Limite : mesures sur hôte (release), sans tablette Android réelle, sans
//! pont FFI/Flutter et sans GPU. Les chiffres Android restent à relever.

#![forbid(unsafe_code)]

use std::collections::BTreeSet;
use std::fs;
use std::process::ExitCode;
use std::sync::Arc;
use std::time::Instant;

use pixelity_app::ports::{RenderRequest, Renderer};
use pixelity_core::auto_retouch::{
    analyze_auto_enhance, auto_crop_bounds, background_mask, deband_grid, denoise_grid,
    detect_straighten_angle, plan_auto_crop, super_resolution_grid_default, AutoCropOptions,
};
use pixelity_core::effects::{apply_effect_defaults, EFFECT_IDS};
use pixelity_core::paint::{BrushSettings, PaintStroke, PointerSample};
use pixelity_core::retouch::{RetouchKind, RetouchSettings, RetouchStroke};
use pixelity_core::{
    AdjustmentInfo, AdjustmentOp, Affine, BlendMode, ColorProfile, ContentMap, ControlStore,
    DocModel, Layer, LayerKind, LinRgba, Rect, Rgba8, TileGrid, TileId, Viewport,
};
use pixelity_io::{decode_image, detect_format, encode_image, EncodeOptions, ImageFormat};
use pixelity_render_cpu::CpuRenderer;

const WIDTH: u32 = 4000;
const HEIGHT: u32 = 3000;
const DOC24_WIDTH: u32 = 6000;
const DOC24_HEIGHT: u32 = 4000;
const DISPLAY_WIDTH: u32 = 1600;
const DISPLAY_HEIGHT: u32 = 1200;
const PREVIEW_WIDTH: u32 = 1600;
const PREVIEW_HEIGHT: u32 = 900;
const JPEG_QUALITY: f32 = 0.9;
const DEFAULT_PASSES: usize = 3;
const DEFAULT_WARMUP: usize = 1;
const DEFAULT_PREVIEW_TICKS: usize = 20;
const DEFAULT_FRAMES: usize = 60;

// Budgets docs/PERFORMANCE.md (hôte : borne optimiste, cible réelle Android).
const OPEN_BUDGET_MS: f64 = 1500.0;
const PANZOOM_BUDGET_MS: f64 = 8.0;
const COMPOSITION_BUDGET_MS: f64 = 120.0;
const PREVIEW_BUDGET_MS: f64 = 1000.0 / 30.0;
const ADJUSTMENT_FULL_BUDGET_MS: f64 = 300.0;
const BRUSH_BUDGET_MS: f64 = 1000.0 / 120.0;
const EXPORT_BUDGET_MS: f64 = 800.0;
// Critère DoD M8 (mesuré ici en complément des budgets de performance).
const M8_BUDGET_MS: f64 = 2000.0;

struct Args {
    passes: usize,
    warmup: usize,
    preview_ticks: usize,
    frames: usize,
    only: Option<String>,
    json: Option<String>,
    help: bool,
    write_fixture: Option<String>,
    cold_probe: Option<String>,
}

impl Default for Args {
    fn default() -> Self {
        Self {
            passes: DEFAULT_PASSES,
            warmup: DEFAULT_WARMUP,
            preview_ticks: DEFAULT_PREVIEW_TICKS,
            frames: DEFAULT_FRAMES,
            only: None,
            json: None,
            help: false,
            write_fixture: None,
            cold_probe: None,
        }
    }
}

impl Args {
    fn parse() -> Result<Self, String> {
        let mut args = Self::default();
        let mut iter = std::env::args().skip(1);
        while let Some(argument) = iter.next() {
            match argument.as_str() {
                "--help" | "-h" => args.help = true,
                "--passes" | "--warmup" | "--preview-ticks" | "--frames" | "--only" | "--json"
                | "--write-fixture" | "--cold-probe" => {
                    let value = iter
                        .next()
                        .ok_or_else(|| format!("{argument} attend une valeur"))?;
                    match argument.as_str() {
                        "--passes" => args.passes = parse_count(&argument, &value)?,
                        "--warmup" => args.warmup = parse_optional_count(&argument, &value)?,
                        "--preview-ticks" => args.preview_ticks = parse_count(&argument, &value)?,
                        "--frames" => args.frames = parse_count(&argument, &value)?,
                        "--only" => args.only = Some(value),
                        "--json" => args.json = Some(value),
                        "--write-fixture" => args.write_fixture = Some(value),
                        "--cold-probe" => args.cold_probe = Some(value),
                        _ => unreachable!(),
                    }
                }
                other => return Err(format!("argument inconnu : {other:?} (essayer --help)")),
            }
        }
        Ok(args)
    }

    fn usage() -> &'static str {
        "m9_bench — campagne hôte M9 (budgets de performance + opérations M8 restantes)

Usage : m9_bench [OPTIONS]

Options :
  --passes N           passes mesurées par cas (défaut 3)
  --warmup N           échauffements ignorés (défaut 1, 0 accepté)
  --preview-ticks N    ticks du slider preview (défaut 20)
  --frames N           frames pan/zoom mesurées (défaut 60)
  --only FILTRE        n'exécute que les scénarios dont le nom contient FILTRE
  --json CHEMIN        écrit le JSON des métriques dans CHEMIN
  --write-fixture F    écrit la fixture JPEG 12 MP dans F puis quitte
  --cold-probe F       ouvre la fixture F en processus neuf et imprime un JSON
  --help, -h           affiche cette aide

Le script tools/m9_bench.py orchestre la campagne complète (dont pic RSS
memory24 et cold start en processus neuf) ; tools/m9_gate.py vérifie les
budgets et les régressions > 10 %. Mesures hôte uniquement, pas Android."
    }
}

fn parse_count(option: &str, value: &str) -> Result<usize, String> {
    let parsed = value
        .parse::<usize>()
        .map_err(|_| format!("{option} : entier invalide {value:?}"))?;
    if parsed == 0 {
        return Err(format!("{option} doit être supérieur à zéro"));
    }
    Ok(parsed)
}

fn parse_optional_count(option: &str, value: &str) -> Result<usize, String> {
    value
        .parse::<usize>()
        .map_err(|_| format!("{option} : entier invalide {value:?}"))
}

fn should_run(ctx: &Args, name: &str) -> bool {
    ctx.only
        .as_ref()
        .is_none_or(|filter| name.contains(filter.as_str()) || filter.contains(name))
}

#[derive(Clone, Copy, Debug)]
struct Stats {
    min: f64,
    median: f64,
    p95: f64,
    max: f64,
}

impl Stats {
    fn from_samples(samples: &[f64]) -> Self {
        let mut sorted = samples.to_vec();
        sorted.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        let min = sorted.first().copied().unwrap_or(0.0);
        let max = sorted.last().copied().unwrap_or(0.0);
        let median = if sorted.is_empty() {
            0.0
        } else if sorted.len() % 2 == 1 {
            sorted[sorted.len() / 2]
        } else {
            let middle = sorted.len() / 2;
            (sorted[middle - 1] + sorted[middle]) / 2.0
        };
        let index = (sorted.len() * 95).div_ceil(100).saturating_sub(1);
        let p95 = sorted.get(index).copied().unwrap_or(max);
        Self {
            min,
            median,
            p95,
            max,
        }
    }
}

#[derive(Clone, Debug)]
struct Metric {
    name: String,
    scope: &'static str,
    unit: &'static str,
    stat: &'static str,
    value: f64,
    budget: Option<f64>,
    enforced: bool,
    samples: usize,
    min: f64,
    median: f64,
    p95: f64,
    max: f64,
    details: String,
}

impl Metric {
    #[allow(clippy::too_many_arguments)]
    fn latency(
        name: &str,
        scope: &'static str,
        stat: &'static str,
        stats: Stats,
        samples: usize,
        budget: Option<f64>,
        enforced: bool,
        details: String,
    ) -> Self {
        let value = if stat == "p95" {
            stats.p95
        } else {
            stats.median
        };
        Self {
            name: name.to_string(),
            scope,
            unit: "ms",
            stat,
            value,
            budget,
            enforced,
            samples,
            min: stats.min,
            median: stats.median,
            p95: stats.p95,
            max: stats.max,
            details,
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn value(
        name: &str,
        scope: &'static str,
        unit: &'static str,
        stat: &'static str,
        value: f64,
        budget: Option<f64>,
        enforced: bool,
        details: String,
    ) -> Self {
        Self {
            name: name.to_string(),
            scope,
            unit,
            stat,
            value,
            budget,
            enforced,
            samples: 1,
            min: value,
            median: value,
            p95: value,
            max: value,
            details,
        }
    }

    fn ok(&self) -> bool {
        self.budget.is_none_or(|budget| self.value <= budget)
    }
}

#[allow(clippy::too_many_arguments)]
fn measure_case<T>(
    name: &str,
    scope: &'static str,
    ctx: &Args,
    budget: Option<f64>,
    enforced: bool,
    stat: &'static str,
    mut run: impl FnMut() -> Result<T, String>,
    mut validate: impl FnMut(&T) -> Result<String, String>,
) -> Result<Metric, String> {
    for _ in 0..ctx.warmup {
        let value = run().map_err(|error| format!("{name} (échauffement) : {error}"))?;
        validate(&value).map_err(|error| format!("{name} (échauffement) : {error}"))?;
    }
    let mut samples = Vec::with_capacity(ctx.passes);
    let mut details = String::new();
    for pass in 0..ctx.passes {
        let started = Instant::now();
        let value = run().map_err(|error| format!("{name} passe {} : {error}", pass + 1))?;
        let elapsed = started.elapsed().as_secs_f64() * 1_000.0;
        details = validate(&value)
            .map_err(|error| format!("{name} passe {} (validation) : {error}", pass + 1))?;
        drop(value);
        samples.push(elapsed);
    }
    Ok(Metric::latency(
        name,
        scope,
        stat,
        Stats::from_samples(&samples),
        samples.len(),
        budget,
        enforced,
        details,
    ))
}

fn margin_percent(budget: f64, value: f64) -> f64 {
    (budget - value) / budget * 100.0
}

// ---------------------------------------------------------------------------
// Mires synthétiques
// ---------------------------------------------------------------------------

#[inline]
fn synthetic_pixel(x: u32, y: u32) -> [u8; 4] {
    if x < WIDTH / 10 && y < HEIGHT / 10 {
        return [210, 90, 40, 255];
    }
    if x >= WIDTH * 9 / 10 && y < HEIGHT / 12 {
        return [30, 60, 180, 255];
    }
    if y >= HEIGHT * 7 / 8 && (WIDTH / 3..WIDTH * 2 / 3).contains(&x) {
        let span = (WIDTH / 3).max(1);
        let t = x - WIDTH / 3;
        let alpha = (40 + t * 200 / span).min(255) as u8;
        return [40, 190, 120, alpha];
    }
    let gx = x * 180 / WIDTH;
    let gy = y * 150 / HEIGHT;
    let checker = ((x / 24 + y / 24) % 2) * 28;
    let stripes = ((x * 3 + y) / 19 % 4) * 12;
    let r = (35 + gx * 3 / 4 + checker + stripes).min(255) as u8;
    let g = (45 + gy + checker / 2 + stripes).min(255) as u8;
    let b = (80 + (gx + gy) / 2 + stripes).min(255) as u8;
    [r, g, b, 255]
}

fn synthetic_rgba() -> Vec<u8> {
    let mut pixels = Vec::with_capacity((WIDTH as usize) * (HEIGHT as usize) * 4);
    for y in 0..HEIGHT {
        for x in 0..WIDTH {
            pixels.extend_from_slice(&synthetic_pixel(x, y));
        }
    }
    pixels
}

fn grid_from_pixels(pixels: &[u8], width: u32, height: u32) -> TileGrid {
    TileGrid::from_fn(width, height, |x, y| {
        let offset = ((y * width + x) * 4) as usize;
        Rgba8::new(
            pixels[offset],
            pixels[offset + 1],
            pixels[offset + 2],
            pixels[offset + 3],
        )
    })
}

fn encode_options(format: ImageFormat, quality: f32, transparent: bool) -> EncodeOptions {
    EncodeOptions {
        format,
        quality,
        keep_metadata: false,
        transparent,
    }
}

fn solid_grid(width: u32, height: u32, color: Rgba8) -> TileGrid {
    let mut grid = TileGrid::new(width, height);
    let pattern = [color.r, color.g, color.b, color.a];
    for tile_y in 0..grid.tile_rows() {
        for tile_x in 0..grid.tile_columns() {
            let id = TileId::new(tile_x, tile_y);
            if let Some(tile) = grid.tile_mut(id) {
                for pixel in tile.as_bytes_mut().chunks_exact_mut(4) {
                    pixel.copy_from_slice(&pattern);
                }
            }
        }
    }
    grid
}

fn single_layer_doc(grid: TileGrid, width: u32, height: u32, revision: u64) -> DocModel {
    let mut content = ContentMap::new();
    content.set_raster("layer-0", Arc::new(grid));
    let layers = [Layer::new("layer-0", "Calque 12 MP", LayerKind::Raster)];
    DocModel::from_layers(width, height, &layers, &content, revision)
}

fn validate_frame_parts(
    frame_width: u32,
    frame_height: u32,
    pixels: &[u8],
    width: u32,
    height: u32,
    label: &str,
) -> Result<usize, String> {
    let expected = width as usize * height as usize * 4;
    if frame_width != width || frame_height != height || pixels.len() != expected {
        return Err(format!(
            "{label} : frame {frame_width}×{frame_height} ({} octets) au lieu de {width}×{height} ({expected})",
            pixels.len()
        ));
    }
    let opaque = pixels.chunks_exact(4).filter(|pixel| pixel[3] != 0).count();
    if opaque == 0 {
        return Err(format!("{label} : frame entièrement transparente"));
    }
    Ok(opaque)
}

fn validate_frame(
    frame: &pixelity_app::ports::Frame,
    width: u32,
    height: u32,
    label: &str,
) -> Result<usize, String> {
    validate_frame_parts(
        frame.width,
        frame.height,
        &frame.pixels,
        width,
        height,
        label,
    )
}

fn validate_core_frame(
    frame: &pixelity_core::Frame,
    width: u32,
    height: u32,
    label: &str,
) -> Result<usize, String> {
    validate_frame_parts(
        frame.width,
        frame.height,
        &frame.pixels,
        width,
        height,
        label,
    )
}

fn count_opaque_pixels(frame: &[u8]) -> usize {
    frame.chunks_exact(4).filter(|pixel| pixel[3] != 0).count()
}

fn count_changed_pixels(frame: &[u8], reference: &[u8]) -> usize {
    frame
        .chunks_exact(4)
        .zip(reference.chunks_exact(4))
        .filter(|(left, right)| left != right)
        .count()
}

fn frame_hash(pixels: &[u8]) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325u64;
    for byte in pixels {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x100_0000_01b3);
    }
    hash
}

// ---------------------------------------------------------------------------
// 1. Ouverture 12 MP (JPEG + tuiles + première frame complète)
// ---------------------------------------------------------------------------

fn validate_decoded(
    decoded: &pixelity_io::DecodedImage,
    width: u32,
    height: u32,
    label: &str,
) -> Result<usize, String> {
    if decoded.width != width || decoded.height != height {
        return Err(format!(
            "{label} : dimensions {}×{} au lieu de {width}×{height}",
            decoded.width, decoded.height
        ));
    }
    let expected = width as usize * height as usize * 4;
    if decoded.pixels.len() != expected {
        return Err(format!(
            "{label} : {} octets de pixels au lieu de {expected}",
            decoded.pixels.len()
        ));
    }
    let opaque = decoded
        .pixels
        .chunks_exact(4)
        .filter(|pixel| pixel[3] != 0)
        .count();
    if opaque == 0 {
        return Err(format!("{label} : image décodée entièrement transparente"));
    }
    Ok(opaque)
}

fn run_opening(ctx: &Args) -> Result<Vec<Metric>, String> {
    if !should_run(ctx, "opening/") {
        return Ok(Vec::new());
    }
    let mut metrics = Vec::new();
    let started = Instant::now();
    let rgba = synthetic_rgba();
    let jpeg_bytes = encode_image(
        WIDTH,
        HEIGHT,
        &rgba,
        &encode_options(ImageFormat::Jpeg, JPEG_QUALITY, true),
    )
    .map_err(|error| format!("ouverture : encodage JPEG de préparation : {error}"))?;
    let prepare_ms = started.elapsed().as_secs_f64() * 1_000.0;
    drop(rgba);
    if detect_format(&jpeg_bytes) != Some(ImageFormat::Jpeg) {
        return Err("ouverture : signature JPEG de préparation invalide".to_string());
    }
    println!(
        "  [préparation ouverture] JPEG q0.9 {} octets en {:.1} ms (hors mesure)",
        jpeg_bytes.len(),
        prepare_ms
    );

    if should_run(ctx, "opening/decode_jpeg") {
        let metric = measure_case(
            "opening/decode_jpeg",
            "m9",
            ctx,
            None,
            false,
            "median",
            || decode_image(&jpeg_bytes).map_err(|error| error.to_string()),
            |decoded| {
                let opaque = validate_decoded(decoded, WIDTH, HEIGHT, "décodage JPEG")?;
                Ok(format!(
                    "{WIDTH}×{HEIGHT}, {} octets JPEG, {opaque} px non transparents",
                    jpeg_bytes.len()
                ))
            },
        )?;
        metrics.push(metric);
    }

    if should_run(ctx, "opening/tiles") {
        let reference = decode_image(&jpeg_bytes)
            .map_err(|error| format!("ouverture : décodage de référence : {error}"))?;
        validate_decoded(&reference, WIDTH, HEIGHT, "référence")?;
        let metric = measure_case(
            "opening/tiles",
            "m9",
            ctx,
            None,
            false,
            "median",
            || Ok(grid_from_pixels(&reference.pixels, WIDTH, HEIGHT)),
            |grid| {
                if grid.width() != WIDTH || grid.height() != HEIGHT || grid.tile_count() == 0 {
                    return Err(format!(
                        "grille {}×{} ({} tuiles) invalide",
                        grid.width(),
                        grid.height(),
                        grid.tile_count()
                    ));
                }
                let sample = grid.get(WIDTH as i32 / 2, HEIGHT as i32 / 2);
                if sample.a == 0 {
                    return Err("pixel central transparent dans les tuiles".to_string());
                }
                Ok(format!(
                    "{} tuiles 256², {} octets de tuiles",
                    grid.tile_count(),
                    grid.byte_len()
                ))
            },
        )?;
        metrics.push(metric);
    }

    if should_run(ctx, "opening/display_full") {
        let viewport = Viewport::fit(WIDTH, HEIGHT, DISPLAY_WIDTH, DISPLAY_HEIGHT);
        let metric = measure_case(
            "opening/display_full",
            "m9",
            ctx,
            Some(OPEN_BUDGET_MS),
            true,
            "median",
            || {
                let t0 = Instant::now();
                let decoded =
                    decode_image(&jpeg_bytes).map_err(|error| format!("décodage : {error}"))?;
                let decode_ms = t0.elapsed().as_secs_f64() * 1_000.0;
                let t1 = Instant::now();
                let grid = grid_from_pixels(&decoded.pixels, WIDTH, HEIGHT);
                let tiles_ms = t1.elapsed().as_secs_f64() * 1_000.0;
                let t2 = Instant::now();
                let document = single_layer_doc(grid, WIDTH, HEIGHT, 1);
                let mut renderer = CpuRenderer::new();
                let request = RenderRequest {
                    viewport,
                    dirty: Vec::new(),
                };
                let frame = renderer
                    .render_viewport(&document, &request)
                    .map_err(|error| format!("première frame : {error}"))?;
                let render_ms = t2.elapsed().as_secs_f64() * 1_000.0;
                Ok((decoded, frame, decode_ms, tiles_ms, render_ms))
            },
            |(decoded, frame, decode_ms, tiles_ms, render_ms)| {
                validate_decoded(decoded, WIDTH, HEIGHT, "décodage")?;
                let opaque = validate_frame(frame, DISPLAY_WIDTH, DISPLAY_HEIGHT, "frame")?;
                Ok(format!(
                    "4000×3000 → frame {DISPLAY_WIDTH}×{DISPLAY_HEIGHT} fit, {opaque} px opaques ; dernière passe décodage {decode_ms:.2} ms + tuiles {tiles_ms:.2} ms + frame {render_ms:.2} ms"
                ))
            },
        )?;
        metrics.push(metric);
    }
    Ok(metrics)
}

// ---------------------------------------------------------------------------
// 2. Composition 8 calques 12 MP et pan/zoom cache chaud
// ---------------------------------------------------------------------------

fn build_eight_layer_doc(width: u32, height: u32) -> DocModel {
    const PALETTE: [(Rgba8, BlendMode); 8] = [
        (Rgba8::rgb(200, 60, 40), BlendMode::Multiply),
        (Rgba8::rgb(40, 120, 200), BlendMode::Screen),
        (Rgba8::rgb(220, 200, 60), BlendMode::Overlay),
        (Rgba8::rgb(80, 200, 120), BlendMode::Normal),
        (Rgba8::rgb(160, 60, 180), BlendMode::Normal),
        (Rgba8::rgb(30, 180, 190), BlendMode::Normal),
        (Rgba8::rgb(210, 120, 130), BlendMode::Normal),
        (Rgba8::rgb(90, 90, 210), BlendMode::Normal),
    ];
    let mut layers = Vec::with_capacity(PALETTE.len());
    let mut content = ContentMap::new();
    for (index, (color, blend)) in PALETTE.iter().enumerate() {
        let id = format!("layer-{index}");
        content.set_raster(id.as_str(), Arc::new(solid_grid(width, height, *color)));
        let mut layer = Layer::new(id.as_str(), format!("Calque {index}"), LayerKind::Raster);
        layer.blend = blend.label().to_string();
        layer.opacity = if index % 3 == 0 { 0.85 } else { 1.0 };
        layers.push(layer);
    }
    DocModel::from_layers(width, height, &layers, &content, 1)
}

fn measure_viewport_frames(
    ctx: &Args,
    doc: &DocModel,
    name: &str,
    viewport_for: impl Fn(usize, usize) -> Viewport,
) -> Result<Metric, String> {
    let mut renderer = CpuRenderer::new();
    // Cache chaud : une frame complète compose les 192 tuiles (48 Mio < 256 Mio).
    let warm_request = RenderRequest {
        viewport: Viewport::fit(WIDTH, HEIGHT, DISPLAY_WIDTH, DISPLAY_HEIGHT),
        dirty: Vec::new(),
    };
    let warm_frame = renderer
        .render_viewport(doc, &warm_request)
        .map_err(|error| format!("{name} : cache chaud : {error}"))?;
    validate_frame(
        &warm_frame,
        DISPLAY_WIDTH,
        DISPLAY_HEIGHT,
        "frame de préchauffage",
    )?;
    drop(warm_frame);
    let warm_tiles = renderer.stats().tiles_composed;
    if warm_tiles == 0 {
        return Err(format!("{name} : aucune tuile composée au préchauffage"));
    }
    for _ in 0..ctx.warmup {
        let request = RenderRequest {
            viewport: viewport_for(0, ctx.frames),
            dirty: Vec::new(),
        };
        let _ = renderer
            .render_viewport(doc, &request)
            .map_err(|error| format!("{name} : échauffement : {error}"))?;
    }
    let mut samples = Vec::with_capacity(ctx.frames);
    let mut recomposed = 0u64;
    let mut hashes = BTreeSet::new();
    for frame_index in 0..ctx.frames {
        let request = RenderRequest {
            viewport: viewport_for(frame_index, ctx.frames),
            dirty: Vec::new(),
        };
        let started = Instant::now();
        let frame = renderer
            .render_viewport(doc, &request)
            .map_err(|error| format!("{name} : frame {frame_index} : {error}"))?;
        let elapsed = started.elapsed().as_secs_f64() * 1_000.0;
        let opaque = validate_frame(&frame, PREVIEW_WIDTH, PREVIEW_HEIGHT, name)?;
        if opaque != (PREVIEW_WIDTH as usize * PREVIEW_HEIGHT as usize) {
            return Err(format!(
                "{name} : frame {frame_index} partiellement transparente ({opaque} px opaques)"
            ));
        }
        recomposed += renderer.stats().tiles_composed;
        hashes.insert(frame_hash(&frame.pixels));
        samples.push(elapsed);
    }
    if hashes.len() < 2 {
        return Err(format!("{name} : toutes les frames sont identiques"));
    }
    let stats = Stats::from_samples(&samples);
    Ok(Metric::latency(
        name,
        "m9",
        "p95",
        stats,
        samples.len(),
        Some(PANZOOM_BUDGET_MS),
        true,
        format!(
            "{} calques, cache chaud {warm_tiles} tuiles, {} frames {}×{} 1:1, {recomposed} recompositions, {} frames distinctes",
            doc.root.children.len(),
            samples.len(),
            PREVIEW_WIDTH,
            PREVIEW_HEIGHT,
            hashes.len()
        ),
    ))
}

fn run_panzoom_composition(ctx: &Args) -> Result<Vec<Metric>, String> {
    let need_composition = should_run(ctx, "composition/eight_layers_full");
    let need_pan = should_run(ctx, "panzoom/pan");
    let need_zoom = should_run(ctx, "panzoom/zoom");
    if !need_composition && !need_pan && !need_zoom {
        return Ok(Vec::new());
    }
    let mut metrics = Vec::new();

    if need_composition {
        let setup_started = Instant::now();
        let doc = build_eight_layer_doc(WIDTH, HEIGHT);
        println!(
            "  [préparation composition] 8 calques 4000×3000 en {:.1} ms (hors mesure)",
            setup_started.elapsed().as_secs_f64() * 1_000.0
        );
        let request = RenderRequest {
            viewport: Viewport::fit(WIDTH, HEIGHT, WIDTH, HEIGHT),
            dirty: Vec::new(),
        };
        let mut renderer = CpuRenderer::new();
        let metric = measure_case(
            "composition/eight_layers_full",
            "m9",
            ctx,
            Some(COMPOSITION_BUDGET_MS),
            true,
            "median",
            || {
                renderer.reset(doc.revision);
                let started = Instant::now();
                let frame = renderer
                    .render_viewport(&doc, &request)
                    .map_err(|error| error.to_string())?;
                let elapsed = started.elapsed().as_secs_f64() * 1_000.0;
                Ok((frame, elapsed, renderer.stats()))
            },
            |(frame, elapsed, stats)| {
                validate_frame(frame, WIDTH, HEIGHT, "composition")?;
                let center = ((HEIGHT as usize / 2) * WIDTH as usize + WIDTH as usize / 2) * 4;
                if frame.pixels.get(center + 3).copied().unwrap_or(0) == 0 {
                    return Err("pixel central transparent".to_string());
                }
                Ok(format!(
                    "8 calques 4000×3000, {} tuiles composées, dernière passe {elapsed:.2} ms",
                    stats.tiles_composed
                ))
            },
        )?;
        metrics.push(metric);
    }

    if need_pan || need_zoom {
        // Document 12 MP texturé (dégradé + damier + rayures) pour que les
        // frames pan/zoom diffèrent réellement et sollicitent l'échantillonnage.
        let setup_started = Instant::now();
        let content = build_adjustment_content();
        let pan_doc = DocModel::from_layers(
            WIDTH,
            HEIGHT,
            &[Layer::new("raster", "Image", LayerKind::Raster)],
            &content,
            1,
        );
        println!(
            "  [préparation pan/zoom] document texturé 1 calque 4000×3000 en {:.1} ms (hors mesure)",
            setup_started.elapsed().as_secs_f64() * 1_000.0
        );

        if need_pan {
            let viewport_for = |index: usize, count: usize| -> Viewport {
                let t = index as f64 / count.max(1) as f64;
                let angle = t * std::f64::consts::TAU;
                let base_x = f64::from((WIDTH - PREVIEW_WIDTH) / 2);
                let base_y = f64::from((HEIGHT - PREVIEW_HEIGHT) / 2);
                Viewport {
                    x: base_x + 300.0 * angle.sin(),
                    y: base_y + 200.0 * angle.cos(),
                    width: f64::from(PREVIEW_WIDTH),
                    height: f64::from(PREVIEW_HEIGHT),
                    out_width: PREVIEW_WIDTH,
                    out_height: PREVIEW_HEIGHT,
                }
            };
            metrics.push(measure_viewport_frames(
                ctx,
                &pan_doc,
                "panzoom/pan",
                viewport_for,
            )?);
        }

        if need_zoom {
            let viewport_for = |index: usize, count: usize| -> Viewport {
                let t = index as f64 / count.max(1) as f64;
                let zoom = 1.0 + 0.5 * (t * std::f64::consts::TAU).sin();
                let width = f64::from(PREVIEW_WIDTH) / zoom;
                let height = f64::from(PREVIEW_HEIGHT) / zoom;
                let center_x = f64::from(WIDTH) / 2.0;
                let center_y = f64::from(HEIGHT) / 2.0;
                Viewport {
                    x: center_x - width / 2.0,
                    y: center_y - height / 2.0,
                    width,
                    height,
                    out_width: PREVIEW_WIDTH,
                    out_height: PREVIEW_HEIGHT,
                }
            };
            metrics.push(measure_viewport_frames(
                ctx,
                &pan_doc,
                "panzoom/zoom",
                viewport_for,
            )?);
        }
    }
    Ok(metrics)
}

// ---------------------------------------------------------------------------
// 3. Réglages M5 : slider preview et application pleine résolution 12 MP
// ---------------------------------------------------------------------------

fn preview_viewport() -> Viewport {
    let x = f64::from((WIDTH - PREVIEW_WIDTH) / 2);
    let y = f64::from((HEIGHT - PREVIEW_HEIGHT) / 2);
    Viewport {
        x,
        y,
        width: f64::from(PREVIEW_WIDTH),
        height: f64::from(PREVIEW_HEIGHT),
        out_width: PREVIEW_WIDTH,
        out_height: PREVIEW_HEIGHT,
    }
}

fn build_adjustment_content() -> ContentMap {
    let mut content = ContentMap::new();
    let grid = TileGrid::from_fn(WIDTH, HEIGHT, |x, y| {
        let r = (50 + (x * 160 / WIDTH)) as u8;
        let g = (60 + (y * 150 / HEIGHT)) as u8;
        let checker = ((x / 8 + y / 8) % 2) * 70;
        let stripe = ((x + y) % 64) / 2;
        let b = (70 + checker + stripe) as u8;
        Rgba8::rgb(r, g, b)
    });
    content.set_raster("raster", Arc::new(grid));
    content
}

fn build_adjusted_doc(
    content: &ContentMap,
    info_exposure: &AdjustmentInfo,
    info_curves: &AdjustmentInfo,
    exposure: f64,
    curves: f64,
    revision: u64,
) -> DocModel {
    let mut controls = ControlStore::new();
    controls.set_number("adj:exposure", "exposure", exposure);
    controls.set_number("adj:curves", "strength", curves);
    let op_exposure = AdjustmentOp::resolve(info_exposure, "adj:exposure", &controls);
    let op_curves = AdjustmentOp::resolve(info_curves, "adj:curves", &controls);
    let layers = [
        Layer::new("adj:exposure", "Exposition", LayerKind::Adjustment),
        Layer::new("adj:curves", "Courbes", LayerKind::Adjustment),
        Layer::new("raster", "Image", LayerKind::Raster),
    ];
    DocModel::from_layers_with_render(
        WIDTH,
        HEIGHT,
        WIDTH,
        HEIGHT,
        Affine::IDENTITY,
        ColorProfile::Srgb,
        &layers,
        content,
        &[
            ("adj:exposure".to_string(), op_exposure),
            ("adj:curves".to_string(), op_curves),
        ],
        revision,
    )
}

fn tick_values(tick: i64) -> (f64, f64) {
    let t = tick.max(0) as f64;
    (0.25 + 0.03 * t, 0.25 + 0.015 * t)
}

#[allow(clippy::too_many_arguments)]
fn preview_tick(
    renderer: &mut CpuRenderer,
    content: &ContentMap,
    info_exposure: &AdjustmentInfo,
    info_curves: &AdjustmentInfo,
    viewport: &Viewport,
    dirty: &[Rect],
    tick: i64,
    revision: u64,
    baseline_pixels: &[u8],
) -> Result<(f64, usize), String> {
    let (exposure, curves) = tick_values(tick);
    let started = Instant::now();
    let document = build_adjusted_doc(
        content,
        info_exposure,
        info_curves,
        exposure,
        curves,
        revision,
    );
    let request = RenderRequest {
        viewport: *viewport,
        dirty: dirty.to_vec(),
    };
    let frame = renderer
        .render_viewport(&document, &request)
        .map_err(|error| error.to_string())?;
    let elapsed = started.elapsed().as_secs_f64() * 1_000.0;
    if frame.pixels.len() != baseline_pixels.len() {
        return Err(format!(
            "frame de {} octets au lieu de {}",
            frame.pixels.len(),
            baseline_pixels.len()
        ));
    }
    if count_opaque_pixels(&frame.pixels) == 0 {
        return Err("frame vide".to_string());
    }
    Ok((
        elapsed,
        count_changed_pixels(&frame.pixels, baseline_pixels),
    ))
}

fn run_preview_adjustment(ctx: &Args) -> Result<Vec<Metric>, String> {
    let need_preview = should_run(ctx, "preview/slider_tick");
    let need_full = should_run(ctx, "adjustment/full_res_12mp");
    if !need_preview && !need_full {
        return Ok(Vec::new());
    }
    let content = build_adjustment_content();
    let info_exposure = AdjustmentInfo::new("exposure", "Exposition", "Lumière", "Bench M9");
    let info_curves = AdjustmentInfo::new("curves", "Courbes", "Lumière et couleur", "Bench M9");
    let baseline_doc = DocModel::from_layers_with_render(
        WIDTH,
        HEIGHT,
        WIDTH,
        HEIGHT,
        Affine::IDENTITY,
        ColorProfile::Srgb,
        &[Layer::new("raster", "Image", LayerKind::Raster)],
        &content,
        &[],
        1,
    );
    let viewport = preview_viewport();
    let request = RenderRequest {
        viewport,
        dirty: Vec::new(),
    };
    let mut baseline_renderer = CpuRenderer::new();
    let baseline_frame = baseline_renderer
        .render_viewport(&baseline_doc, &request)
        .map_err(|error| format!("référence preview : {error}"))?;
    validate_frame(
        &baseline_frame,
        PREVIEW_WIDTH,
        PREVIEW_HEIGHT,
        "référence preview",
    )?;
    let mut metrics = Vec::new();

    if need_preview {
        let mut renderer = CpuRenderer::new();
        let full_dirty = vec![Rect::from_size(WIDTH, HEIGHT)];
        let mut samples = Vec::with_capacity(ctx.preview_ticks);
        let mut min_changes = usize::MAX;
        let mut revision = 2u64;
        preview_tick(
            &mut renderer,
            &content,
            &info_exposure,
            &info_curves,
            &viewport,
            &full_dirty,
            -1,
            revision,
            &baseline_frame.pixels,
        )
        .map_err(|error| format!("preview/slider_tick (échauffement) : {error}"))?;
        revision += 1;
        for tick in 0..ctx.preview_ticks {
            let current_revision = revision;
            revision += 1;
            let (elapsed, changed) = preview_tick(
                &mut renderer,
                &content,
                &info_exposure,
                &info_curves,
                &viewport,
                &full_dirty,
                tick as i64,
                current_revision,
                &baseline_frame.pixels,
            )
            .map_err(|error| format!("preview/slider_tick tick {tick} : {error}"))?;
            if changed == 0 {
                return Err(format!(
                    "preview/slider_tick tick {tick} : frame identique à la référence sans réglages"
                ));
            }
            min_changes = min_changes.min(changed);
            samples.push(elapsed);
        }
        let stats = Stats::from_samples(&samples);
        metrics.push(Metric::latency(
            "preview/slider_tick",
            "m9",
            "median",
            stats,
            samples.len(),
            Some(PREVIEW_BUDGET_MS),
            true,
            format!(
                "exposure+courbes, viewport {PREVIEW_WIDTH}×{PREVIEW_HEIGHT} dans document {WIDTH}×{HEIGHT}, cache invalidé par révision, {min_changes} px modifiés minimum"
            ),
        ));
    }

    if need_full {
        let full_doc =
            build_adjusted_doc(&content, &info_exposure, &info_curves, 0.75, 0.5, 10_000);
        let mut baseline_full_renderer = CpuRenderer::new();
        let full_baseline = baseline_full_renderer
            .render_document(&baseline_doc)
            .map_err(|error| format!("référence pleine résolution : {error}"))?;
        validate_frame(&full_baseline, WIDTH, HEIGHT, "référence pleine résolution")?;
        let mut renderer = CpuRenderer::new();
        let mut samples = Vec::with_capacity(ctx.passes);
        let mut details = String::new();
        for _ in 0..ctx.warmup {
            renderer.reset(full_doc.revision);
            let _ = renderer
                .render_document(&full_doc)
                .map_err(|error| format!("adjustment/full_res_12mp (échauffement) : {error}"))?;
        }
        for pass in 0..ctx.passes {
            renderer.reset(full_doc.revision);
            let started = Instant::now();
            let frame = renderer.render_document(&full_doc).map_err(|error| {
                format!("adjustment/full_res_12mp passe {} : {error}", pass + 1)
            })?;
            let elapsed = started.elapsed().as_secs_f64() * 1_000.0;
            validate_frame(
                &frame,
                WIDTH,
                HEIGHT,
                &format!("adjustment/full_res_12mp passe {}", pass + 1),
            )?;
            let changed = count_changed_pixels(&frame.pixels, &full_baseline.pixels);
            if changed == 0 {
                return Err(format!(
                    "adjustment/full_res_12mp passe {} : aucun pixel modifié",
                    pass + 1
                ));
            }
            details = format!(
                "exposure 0.75 EV + courbes force 0.5, {WIDTH}×{HEIGHT}, cache réinitialisé, {changed} px modifiés"
            );
            samples.push(elapsed);
        }
        metrics.push(Metric::latency(
            "adjustment/full_res_12mp",
            "m9",
            "median",
            Stats::from_samples(&samples),
            samples.len(),
            Some(ADJUSTMENT_FULL_BUDGET_MS),
            true,
            details,
        ));
    }
    Ok(metrics)
}

// ---------------------------------------------------------------------------
// 4. Trait de pinceau 2048² (moteur pur, 120 Hz)
// ---------------------------------------------------------------------------

fn run_brush(ctx: &Args) -> Result<Vec<Metric>, String> {
    if !should_run(ctx, "brush/") {
        return Ok(Vec::new());
    }
    const SIDE: u32 = 2048;
    const SIZE: f32 = 40.0;
    const SAMPLES: usize = 240;
    let base = TileGrid::new(SIDE, SIDE);
    let mut target = base.clone();
    let settings = BrushSettings {
        size: SIZE,
        hardness: 0.7,
        opacity: 1.0,
        flow: 0.8,
        spacing: 0.08,
        pressure_sensitivity: 0.6,
        smoothing: 0.2,
        tilt_sensitivity: 0.5,
        blend: BlendMode::Normal,
        erase: false,
    };
    let color = Rgba8::rgb(242, 230, 216);
    let mut stroke = PaintStroke::new(SIDE, SIDE, settings, color, None);
    let margin = SIDE as f32 * 0.1;
    let span = SIDE as f32 - 2.0 * margin;
    let sample_at = |index: usize| -> PointerSample {
        let t = index as f32 / (SAMPLES - 1) as f32;
        let angle = t * std::f32::consts::TAU;
        PointerSample {
            x: margin + span * (0.5 + 0.5 * angle.sin()),
            y: margin + span * (0.5 + 0.5 * (angle * 2.0).cos()),
            pressure: 0.5 + 0.5 * (t * std::f32::consts::PI).sin(),
            tilt_x: 0.0,
            tilt_y: 0.0,
        }
    };
    let first = sample_at(0);
    let mut dirty = stroke.begin(first, &base, &mut target);
    let mut durations = Vec::with_capacity(SAMPLES - 1);
    let started_all = Instant::now();
    for index in 1..SAMPLES {
        let sample = sample_at(index);
        let start = Instant::now();
        let rect = stroke.update(sample, &base, &mut target);
        let elapsed = start.elapsed().as_secs_f64() * 1_000.0;
        dirty = dirty.union(&rect);
        durations.push(elapsed);
    }
    dirty = dirty.union(&stroke.finish(&base, &mut target));
    let total = started_all.elapsed().as_secs_f64() * 1_000.0;
    if dirty.is_empty() {
        return Err("brush : rectangle sale vide".to_string());
    }
    if stroke.dabs() == 0 {
        return Err("brush : aucune touche tamponnée".to_string());
    }
    let changed = target.diff_bytes(&base);
    if changed == 0 {
        return Err("brush : aucun pixel modifié".to_string());
    }
    let stats = Stats::from_samples(&durations);
    Ok(vec![Metric::latency(
        "brush/stroke_update",
        "m9",
        "p95",
        stats,
        durations.len(),
        Some(BRUSH_BUDGET_MS),
        true,
        format!(
            "{SIDE}², diamètre {SIZE} px, {SAMPLES} échantillons ({} touches), dirty {}×{}, {changed} octets modifiés, total {total:.2} ms, p50 {:.3} ms",
            stroke.dabs(),
            dirty.width,
            dirty.height,
            stats.median
        ),
    )])
}

// ---------------------------------------------------------------------------
// 5. Export JPEG qualité 90, 12 MP
// ---------------------------------------------------------------------------

fn run_export(ctx: &Args) -> Result<Vec<Metric>, String> {
    if !should_run(ctx, "export/") {
        return Ok(Vec::new());
    }
    let setup_started = Instant::now();
    let grid = TileGrid::from_fn(WIDTH, HEIGHT, |x, y| {
        let [r, g, b, _] = synthetic_pixel(x, y);
        Rgba8::rgb(r, g, b)
    });
    let document = single_layer_doc(grid, WIDTH, HEIGHT, 1);
    let setup_ms = setup_started.elapsed().as_secs_f64() * 1_000.0;
    println!(
        "  [préparation export] document 1 calque 4000×3000 en {setup_ms:.1} ms (hors mesure)"
    );
    let options = encode_options(ImageFormat::Jpeg, JPEG_QUALITY, true);
    for _ in 0..ctx.warmup {
        let frame = pixelity_core::compose_document(&document);
        let _ = encode_image(WIDTH, HEIGHT, &frame.pixels, &options)
            .map_err(|error| format!("export (échauffement) : {error}"))?;
    }
    let mut total_samples = Vec::with_capacity(ctx.passes);
    let mut compose_samples = Vec::with_capacity(ctx.passes);
    let mut encode_samples = Vec::with_capacity(ctx.passes);
    let mut last_jpeg_len = 0usize;
    for pass in 0..ctx.passes {
        let started = Instant::now();
        let frame = pixelity_core::compose_document(&document);
        let compose_ms = started.elapsed().as_secs_f64() * 1_000.0;
        validate_core_frame(&frame, WIDTH, HEIGHT, &format!("export passe {}", pass + 1))?;
        let encode_started = Instant::now();
        let jpeg = encode_image(WIDTH, HEIGHT, &frame.pixels, &options)
            .map_err(|error| format!("export passe {} : {error}", pass + 1))?;
        let encode_ms = encode_started.elapsed().as_secs_f64() * 1_000.0;
        let total_ms = started.elapsed().as_secs_f64() * 1_000.0;
        if detect_format(&jpeg) != Some(ImageFormat::Jpeg) || jpeg.is_empty() {
            return Err(format!("export passe {} : JPEG invalide", pass + 1));
        }
        last_jpeg_len = jpeg.len();
        total_samples.push(total_ms);
        compose_samples.push(compose_ms);
        encode_samples.push(encode_ms);
    }
    let total_stats = Stats::from_samples(&total_samples);
    let compose_stats = Stats::from_samples(&compose_samples);
    let encode_stats = Stats::from_samples(&encode_samples);
    let mut metrics = vec![Metric::latency(
        "export/jpeg_12mp_q90",
        "m9",
        "median",
        total_stats,
        total_samples.len(),
        Some(EXPORT_BUDGET_MS),
        true,
        format!(
            "compose_document ({WIDTH}×{HEIGHT}, 1 calque) + encode_image JPEG q0.9 ; dernière passe composition {:.2} ms + encodage {:.2} ms, {} octets",
            compose_stats.median, encode_stats.median, last_jpeg_len
        ),
    )];
    if should_run(ctx, "export/compose_reference") {
        metrics.push(Metric::latency(
            "export/compose_reference",
            "m9",
            "median",
            compose_stats,
            compose_samples.len(),
            None,
            false,
            format!("composition séquentielle de référence {WIDTH}×{HEIGHT} (1 calque)"),
        ));
    }
    if should_run(ctx, "export/jpeg_encode_only") {
        metrics.push(Metric::latency(
            "export/jpeg_encode_only",
            "m9",
            "median",
            encode_stats,
            encode_samples.len(),
            None,
            false,
            format!(
                "encodage JPEG q0.9 seul {WIDTH}×{HEIGHT} ({} octets)",
                last_jpeg_len
            ),
        ));
    }
    Ok(metrics)
}

// ---------------------------------------------------------------------------
// 6. Mémoire document 24 MP / 8 calques (pic RSS mesuré par l'orchestrateur)
// ---------------------------------------------------------------------------

fn run_memory24() -> Result<Vec<Metric>, String> {
    let started = Instant::now();
    let mut content = ContentMap::new();
    let mut layers = Vec::with_capacity(8);
    let mut source_bytes = 0usize;
    let mut tile_count = 0usize;
    let colors = [
        Rgba8::rgb(200, 60, 40),
        Rgba8::rgb(40, 120, 200),
        Rgba8::rgb(220, 200, 60),
        Rgba8::rgb(80, 200, 120),
        Rgba8::rgb(160, 60, 180),
        Rgba8::rgb(30, 180, 190),
        Rgba8::rgb(210, 120, 130),
        Rgba8::rgb(90, 90, 210),
    ];
    for (index, color) in colors.iter().enumerate() {
        let grid = solid_grid(DOC24_WIDTH, DOC24_HEIGHT, *color);
        source_bytes += grid.byte_len();
        tile_count += grid.tile_count();
        let id = format!("layer-{index}");
        content.set_raster(id.as_str(), Arc::new(grid));
        let mut layer = Layer::new(id.as_str(), format!("Calque {index}"), LayerKind::Raster);
        layer.opacity = if index % 3 == 0 { 0.85 } else { 1.0 };
        layers.push(layer);
    }
    let setup_ms = started.elapsed().as_secs_f64() * 1_000.0;
    let document = DocModel::from_layers(DOC24_WIDTH, DOC24_HEIGHT, &layers, &content, 1);
    let mut renderer = CpuRenderer::new();
    let request = RenderRequest {
        viewport: Viewport::fit(DOC24_WIDTH, DOC24_HEIGHT, DISPLAY_WIDTH, DISPLAY_HEIGHT),
        dirty: Vec::new(),
    };
    let render_started = Instant::now();
    let frame = renderer
        .render_viewport(&document, &request)
        .map_err(|error| format!("memory24 : rendu ajusté : {error}"))?;
    let render_ms = render_started.elapsed().as_secs_f64() * 1_000.0;
    let opaque = validate_frame(
        &frame,
        DISPLAY_WIDTH,
        DISPLAY_HEIGHT,
        "memory24 frame ajustée",
    )?;
    let source_mib = source_bytes as f64 / (1024.0 * 1024.0);
    Ok(vec![Metric::value(
        "memory24/source_bytes",
        "m9",
        "MiB",
        "value",
        source_mib,
        None,
        false,
        format!(
            "8 calques pleins {DOC24_WIDTH}×{DOC24_HEIGHT} ({tile_count} tuiles, {source_mib:.1} MiB sources), setup {setup_ms:.1} ms, frame ajustée {DISPLAY_WIDTH}×{DISPLAY_HEIGHT} en {render_ms:.1} ms ({opaque} px opaques) ; pic RSS mesuré par tools/m9_bench.py"
        ),
    )])
}

// ---------------------------------------------------------------------------
// 7. Cold-ish : fixture JPEG + sonde en processus neuf
// ---------------------------------------------------------------------------

fn write_fixture(path: &str) -> Result<String, String> {
    let started = Instant::now();
    let rgba = synthetic_rgba();
    let jpeg = encode_image(
        WIDTH,
        HEIGHT,
        &rgba,
        &encode_options(ImageFormat::Jpeg, JPEG_QUALITY, true),
    )
    .map_err(|error| format!("fixture : encodage : {error}"))?;
    fs::write(path, &jpeg).map_err(|error| format!("fixture : écriture {path} : {error}"))?;
    Ok(format!(
        "{{\"fixture\": \"{}\", \"bytes\": {}, \"encode_ms\": {:.2}}}",
        escape_json(path),
        jpeg.len(),
        started.elapsed().as_secs_f64() * 1_000.0
    ))
}

fn cold_probe(path: &str) -> Result<String, String> {
    let started = Instant::now();
    let bytes = fs::read(path).map_err(|error| format!("cold probe : lecture {path} : {error}"))?;
    let read_ms = started.elapsed().as_secs_f64() * 1_000.0;
    let open_started = Instant::now();
    let decoded =
        decode_image(&bytes).map_err(|error| format!("cold probe : décodage : {error}"))?;
    validate_decoded(&decoded, WIDTH, HEIGHT, "cold probe")?;
    let grid = grid_from_pixels(&decoded.pixels, WIDTH, HEIGHT);
    let document = single_layer_doc(grid, WIDTH, HEIGHT, 1);
    let mut renderer = CpuRenderer::new();
    let request = RenderRequest {
        viewport: Viewport::fit(WIDTH, HEIGHT, DISPLAY_WIDTH, DISPLAY_HEIGHT),
        dirty: Vec::new(),
    };
    let frame = renderer
        .render_viewport(&document, &request)
        .map_err(|error| format!("cold probe : frame : {error}"))?;
    let open_ms = open_started.elapsed().as_secs_f64() * 1_000.0;
    let opaque = validate_frame(&frame, DISPLAY_WIDTH, DISPLAY_HEIGHT, "cold probe")?;
    let total_internal_ms = started.elapsed().as_secs_f64() * 1_000.0;
    Ok(format!(
        "{{\"internal_ms\": {total_internal_ms:.4}, \"read_ms\": {read_ms:.4}, \"open_ms\": {open_ms:.4}, \"jpeg_bytes\": {}, \"opaque_pixels\": {opaque}}}",
        bytes.len()
    ))
}

// ---------------------------------------------------------------------------
// 8. Opérations M8 restantes (effets catalogue, retouche, auto, réglages)
// ---------------------------------------------------------------------------

fn m8_source_grid(width: u32, height: u32) -> TileGrid {
    let cx = width as f32 * 0.5;
    let cy = height as f32 * 0.5;
    let rx = width as f32 * 0.35;
    let ry = height as f32 * 0.35;
    TileGrid::from_fn(width, height, |x, y| {
        let nx = (x as f32 - cx) / rx;
        let ny = (y as f32 - cy) / ry;
        if nx * nx + ny * ny <= 1.0 {
            let mut hash = x
                .wrapping_mul(374_761_393)
                .wrapping_add(y.wrapping_mul(668_265_263));
            hash ^= hash >> 13;
            hash = hash.wrapping_mul(1_274_126_177);
            hash ^= hash >> 16;
            let noise = (hash >> 24) & 0xFF;
            let checker = ((x / 32) ^ (y / 32)) & 1;
            let stripes = ((x + y) / 16) % 5;
            let r = (100 + (x * 140 / width.max(1)) + (noise % 12)).min(255) as u8;
            let g = (60 + (y * 150 / height.max(1)) + checker * 28 + (noise % 8)).min(255) as u8;
            let b = (20 + stripes * 24 + checker * 12).min(255) as u8;
            Rgba8::rgb(r, g, b)
        } else {
            Rgba8::rgb(36, 82, 140)
        }
    })
}

fn m8_stroke_samples(width: u32, height: u32) -> Vec<PointerSample> {
    let start_x = width as f32 * 0.20;
    let end_x = width as f32 * 0.70;
    let y = height as f32 * 0.50;
    let count = 251usize;
    (0..count)
        .map(|index| {
            let t = index as f32 / (count - 1) as f32;
            PointerSample {
                x: start_x + (end_x - start_x) * t,
                y,
                pressure: 1.0,
                tilt_x: 0.0,
                tilt_y: 0.0,
            }
        })
        .collect()
}

fn validate_effect_output(
    id: &str,
    grid: &TileGrid,
    source: &TileGrid,
    width: u32,
    height: u32,
) -> Result<String, String> {
    if grid.width() != width || grid.height() != height {
        return Err(format!(
            "dimensions {}×{} au lieu de {width}×{height}",
            grid.width(),
            grid.height()
        ));
    }
    if grid.is_empty() {
        return Err("grille de sortie vide".to_string());
    }
    let points = [
        (width as i32 / 4, height as i32 / 4),
        (width as i32 / 2, height as i32 / 2),
        (width as i32 / 2 + 100, height as i32 / 2 + 60),
        (width as i32 * 3 / 4, height as i32 * 3 / 4),
        (width as i32 / 8, height as i32 / 2),
    ];
    let mut opaque = 0usize;
    let mut changed = 0usize;
    for (x, y) in points {
        let pixel = grid.get(x, y);
        if pixel.a != 0 {
            opaque += 1;
        }
        if pixel != source.get(x, y) {
            changed += 1;
        }
    }
    if opaque == 0 {
        return Err("échantillons de sortie entièrement transparents".to_string());
    }
    Ok(format!(
        "{id} : {} tuiles ({:.1} MiB), {changed}/{} échantillons modifiés",
        grid.tile_count(),
        grid.byte_len() as f64 / (1024.0 * 1024.0),
        points.len()
    ))
}

fn retouch_settings(kind: RetouchKind, repair_mode: Option<&str>) -> RetouchSettings {
    let base = RetouchSettings::default();
    match kind {
        RetouchKind::Clone => RetouchSettings {
            kind,
            size: 50.0,
            hardness: 0.5,
            ..base
        },
        RetouchKind::Repair => RetouchSettings {
            kind,
            size: 48.0,
            repair_mode: repair_mode.unwrap_or("Réparation").to_string(),
            ..base
        },
        RetouchKind::Smudge => RetouchSettings {
            kind,
            size: 50.0,
            strength: 0.5,
            ..base
        },
        RetouchKind::Warp => RetouchSettings {
            kind,
            size: 150.0,
            strength: 0.5,
            warp_mode: "Pousser".to_string(),
            ..base
        },
        _ => RetouchSettings {
            kind,
            size: 50.0,
            hardness: 0.5,
            strength: 0.5,
            exposure: 0.5,
            ..base
        },
    }
}

struct StrokeOutput {
    target: TileGrid,
    dirty: Rect,
    dabs: u32,
    repair_skipped: bool,
}

fn validate_retouch_output(
    source: &TileGrid,
    width: u32,
    height: u32,
    output: &StrokeOutput,
) -> Result<String, String> {
    if output.repair_skipped {
        return Err("réparation ignorée (ROI > 16 MP)".to_string());
    }
    if output.dirty.is_empty() {
        return Err("rectangle sale vide".to_string());
    }
    if output.dabs == 0 {
        return Err("aucune touche tamponnée".to_string());
    }
    let x0 = output.dirty.x.max(0);
    let y0 = output.dirty.y.max(0);
    let x1 = output.dirty.right().min(width as i32);
    let y1 = output.dirty.bottom().min(height as i32);
    let mut changed = 0usize;
    let mut compared = 0usize;
    for y in y0..y1 {
        for x in x0..x1 {
            compared += 1;
            if output.target.get(x, y) != source.get(x, y) {
                changed += 1;
            }
        }
    }
    if changed == 0 {
        return Err("aucun pixel modifié dans le rectangle sale".to_string());
    }
    Ok(format!(
        "{} touches, sale={}×{}, {changed}/{compared} pixels modifiés, {} tuiles",
        output.dabs,
        output.dirty.width,
        output.dirty.height,
        output.target.tile_count()
    ))
}

fn validate_generated_grid(
    grid: &TileGrid,
    expected_width: u32,
    expected_height: u32,
) -> Result<String, String> {
    if grid.width() != expected_width || grid.height() != expected_height {
        return Err(format!(
            "dimensions {}×{} au lieu de {expected_width}×{expected_height}",
            grid.width(),
            grid.height()
        ));
    }
    if grid.is_empty() {
        return Err("grille de sortie vide".to_string());
    }
    let center = grid.get(expected_width as i32 / 2, expected_height as i32 / 2);
    if center.a == 0 {
        return Err("pixel central transparent".to_string());
    }
    Ok(format!(
        "{} tuiles ({:.1} MiB)",
        grid.tile_count(),
        grid.byte_len() as f64 / (1024.0 * 1024.0)
    ))
}

fn grid_to_linear(grid: &TileGrid) -> Vec<LinRgba> {
    let width = grid.width();
    let height = grid.height();
    let mut buffer = Vec::with_capacity((width as usize) * (height as usize));
    for y in 0..height {
        for x in 0..width {
            buffer.push(grid.get(x as i32, y as i32).to_linear_premultiplied());
        }
    }
    buffer
}

fn validate_linear_buffer(buffer: &[LinRgba], expected_len: usize) -> Result<(), String> {
    if buffer.len() != expected_len {
        return Err(format!(
            "tampon de {} pixels au lieu de {expected_len}",
            buffer.len()
        ));
    }
    let mut any = false;
    for index in [0usize, expected_len / 2, expected_len.saturating_sub(1)] {
        if let Some(pixel) = buffer.get(index) {
            if !pixel.r.is_finite()
                || !pixel.g.is_finite()
                || !pixel.b.is_finite()
                || !pixel.a.is_finite()
            {
                return Err(format!("pixel {index} non fini"));
            }
            if pixel.a > 0.0 {
                any = true;
            }
        }
    }
    if !any {
        return Err("tampon entièrement transparent".to_string());
    }
    Ok(())
}

fn measure_linear_adjustment(
    name: &str,
    ctx: &Args,
    op: &AdjustmentOp,
    base: &[LinRgba],
) -> Result<Metric, String> {
    for _ in 0..ctx.warmup {
        let mut buffer = base.to_vec();
        op.apply_buffer(&mut buffer, WIDTH, HEIGHT);
        validate_linear_buffer(&buffer, base.len())
            .map_err(|error| format!("{name} (échauffement) : {error}"))?;
    }
    let mut samples = Vec::with_capacity(ctx.passes);
    for pass in 0..ctx.passes {
        let mut buffer = base.to_vec();
        let started = Instant::now();
        op.apply_buffer(&mut buffer, WIDTH, HEIGHT);
        let elapsed = started.elapsed().as_secs_f64() * 1_000.0;
        validate_linear_buffer(&buffer, base.len())
            .map_err(|error| format!("{name} passe {} : {error}", pass + 1))?;
        samples.push(elapsed);
    }
    Ok(Metric::latency(
        name,
        "m8",
        "median",
        Stats::from_samples(&samples),
        samples.len(),
        Some(M8_BUDGET_MS),
        true,
        format!(
            "tampon linéaire prémultiplié {WIDTH}×{HEIGHT} ({} Mio), apply_buffer seul, copie du tampon hors mesure",
            std::mem::size_of_val(base) / (1024 * 1024)
        ),
    ))
}

fn run_m8(ctx: &Args) -> Result<Vec<Metric>, String> {
    if !should_run(ctx, "m8/") {
        return Ok(Vec::new());
    }
    let started = Instant::now();
    let source = m8_source_grid(WIDTH, HEIGHT);
    let samples = m8_stroke_samples(WIDTH, HEIGHT);
    println!(
        "  [préparation M8] mire 4000×3000 ({} tuiles, {:.1} MiB) en {:.1} ms (hors mesure)",
        source.tile_count(),
        source.byte_len() as f64 / (1024.0 * 1024.0),
        started.elapsed().as_secs_f64() * 1_000.0
    );
    let mut metrics = Vec::new();

    for &id in EFFECT_IDS {
        let name = format!("m8/effect/{id}");
        if !should_run(ctx, &name) {
            continue;
        }
        let metric = measure_case(
            &name,
            "m8",
            ctx,
            Some(M8_BUDGET_MS),
            true,
            "median",
            || {
                apply_effect_defaults(id, &source, WIDTH, HEIGHT)
                    .map_err(|error| format!("effet {id} : {error:?}"))
            },
            |grid| validate_effect_output(id, grid, &source, WIDTH, HEIGHT),
        )?;
        metrics.push(metric);
    }

    let retouch_cases: [(RetouchKind, &str, Option<&str>); 11] = [
        (RetouchKind::Clone, "clone", None),
        (RetouchKind::Repair, "repair", Some("Réparation")),
        (RetouchKind::Repair, "repair_object", Some("Objet")),
        (RetouchKind::Repair, "repair_heal", Some("Correcteur")),
        (RetouchKind::Smudge, "smudge", None),
        (RetouchKind::Warp, "warp", None),
        (RetouchKind::Dodge, "dodge", None),
        (RetouchKind::Burn, "burn", None),
        (RetouchKind::Sharpen, "sharpen", None),
        (RetouchKind::Soften, "soften", None),
        (RetouchKind::Saturate, "saturate", None),
    ];
    for (kind, label, repair_mode) in retouch_cases {
        let name = format!("m8/retouch/{label}");
        if !should_run(ctx, &name) {
            continue;
        }
        let settings = retouch_settings(kind, repair_mode);
        let metric = measure_case(
            &name,
            "m8",
            ctx,
            Some(M8_BUDGET_MS),
            true,
            "median",
            || {
                let mut target = source.clone();
                let mut stroke =
                    RetouchStroke::new(WIDTH, HEIGHT, settings.clone(), Rgba8::WHITE, None);
                let mut dirty = stroke.begin(samples[0], &source, &mut target);
                for sample in &samples[1..] {
                    dirty = dirty.union(&stroke.update(*sample, &source, &mut target));
                }
                dirty = dirty.union(&stroke.finish(&source, &mut target));
                Ok(StrokeOutput {
                    target,
                    dirty,
                    dabs: stroke.dabs(),
                    repair_skipped: stroke.repair_skipped(),
                })
            },
            |output| validate_retouch_output(&source, WIDTH, HEIGHT, output),
        )?;
        metrics.push(metric);
    }

    if should_run(ctx, "m8/auto/analyze_auto_enhance") {
        metrics.push(measure_case(
            "m8/auto/analyze_auto_enhance",
            "m8",
            ctx,
            Some(M8_BUDGET_MS),
            true,
            "median",
            || Ok(analyze_auto_enhance(&source, WIDTH, HEIGHT)),
            |suggestion| {
                if suggestion.sample_count == 0 {
                    return Err("aucun échantillon analysé".to_string());
                }
                for value in [
                    suggestion.exposure as f64,
                    suggestion.contrast as f64,
                    suggestion.saturation as f64,
                    suggestion.vibrance as f64,
                    suggestion.temperature as f64,
                    suggestion.tint as f64,
                    suggestion.black_point as f64,
                    suggestion.white_point as f64,
                ] {
                    if !value.is_finite() {
                        return Err("suggestion non finie".to_string());
                    }
                }
                Ok(format!(
                    "{} échantillons, exposition {:.2} EV, contraste {:.2}, luminance moyenne {:.3}",
                    suggestion.sample_count,
                    suggestion.exposure,
                    suggestion.contrast,
                    suggestion.mean_luminance
                ))
            },
        )?);
    }

    if should_run(ctx, "m8/auto/detect_straighten_angle") {
        metrics.push(measure_case(
            "m8/auto/detect_straighten_angle",
            "m8",
            ctx,
            Some(M8_BUDGET_MS),
            true,
            "median",
            || Ok(detect_straighten_angle(&source, WIDTH, HEIGHT)),
            |angle| {
                if !angle.is_finite() || !(-45.0..=45.0).contains(angle) {
                    return Err(format!("angle invalide : {angle}"));
                }
                Ok(format!("angle détecté {angle:.3}°"))
            },
        )?);
    }

    if should_run(ctx, "m8/auto/auto_crop_bounds") {
        metrics.push(measure_case(
            "m8/auto/auto_crop_bounds",
            "m8",
            ctx,
            Some(M8_BUDGET_MS),
            true,
            "median",
            || Ok(auto_crop_bounds(&source, WIDTH, HEIGHT)),
            |rect| {
                if rect.is_empty() {
                    return Err("bornes de recadrage vides".to_string());
                }
                Ok(format!(
                    "bounds x={} y={} {}×{}",
                    rect.x, rect.y, rect.width, rect.height
                ))
            },
        )?);
    }

    if should_run(ctx, "m8/auto/plan_auto_crop") {
        metrics.push(measure_case(
            "m8/auto/plan_auto_crop",
            "m8",
            ctx,
            Some(M8_BUDGET_MS),
            true,
            "median",
            || {
                Ok(plan_auto_crop(
                    &source,
                    WIDTH,
                    HEIGHT,
                    AutoCropOptions::default(),
                ))
            },
            |plan| {
                if plan.rect.is_empty() {
                    return Err("plan de recadrage vide".to_string());
                }
                Ok(format!(
                    "angle {:.2}°, rect x={} y={} {}×{}",
                    plan.angle_degrees, plan.rect.x, plan.rect.y, plan.rect.width, plan.rect.height
                ))
            },
        )?);
    }

    if should_run(ctx, "m8/auto/background_mask") {
        metrics.push(measure_case(
            "m8/auto/background_mask",
            "m8",
            ctx,
            Some(M8_BUDGET_MS),
            true,
            "median",
            || Ok(background_mask(&source, WIDTH, HEIGHT, 0.1)),
            |grid| validate_generated_grid(grid, WIDTH, HEIGHT),
        )?);
    }

    if should_run(ctx, "m8/auto/denoise_grid") {
        metrics.push(measure_case(
            "m8/auto/denoise_grid",
            "m8",
            ctx,
            Some(M8_BUDGET_MS),
            true,
            "median",
            || Ok(denoise_grid(&source, WIDTH, HEIGHT, 0.5)),
            |grid| validate_generated_grid(grid, WIDTH, HEIGHT),
        )?);
    }

    if should_run(ctx, "m8/auto/deband_grid") {
        metrics.push(measure_case(
            "m8/auto/deband_grid",
            "m8",
            ctx,
            Some(M8_BUDGET_MS),
            true,
            "median",
            || Ok(deband_grid(&source, WIDTH, HEIGHT, 0.5)),
            |grid| validate_generated_grid(grid, WIDTH, HEIGHT),
        )?);
    }

    if should_run(ctx, "m8/auto/super_resolution_x2") {
        metrics.push(measure_case(
            "m8/auto/super_resolution_x2",
            "m8",
            ctx,
            Some(M8_BUDGET_MS),
            true,
            "median",
            || {
                super_resolution_grid_default(&source, WIDTH, HEIGHT)
                    .map_err(|error| format!("super-résolution : {error:?}"))
            },
            |grid| {
                validate_generated_grid(grid, WIDTH * 2, HEIGHT * 2).map(|details| {
                    format!("Lanczos-3 ×2 (débruitage actif) → 8000×6000, {details}")
                })
            },
        )?);
    }

    let need_denoise = should_run(ctx, "m8/adjust/denoise_quality");
    let need_deband = should_run(ctx, "m8/adjust/deband");
    let need_super_spatial = should_run(ctx, "m8/adjust/super_resolution_spatial");
    if need_denoise || need_deband || need_super_spatial {
        let base_linear = grid_to_linear(&source);
        if need_denoise {
            let info_denoise = AdjustmentInfo::new("denoise", "Débruitage", "Détail", "Bench M9");
            let mut controls = ControlStore::new();
            controls.set_choice("adj:denoise", "engine", "Qualité");
            let op = AdjustmentOp::resolve(&info_denoise, "adj:denoise", &controls);
            metrics.push(measure_linear_adjustment(
                "m8/adjust/denoise_quality",
                ctx,
                &op,
                &base_linear,
            )?);
        }
        if need_deband {
            let info_deband = AdjustmentInfo::new("deband", "Débanding", "Détail", "Bench M9");
            let controls = ControlStore::new();
            let op = AdjustmentOp::resolve(&info_deband, "adj:deband", &controls);
            metrics.push(measure_linear_adjustment(
                "m8/adjust/deband",
                ctx,
                &op,
                &base_linear,
            )?);
        }
        if need_super_spatial {
            let info_super = AdjustmentInfo::new(
                "superResolution",
                "Super résolution",
                "Automatique",
                "Bench M9",
            );
            let mut controls = ControlStore::new();
            controls.set_choice("adj:superResolution", "factor", "×2");
            let op = AdjustmentOp::resolve(&info_super, "adj:superResolution", &controls);
            metrics.push(measure_linear_adjustment(
                "m8/adjust/super_resolution_spatial",
                ctx,
                &op,
                &base_linear,
            )?);
        }
    }
    Ok(metrics)
}

fn run_campaign(ctx: &Args) -> Result<Vec<Metric>, String> {
    if ctx
        .only
        .as_deref()
        .is_some_and(|filter| filter.contains("memory24"))
    {
        return run_memory24();
    }
    let mut metrics = Vec::new();
    metrics.extend(run_opening(ctx)?);
    metrics.extend(run_panzoom_composition(ctx)?);
    metrics.extend(run_preview_adjustment(ctx)?);
    metrics.extend(run_brush(ctx)?);
    metrics.extend(run_export(ctx)?);
    metrics.extend(run_m8(ctx)?);
    if metrics.is_empty() {
        return Err(format!(
            "aucun scénario ne correspond au filtre {:?}",
            ctx.only.as_deref().unwrap_or("")
        ));
    }
    Ok(metrics)
}

// ---------------------------------------------------------------------------
// Sortie humaine et JSON
// ---------------------------------------------------------------------------

fn escape_json(value: &str) -> String {
    let mut escaped = String::with_capacity(value.len());
    for character in value.chars() {
        match character {
            '"' => escaped.push_str("\\\""),
            '\\' => escaped.push_str("\\\\"),
            '\n' => escaped.push_str("\\n"),
            '\r' => escaped.push_str("\\r"),
            '\t' => escaped.push_str("\\t"),
            character if character.is_control() => {
                escaped.push_str(&format!("\\u{:04x}", character as u32))
            }
            character => escaped.push(character),
        }
    }
    escaped
}

fn json_number(value: f64) -> String {
    if value.is_finite() {
        format!("{value:.4}")
    } else {
        "null".to_string()
    }
}

fn metrics_json(metrics: &[Metric]) -> String {
    let mut output = String::new();
    output.push_str("{\n");
    output.push_str("  \"tool\": \"m9_bench\",\n");
    output.push_str("  \"schema\": 1,\n");
    output.push_str("  \"scenarios\": [\n");
    for (index, metric) in metrics.iter().enumerate() {
        output.push_str("    {\n");
        output.push_str(&format!(
            "      \"name\": \"{}\",\n",
            escape_json(&metric.name)
        ));
        output.push_str(&format!("      \"scope\": \"{}\",\n", metric.scope));
        output.push_str(&format!("      \"unit\": \"{}\",\n", metric.unit));
        output.push_str(&format!("      \"stat\": \"{}\",\n", metric.stat));
        output.push_str(&format!(
            "      \"value\": {},\n",
            json_number(metric.value)
        ));
        match metric.budget {
            Some(budget) => {
                output.push_str(&format!("      \"budget\": {},\n", json_number(budget)))
            }
            None => output.push_str("      \"budget\": null,\n"),
        }
        output.push_str(&format!("      \"enforced\": {},\n", metric.enforced));
        output.push_str(&format!("      \"samples\": {},\n", metric.samples));
        output.push_str(&format!("      \"min\": {},\n", json_number(metric.min)));
        output.push_str(&format!(
            "      \"median\": {},\n",
            json_number(metric.median)
        ));
        output.push_str(&format!("      \"p95\": {},\n", json_number(metric.p95)));
        output.push_str(&format!("      \"max\": {},\n", json_number(metric.max)));
        output.push_str(&format!(
            "      \"details\": \"{}\",\n",
            escape_json(&metric.details)
        ));
        output.push_str(&format!("      \"ok\": {}\n", metric.ok()));
        if index + 1 < metrics.len() {
            output.push_str("    },\n");
        } else {
            output.push_str("    }\n");
        }
    }
    output.push_str("  ]\n}\n");
    output
}

fn print_summary(metrics: &[Metric]) {
    println!(
        "{:<40} {:>10} {:>8} {:>10} {:>9}  statut",
        "scénario", "valeur", "unité", "budget", "marge"
    );
    for metric in metrics {
        let budget = metric
            .budget
            .map(|budget| format!("{budget:.3}"))
            .unwrap_or_else(|| "-".to_string());
        let margin = metric
            .budget
            .map(|budget| format!("{:.1}%", margin_percent(budget, metric.value)))
            .unwrap_or_else(|| "-".to_string());
        let status = match metric.budget {
            Some(_) if metric.ok() => "OK",
            Some(_) => "DÉPASSEMENT",
            None => "info",
        };
        println!(
            "{:<40} {:>10.3} {:>8} {:>10} {:>9}  {}",
            metric.name, metric.value, metric.unit, budget, margin, status
        );
        println!("    {}", metric.details);
    }
}

fn main() -> ExitCode {
    let args = match Args::parse() {
        Ok(args) => args,
        Err(message) => {
            eprintln!("m9_bench : {message}");
            return ExitCode::from(2);
        }
    };
    if args.help {
        println!("{}", Args::usage());
        return ExitCode::SUCCESS;
    }
    if let Some(path) = &args.write_fixture {
        match write_fixture(path) {
            Ok(json) => {
                println!("{json}");
                return ExitCode::SUCCESS;
            }
            Err(message) => {
                eprintln!("m9_bench : {message}");
                return ExitCode::FAILURE;
            }
        }
    }
    if let Some(path) = &args.cold_probe {
        match cold_probe(path) {
            Ok(json) => {
                println!("{json}");
                return ExitCode::SUCCESS;
            }
            Err(message) => {
                eprintln!("m9_bench : {message}");
                return ExitCode::FAILURE;
            }
        }
    }
    let metrics = match run_campaign(&args) {
        Ok(metrics) => metrics,
        Err(message) => {
            eprintln!("m9_bench : {message}");
            return ExitCode::FAILURE;
        }
    };
    print_summary(&metrics);
    if let Some(path) = &args.json {
        if let Err(error) = fs::write(path, metrics_json(&metrics)) {
            eprintln!("m9_bench : écriture JSON {path} : {error}");
            return ExitCode::FAILURE;
        }
    }
    ExitCode::SUCCESS
}
