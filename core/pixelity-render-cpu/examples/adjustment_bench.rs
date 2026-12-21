//! Mesure du coût des réglages M5 : tick de slider en preview écran et
//! application pleine résolution 12 MP.
//!
//! ```sh
//! cargo run -p pixelity-render-cpu --release --example adjustment_bench
//! cargo run -p pixelity-render-cpu --release --example adjustment_bench -- --iterations 40 --passes 5
//! cargo run -p pixelity-render-cpu --release --example adjustment_bench -- --preview-budget-ms 33.333 --full-budget-ms 300
//! ```
//!
//! Scénario preview : document **4000 × 3000** (12 MP) avec un calque raster
//! synthétique plein et deux calques de réglage actifs (`exposure` et
//! `curves`). Le viewport de preview est une fenêtre **1600 × 900** à l'échelle
//! 1:1 centrée dans le document (28 tuiles 256² visibles), comme l'écran d'une
//! tablette en paysage. Chaque tick de slider change les valeurs des contrôles,
//! incrémente la révision du document (comme `SessionState::touch`) et marque
//! tout le canevas sale, ce qui invalide le cache de tuiles ; on reconstruit
//! ensuite le `DocModel` et on appelle `CpuRenderer::render_viewport`. La durée
//! mesurée couvre cette reconstruction du modèle et le rendu de viewport.
//!
//! Scénario pleine résolution : le même document 4000 × 3000 est composé par
//! `CpuRenderer::render_document`, cache vidé par `reset` avant chaque passe.
//!
//! Options : `--preview-budget-ms` (défaut 33.333, soit 30 fps),
//! `--full-budget-ms` (défaut 300), `--iterations N` (défaut 20),
//! `--passes N` (défaut 3), `--help`. Sort en code 1 si une médiane dépasse
//! son budget ou si une frame est vide / non modifiée par les réglages.

use std::process::ExitCode;
use std::sync::Arc;
use std::time::Instant;

use pixelity_app::ports::{RenderRequest, Renderer};
use pixelity_core::{
    AdjustmentInfo, AdjustmentOp, Affine, ColorProfile, ContentMap, ControlStore, DocModel, Layer,
    LayerKind, Rect, Rgba8, TileGrid, Viewport,
};
use pixelity_render_cpu::CpuRenderer;

const DOC_WIDTH: u32 = 4000;
const DOC_HEIGHT: u32 = 3000;
const PREVIEW_WIDTH: u32 = 1600;
const PREVIEW_HEIGHT: u32 = 900;
const DEFAULT_ITERATIONS: usize = 20;
const DEFAULT_PASSES: usize = 3;
const FULL_EXPOSURE: f64 = 0.75;
const FULL_CURVES: f64 = 0.5;

struct Args {
    preview_budget_ms: f64,
    full_budget_ms: f64,
    iterations: usize,
    passes: usize,
    help: bool,
}

impl Default for Args {
    fn default() -> Self {
        Self {
            preview_budget_ms: 1000.0 / 30.0,
            full_budget_ms: 300.0,
            iterations: DEFAULT_ITERATIONS,
            passes: DEFAULT_PASSES,
            help: false,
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
                "--preview-budget-ms" | "--full-budget-ms" | "--iterations" | "--passes" => {
                    let value = iter
                        .next()
                        .ok_or_else(|| format!("{argument} attend une valeur"))?;
                    match argument.as_str() {
                        "--preview-budget-ms" => args.preview_budget_ms = parse_budget(&value)?,
                        "--full-budget-ms" => args.full_budget_ms = parse_budget(&value)?,
                        "--iterations" => args.iterations = parse_count(&argument, &value)?,
                        "--passes" => args.passes = parse_count(&argument, &value)?,
                        _ => unreachable!(),
                    }
                }
                other => {
                    return Err(format!("argument inconnu : {other:?} (essayer --help)"));
                }
            }
        }
        Ok(args)
    }

    fn usage() -> &'static str {
        "adjustment_bench — réglages M5 : preview 30 fps et pleine résolution 12 MP

Usage : adjustment_bench [OPTIONS]

Options :
  --preview-budget-ms MS   budget médian d'un tick de slider (défaut 33.333)
  --full-budget-ms MS      budget médian pleine résolution (défaut 300)
  --iterations N           ticks mesurés après 1 warmup (défaut 20)
  --passes N               passes pleine résolution (défaut 3)
  --help, -h               affiche cette aide"
    }
}

