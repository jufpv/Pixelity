//! Mesure des budgets M8 sur une mire 12 MP (4000 × 3000) :
//! effets lourds, traits de retouche et actions automatiques classiques.
//!
//! ```sh
//! cargo run -p imagin-core --release --example m8_bench
//! cargo run -p imagin-core --release --example m8_bench -- --passes 5
//! cargo run -p imagin-core --release --example m8_bench -- --only gaussian
//! ```
//!
//! La mire synthétique est générée hors mesure : fond uni (36, 82, 140) autour
//! d'une ellipse centrale texturée (dégradé, damier et hachage déterministe),
//! entièrement opaque. Chaque algorithme public de `imagin_core` est optimisé
//! par le profil `--release`, avec `--warmup` échauffements ignorés puis
//! `--passes` passes chronométrées ; le budget `--budget-ms` (défaut 2000 ms)
//! s'applique à la médiane.
//!
//! Options : `--width W`, `--height H`, `--passes N`, `--warmup N`,
//! `--budget-ms MS`, `--factor F` (agrandissement, défaut 2), `--only FILTRE`,
//! `--help`. Sort en code 1 si une médiane dépasse le budget ou si une
//! vérification échoue ; code 2 pour des arguments invalides.
//!
//! Limite : mesure sur la machine hôte (CPU, release), pas sur tablette
//! Android réelle ni à travers le pont FFI/Flutter.

use std::io::Write;
use std::process::ExitCode;
use std::time::Instant;

use imagin_core::auto_retouch::{
    background_mask, deband_grid, denoise_grid, upscale_grid, UpscaleMode,
};
use imagin_core::effects::apply_effect_defaults;
use imagin_core::paint::PointerSample;
use imagin_core::retouch::{RetouchKind, RetouchSettings, RetouchStroke};
use imagin_core::{Rgba8, TileGrid};

const DEFAULT_WIDTH: u32 = 4000;
const DEFAULT_HEIGHT: u32 = 3000;
const DEFAULT_PASSES: usize = 3;
const DEFAULT_WARMUP: usize = 1;
const DEFAULT_BUDGET_MS: f64 = 2000.0;
const DEFAULT_FACTOR: u32 = 2;

struct Args {
    width: u32,
    height: u32,
    passes: usize,
    warmup: usize,
    budget_ms: f64,
    factor: u32,
    only: Option<String>,
    help: bool,
}

impl Default for Args {
    fn default() -> Self {
        Self {
            width: DEFAULT_WIDTH,
            height: DEFAULT_HEIGHT,
            passes: DEFAULT_PASSES,
            warmup: DEFAULT_WARMUP,
            budget_ms: DEFAULT_BUDGET_MS,
            factor: DEFAULT_FACTOR,
            only: None,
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
                "--width" | "--height" | "--passes" | "--warmup" | "--budget-ms" | "--factor"
                | "--only" => {
                    let value = iter
                        .next()
                        .ok_or_else(|| format!("{argument} attend une valeur"))?;
                    match argument.as_str() {
                        "--width" => args.width = parse_dimension(&argument, &value)?,
                        "--height" => args.height = parse_dimension(&argument, &value)?,
                        "--passes" => args.passes = parse_count(&argument, &value)?,
                        "--warmup" => args.warmup = parse_nonzero_or_zero(&argument, &value)?,
                        "--budget-ms" => args.budget_ms = parse_budget(&argument, &value)?,
                        "--factor" => args.factor = parse_dimension(&argument, &value)?,
                        "--only" => args.only = Some(value),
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
        "m8_bench — performances M8 : effets, retouche et actions automatiques 12 MP

Usage : m8_bench [OPTIONS]

Options :
  --width W          largeur de la mire (défaut 4000)
  --height H         hauteur de la mire (défaut 3000)
  --passes N         passes mesurées par cas (défaut 3)
  --warmup N         échauffements ignorés par cas (défaut 1)
  --budget-ms MS     budget médian par algorithme (défaut 2000)
  --factor F         facteur d'agrandissement (défaut 2)
  --only FILTRE      n'exécute que les cas dont le nom contient FILTRE
  --help, -h         affiche cette aide"
    }
}

fn parse_dimension(option: &str, value: &str) -> Result<u32, String> {
    let parsed = value
        .parse::<u32>()
        .map_err(|_| format!("{option} : entier invalide {value:?}"))?;
    if parsed == 0 {
        return Err(format!("{option} doit être supérieur à zéro"));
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

fn parse_nonzero_or_zero(option: &str, value: &str) -> Result<usize, String> {
    value
        .parse::<usize>()
        .map_err(|_| format!("{option} : entier invalide {value:?}"))
}

fn parse_budget(option: &str, value: &str) -> Result<f64, String> {
    let parsed = value
        .parse::<f64>()
        .map_err(|_| format!("{option} : budget invalide {value:?}"))?;
    if !parsed.is_finite() || parsed <= 0.0 {
        return Err(format!("{option} doit être un nombre positif"));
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

struct CaseResult {
    name: String,
    stats: Stats,
    budget_ms: f64,
    details: String,
}

fn measure_case<T>(
    name: &str,
    args: &Args,
    mut run: impl FnMut() -> Result<T, String>,
    mut validate: impl FnMut(&T) -> Result<String, String>,
) -> Result<CaseResult, String> {
    for _ in 0..args.warmup {
        let value = run().map_err(|error| format!("{name} (échauffement) : {error}"))?;
        validate(&value).map_err(|error| format!("{name} (échauffement) : {error}"))?;
        drop(value);
    }
    let mut samples = Vec::with_capacity(args.passes);
    let mut details = String::new();
    for _ in 0..args.passes {
        let start = Instant::now();
        let value = run().map_err(|error| format!("{name} : {error}"))?;
        let elapsed_ms = start.elapsed().as_secs_f64() * 1000.0;
        let info = validate(&value).map_err(|error| format!("{name} : {error}"))?;
        details = info;
        drop(value);
        samples.push(elapsed_ms);
    }
    Ok(CaseResult {
        name: name.to_string(),
        stats: Stats::from_samples(&samples),
        budget_ms: args.budget_ms,
        details,
    })
}

fn build_source(width: u32, height: u32) -> TileGrid {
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

fn sample_points(width: u32, height: u32) -> Vec<(i32, i32)> {
    vec![
        (width as i32 / 4, height as i32 / 4),
        (width as i32 / 2, height as i32 / 2),
        (width as i32 / 2 + 100, height as i32 / 2 + 60),
        (width as i32 * 3 / 4, height as i32 * 3 / 4),
        (width as i32 / 8, height as i32 / 2),
    ]
}

fn validate_effect(
    id: &str,
    grid: &TileGrid,
    source: &TileGrid,
    width: u32,
    height: u32,
    points: &[(i32, i32)],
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
    let mut changed = 0usize;
    let mut opaque = 0usize;
    for &(x, y) in points {
        let pixel = grid.get(x, y);
        if pixel.a != 0 {
            opaque += 1;
        }
        if pixel != source.get(x, y) {
            changed += 1;
        }
    }
    if opaque == 0 {
        return Err("échantillon de sortie entièrement transparent".to_string());
    }
    if id != "gaussian" && changed == 0 {
        return Err("aucun pixel échantillon modifié".to_string());
    }
    Ok(format!(
        "{} tuiles ({:.1} Mo), {changed}/{} échantillons modifiés",
        grid.tile_count(),
        grid.byte_len() as f64 / (1024.0 * 1024.0),
        points.len()
    ))
}

fn run_effect(
    id: &str,
    source: &TileGrid,
    args: &Args,
    points: &[(i32, i32)],
) -> Result<CaseResult, String> {
    let (width, height) = (source.width(), source.height());
    measure_case(
        &format!("effet/{id}"),
        args,
        || {
            apply_effect_defaults(id, source, width, height)
                .map_err(|error| format!("erreur noyau : {error:?}"))
        },
        |grid| validate_effect(id, grid, source, width, height, points),
    )
}

fn retouch_settings(kind: RetouchKind) -> RetouchSettings {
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
            ..base
        },
        RetouchKind::Smudge => RetouchSettings {
            kind,
            size: 50.0,
            strength: 0.5,
            finger: true,
            ..base
        },
        RetouchKind::Warp => RetouchSettings {
            kind,
            size: 150.0,
            strength: 0.5,
            warp_mode: "Pousser".to_string(),
            ..base
        },
        _ => RetouchSettings { kind, ..base },
    }
}

fn stroke_samples(width: u32, height: u32) -> Vec<PointerSample> {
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

struct StrokeOutput {
    target: TileGrid,
    dirty: imagin_core::geom::Rect,
    dabs: u32,
}

fn run_retouch(
    kind: RetouchKind,
    label: &str,
    source: &TileGrid,
    args: &Args,
    samples: &[PointerSample],
) -> Result<CaseResult, String> {
    let (width, height) = (source.width(), source.height());
    let settings = retouch_settings(kind);
    measure_case(
        &format!("retouche/{label}"),
        args,
        || {
            let mut target = source.clone();
            let mut stroke =
                RetouchStroke::new(width, height, settings.clone(), Rgba8::WHITE, None);
            let mut dirty = stroke.begin(samples[0], source, &mut target);
            for sample in &samples[1..] {
                dirty = dirty.union(&stroke.update(*sample, source, &mut target));
            }
            dirty = dirty.union(&stroke.finish(source, &mut target));
            Ok(StrokeOutput {
                target,
                dirty,
                dabs: stroke.dabs(),
            })
        },
        |output| {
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
        },
    )
}

fn validate_auto(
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
        "{} tuiles ({:.1} Mo)",
        grid.tile_count(),
        grid.byte_len() as f64 / (1024.0 * 1024.0)
    ))
}

fn run_auto(
    name: &str,
    args: &Args,
    expected_width: u32,
    expected_height: u32,
    mut run: impl FnMut() -> TileGrid,
) -> Result<CaseResult, String> {
    measure_case(
        name,
        args,
        || Ok(run()),
        |grid| validate_auto(grid, expected_width, expected_height),
    )
}

fn main() -> ExitCode {
    let args = match Args::parse() {
        Ok(args) => args,
        Err(message) => {
            eprintln!("m8_bench : {message}");
            return ExitCode::from(2);
        }
    };
    if args.help {
        println!("{}", Args::usage());
        return ExitCode::SUCCESS;
    }

    let pixels = u64::from(args.width) * u64::from(args.height);
    println!(
        "ImagIN — M8 : mire synthétique {}×{} ({:.2} MP), {} passes, {} échauffement(s), budget médian {:.1} ms",
        args.width,
        args.height,
        pixels as f64 / 1_000_000.0,
        args.passes,
        args.warmup,
        args.budget_ms
    );

    let build_start = Instant::now();
    let source = build_source(args.width, args.height);
    println!(
        "mire prête en {:.1} ms ({} tuiles, {:.1} Mo, hors mesure)",
        build_start.elapsed().as_secs_f64() * 1000.0,
        source.tile_count(),
        source.byte_len() as f64 / (1024.0 * 1024.0)
    );

    let selected = |name: &str| -> bool {
        args.only
            .as_ref()
            .is_none_or(|filter| name.contains(filter.as_str()))
    };
    let points = sample_points(args.width, args.height);
    let samples = stroke_samples(args.width, args.height);
    let mut results = Vec::new();
    let mut failures = Vec::new();

    for id in ["gaussian", "bokeh", "twirl", "oil"] {
        let name = format!("effet/{id}");
        if !selected(&name) {
            continue;
        }
        match run_effect(id, &source, &args, &points) {
            Ok(result) => {
                print_result(&result);
                if result.stats.median > result.budget_ms {
                    failures.push(format!(
                        "{} : médiane {:.2} ms > {:.1} ms",
                        result.name, result.stats.median, result.budget_ms
                    ));
                }
                results.push(result);
            }
            Err(error) => {
                eprintln!("ERREUR {error}");
                failures.push(error);
            }
        }
    }

    for (kind, label) in [
        (RetouchKind::Clone, "clone"),
        (RetouchKind::Repair, "repair"),
        (RetouchKind::Smudge, "smudge"),
        (RetouchKind::Warp, "warp"),
    ] {
        let name = format!("retouche/{label}");
        if !selected(&name) {
            continue;
        }
        match run_retouch(kind, label, &source, &args, &samples) {
            Ok(result) => {
                print_result(&result);
                if result.stats.median > result.budget_ms {
                    failures.push(format!(
                        "{} : médiane {:.2} ms > {:.1} ms",
                        result.name, result.stats.median, result.budget_ms
                    ));
                }
                results.push(result);
            }
            Err(error) => {
                eprintln!("ERREUR {error}");
                failures.push(error);
            }
        }
    }

    let auto_cases: [(&str, bool); 5] = [
        ("auto/denoise_grid", false),
        ("auto/deband_grid", false),
        ("auto/background_mask", false),
        ("auto/upscale_nearest", true),
        ("auto/upscale_bilinear", true),
    ];
    for (name, is_upscale) in auto_cases {
        if !selected(name) {
            continue;
        }
        let (expected_width, expected_height) = if is_upscale {
            (
                args.width.saturating_mul(args.factor),
                args.height.saturating_mul(args.factor),
            )
        } else {
            (args.width, args.height)
        };
        let width = args.width;
        let height = args.height;
        let factor = args.factor;
        let source_ref = &source;
        let outcome = match name {
            "auto/denoise_grid" => run_auto(name, &args, expected_width, expected_height, || {
                denoise_grid(source_ref, width, height, 0.5)
            }),
            "auto/deband_grid" => run_auto(name, &args, expected_width, expected_height, || {
                deband_grid(source_ref, width, height, 0.5)
            }),
            "auto/background_mask" => {
                run_auto(name, &args, expected_width, expected_height, || {
                    background_mask(source_ref, width, height, 0.1)
                })
            }
            "auto/upscale_nearest" => {
                run_auto(name, &args, expected_width, expected_height, || {
                    upscale_grid(source_ref, width, height, factor, UpscaleMode::Nearest)
                })
            }
            "auto/upscale_bilinear" => {
                run_auto(name, &args, expected_width, expected_height, || {
                    upscale_grid(source_ref, width, height, factor, UpscaleMode::Bilinear)
                })
            }
            _ => unreachable!(),
        };
        match outcome {
            Ok(result) => {
                print_result(&result);
                if result.stats.median > result.budget_ms {
                    failures.push(format!(
                        "{} : médiane {:.2} ms > {:.1} ms",
                        result.name, result.stats.median, result.budget_ms
                    ));
                }
                results.push(result);
            }
            Err(error) => {
                eprintln!("ERREUR {error}");
                failures.push(error);
            }
        }
    }

    println!("\nRésumé ({} cas) :", results.len());
    println!(
        "{:<24} {:>11} {:>11} {:>11} {:>11} {:>10}  statut",
        "cas", "min (ms)", "méd. (ms)", "p95 (ms)", "max (ms)", "marge"
    );
    for result in &results {
        let margin = (result.budget_ms - result.stats.median) / result.budget_ms * 100.0;
        let status = if result.stats.median <= result.budget_ms {
            "OK"
        } else {
            "DÉPASSEMENT"
        };
        println!(
            "{:<24} {:>11.2} {:>11.2} {:>11.2} {:>11.2} {:>9.1}%  {}",
            result.name,
            result.stats.min,
            result.stats.median,
            result.stats.p95,
            result.stats.max,
            margin,
            status
        );
        println!("    {}", result.details);
    }

    if failures.is_empty() {
        println!(
            "\nTous les cas mesurés tiennent le budget médian de {:.1} ms.",
            args.budget_ms
        );
        ExitCode::SUCCESS
    } else {
        println!("\nÉchecs :");
        for failure in &failures {
            println!("  - {failure}");
        }
        ExitCode::FAILURE
    }
}

fn print_result(result: &CaseResult) {
    let status = if result.stats.median <= result.budget_ms {
        "OK"
    } else {
        "DÉPASSEMENT"
    };
    let margin = (result.budget_ms - result.stats.median) / result.budget_ms * 100.0;
    println!(
        "[{status}] {} : médiane {:.2} ms (min {:.2}, p95 {:.2}, max {:.2}, marge {:.1}%) — {}",
        result.name,
        result.stats.median,
        result.stats.min,
        result.stats.p95,
        result.stats.max,
        margin,
        result.details
    );
    let _ = std::io::stdout().flush();
}