fn parse_budget(value: &str) -> Result<f64, String> {
    let parsed = value
        .parse::<f64>()
        .map_err(|_| format!("budget invalide : {value:?}"))?;
    if !parsed.is_finite() || parsed <= 0.0 {
        return Err("le budget doit être un nombre positif".to_string());
    }
    Ok(parsed)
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

fn margin_percent(budget: f64, value: f64) -> f64 {
    (budget - value) / budget * 100.0
}

fn main() -> ExitCode {
    let args = match Args::parse() {
        Ok(args) => args,
        Err(message) => {
            eprintln!("adjustment_bench : {message}");
            return ExitCode::from(2);
        }
    };
    if args.help {
        println!("{}", Args::usage());
        return ExitCode::SUCCESS;
    }

    let info_exposure = AdjustmentInfo::new("exposure", "Exposition", "Lumière", "Bench M5");
    let info_curves = AdjustmentInfo::new("curves", "Courbes", "Lumière et couleur", "Bench M5");
    let content = build_content();
    let baseline_doc = DocModel::from_layers_with_render(
        DOC_WIDTH,
        DOC_HEIGHT,
        DOC_WIDTH,
        DOC_HEIGHT,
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

    // --- Validation : la frame de référence n'est pas vide. ----------------
    let mut baseline_renderer = CpuRenderer::new();
    let baseline_frame = match baseline_renderer.render_viewport(&baseline_doc, &request) {
        Ok(frame) => frame,
        Err(error) => {
            eprintln!("adjustment_bench : rendu de référence impossible : {error}");
            return ExitCode::FAILURE;
        }
    };
    let expected_preview_bytes = PREVIEW_WIDTH as usize * PREVIEW_HEIGHT as usize * 4;
    if baseline_frame.pixels.len() != expected_preview_bytes {
        eprintln!(
            "adjustment_bench : frame de preview de {} octets au lieu de {expected_preview_bytes}",
            baseline_frame.pixels.len()
        );
        return ExitCode::FAILURE;
    }
    if count_opaque_pixels(&baseline_frame.pixels) == 0 {
        eprintln!("adjustment_bench : frame de référence vide");
        return ExitCode::FAILURE;
    }

    // --- Scénario 1 : tick de slider en preview écran (1600 × 900). --------
    println!(
        "Pixelity — réglages M5 : preview slider {PREVIEW_WIDTH}×{PREVIEW_HEIGHT} dans un document {DOC_WIDTH}×{DOC_HEIGHT}"
    );
    println!(
        "  calques : raster synthétique + exposition + courbes ; {} ticks mesurés (1 warmup), cache invalidé par révision à chaque tick",
        args.iterations
    );
    let mut renderer = CpuRenderer::new();
    let full_dirty = vec![Rect::from_size(DOC_WIDTH, DOC_HEIGHT)];
    let mut samples = Vec::with_capacity(args.iterations);
    let mut min_changes = usize::MAX;
    let mut max_changes = 0usize;
    let mut revision = 2u64;

    // Un warmup hors mesure pour amortir l'allocation et le premier accès.
    if let Err(message) = preview_tick(
        &mut renderer,
        &content,
        &info_exposure,
        &info_curves,
        &viewport,
        &full_dirty,
        -1,
        revision,
        &baseline_frame.pixels,
    ) {
        eprintln!("adjustment_bench : warmup preview : {message}");
        return ExitCode::FAILURE;
    }
    revision += 1;

    for tick in 0..args.iterations {
        let current_revision = revision;
        revision += 1;
        match preview_tick(
            &mut renderer,
            &content,
            &info_exposure,
            &info_curves,
            &viewport,
            &full_dirty,
            tick as i64,
            current_revision,
            &baseline_frame.pixels,
        ) {
            Ok((elapsed, changed)) => {
                min_changes = min_changes.min(changed);
                max_changes = max_changes.max(changed);
                samples.push(elapsed);
            }
            Err(message) => {
                eprintln!("adjustment_bench : tick preview {tick} : {message}");
                return ExitCode::FAILURE;
            }
        }
    }

    if min_changes == 0 {
        eprintln!(
            "adjustment_bench : au moins une frame est identique à la référence sans réglages"
        );
        return ExitCode::FAILURE;
    }

    let preview_stats = Stats::from_samples(&samples);
    println!(
        "  pixels modifiés par les réglages : {} à {} sur {}",
        min_changes,
        max_changes,
        baseline_frame.pixels.len() / 4
    );
    println!(
        "  preview : min {:.2} ms | médiane {:.2} ms | p95 {:.2} ms | max {:.2} ms | budget {:.3} ms (marge médiane {:.0} %)",
        preview_stats.min,
        preview_stats.median,
        preview_stats.p95,
        preview_stats.max,
        args.preview_budget_ms,
        margin_percent(args.preview_budget_ms, preview_stats.median)
    );

    // --- Scénario 2 : application pleine résolution 12 MP. ----------------
    println!();
    println!(
        "Pixelity — réglage pleine résolution {DOC_WIDTH}×{DOC_HEIGHT} ({} passes, cache réinitialisé entre chaque)",
        args.passes
    );
    let full_doc = build_adjusted_doc(
        &content,
        &info_exposure,
        &info_curves,
        FULL_EXPOSURE,
        FULL_CURVES,
        10_000,
    );
    let mut full_baseline_renderer = CpuRenderer::new();
    let full_baseline = match full_baseline_renderer.render_document(&baseline_doc) {
        Ok(frame) => frame,
        Err(error) => {
            eprintln!("adjustment_bench : référence pleine résolution impossible : {error}");
            return ExitCode::FAILURE;
        }
    };
    let expected_full_bytes = DOC_WIDTH as usize * DOC_HEIGHT as usize * 4;
    if full_baseline.pixels.len() != expected_full_bytes {
        eprintln!("adjustment_bench : frame pleine résolution de taille inattendue");
        return ExitCode::FAILURE;
    }
    let mut full_renderer = CpuRenderer::new();
    let mut full_samples = Vec::with_capacity(args.passes);
    for pass in 0..args.passes {
        full_renderer.reset(full_doc.revision);
        let started = Instant::now();
        let frame = match full_renderer.render_document(&full_doc) {
            Ok(frame) => frame,
            Err(error) => {
                eprintln!("adjustment_bench : rendu pleine résolution impossible : {error}");
                return ExitCode::FAILURE;
            }
        };
        let elapsed = started.elapsed().as_secs_f64() * 1_000.0;
        if frame.pixels.len() != expected_full_bytes {
            eprintln!(
                "adjustment_bench : frame pleine résolution de {} octets au lieu de {expected_full_bytes}",
                frame.pixels.len()
            );
            return ExitCode::FAILURE;
        }
        if count_opaque_pixels(&frame.pixels) == 0 {
            eprintln!("adjustment_bench : frame pleine résolution vide");
            return ExitCode::FAILURE;
        }
        let changed = count_changed_pixels(&frame.pixels, &full_baseline.pixels);
        if changed == 0 {
            eprintln!(
                "adjustment_bench : les réglages ne modifient aucun pixel en pleine résolution"
            );
            return ExitCode::FAILURE;
        }
        println!(
            "  passe {:>2} : {:>8.2} ms ({} pixels modifiés)",
            pass + 1,
            elapsed,
            changed
        );
        full_samples.push(elapsed);
    }
    let full_stats = Stats::from_samples(&full_samples);
    println!(
        "  pleine résolution : min {:.2} ms | médiane {:.2} ms | p95 {:.2} ms | max {:.2} ms | budget {:.1} ms (marge médiane {:.0} %)",
        full_stats.min,
        full_stats.median,
        full_stats.p95,
        full_stats.max,
        args.full_budget_ms,
        margin_percent(args.full_budget_ms, full_stats.median)
    );

    let preview_ok = preview_stats.median <= args.preview_budget_ms;
    let full_ok = full_stats.median <= args.full_budget_ms;
    if !preview_ok || !full_ok {
        if !preview_ok {
            eprintln!(
                "adjustment_bench : budget preview dépassé (médiane {:.2} ms > {:.3} ms)",
                preview_stats.median, args.preview_budget_ms
            );
        }
        if !full_ok {
            eprintln!(
                "adjustment_bench : budget pleine résolution dépassé (médiane {:.2} ms > {:.1} ms)",
                full_stats.median, args.full_budget_ms
            );
        }
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}

fn preview_viewport() -> Viewport {
    let x = f64::from((DOC_WIDTH - PREVIEW_WIDTH) / 2);
    let y = f64::from((DOC_HEIGHT - PREVIEW_HEIGHT) / 2);
    Viewport {
        x,
        y,
        width: f64::from(PREVIEW_WIDTH),
        height: f64::from(PREVIEW_HEIGHT),
        out_width: PREVIEW_WIDTH,
        out_height: PREVIEW_HEIGHT,
    }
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
    let layers = vec![
        Layer::new("adj:exposure", "Exposition", LayerKind::Adjustment),
        Layer::new("adj:curves", "Courbes", LayerKind::Adjustment),
        Layer::new("raster", "Image", LayerKind::Raster),
    ];
    DocModel::from_layers_with_render(
        DOC_WIDTH,
        DOC_HEIGHT,
        DOC_WIDTH,
        DOC_HEIGHT,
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

/// Exécute un tick de slider : construit le modèle avec une nouvelle révision
/// puis rend le viewport. Retourne la durée du tick (reconstruction du modèle
/// comprise, hors vérification des pixels) et le nombre de pixels différents de
/// la référence sans réglages.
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

fn count_changed_pixels(frame: &[u8], reference: &[u8]) -> usize {
    frame
        .chunks_exact(4)
        .zip(reference.chunks_exact(4))
        .filter(|(left, right)| left != right)
        .count()
}

fn count_opaque_pixels(frame: &[u8]) -> usize {
    frame.chunks_exact(4).filter(|pixel| pixel[3] != 0).count()
}

fn build_content() -> ContentMap {
    let mut content = ContentMap::new();
    let grid = TileGrid::from_fn(DOC_WIDTH, DOC_HEIGHT, |x, y| {
        let r = (50 + (x * 160 / DOC_WIDTH)) as u8;
        let g = (60 + (y * 150 / DOC_HEIGHT)) as u8;
        let checker = ((x / 8 + y / 8) % 2) * 70;
        let stripe = ((x + y) % 64) / 2;
        let b = (70 + checker + stripe) as u8;
        Rgba8::rgb(r, g, b)
    });
    content.set_raster("raster", Arc::new(grid));
    content
}
