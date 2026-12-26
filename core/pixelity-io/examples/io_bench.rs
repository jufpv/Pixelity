//! Mesure des budgets d'E/S M6 sur une image 12 MP (4000 × 3000) :
//! ouverture JPEG/PNG, reconstruction des tuiles, export JPEG qualité 0.9 et
//! aller-retour `.pixelity` sans perte.
//!
//! ```sh
//! cargo run -p pixelity-io --release --example io_bench
//! cargo run -p pixelity-io --release --example io_bench -- --passes 5
//! cargo run -p pixelity-io --release --example io_bench -- --decode-budget-ms 1500 --export-budget-ms 800
//! ```
//!
//! Scénarios :
//!
//! 1. **Ouverture 12 MP** : une image synthétique 4000 × 3000 (dégradé, damier,
//!    rayures, aplats et bande à alpha variable) est générée puis encodée une
//!    seule fois hors mesure en JPEG qualité 0,9 et en PNG. Le décodage
//!    `pixelity_io::decode_image` est chronométré sur le JPEG (1 warmup puis
//!    `--passes` passes) et sur le PNG (information). La reconstruction des
//!    tuiles (`TileGrid::from_fn` 4000 × 3000) est mesurée seule puis combinée
//!    au décodage JPEG. Le budget `--decode-budget-ms` (défaut 1500 ms) porte
//!    sur la médiane du **décodage JPEG seul** ; le scénario « décodage +
//!    tuiles » est comparé au même budget à titre d'information.
//! 2. **Export 12 MP** : une frame 4000 × 3000 est composée à chaque passe par
//!    `pixelity_core::compose_document` (document à un calque raster plein) puis
//!    encodée en JPEG qualité 0,9 via `pixelity_io::encode_image`. La durée
//!    mesurée couvre **composition + encodage** ; composition et encodage sont
//!    aussi relevés séparément. Le budget `--export-budget-ms` (défaut 800 ms)
//!    porte sur la médiane du total. Les encodages PNG, TIFF et WebP (sans
//!    perte) sont mesurés une fois à titre d'information.
//! 3. **Aller-retour `.pixelity` 12 MP** : une archive de session 4000 × 3000 avec
//!    un calque raster plein (192 tuiles, motif synthétique varié) est écrite
//!    puis relue via `write_archive` / `read_archive`, avec vérification
//!    octet à octet de toutes les tuiles. Aucun budget n'est imposé ; les temps
//!    et la taille du conteneur sont informatifs.
//! 4. **Aller-retour PSD 12 MP** : un document PSD RGB 8 bits avec un calque
//!    raster plein et son image fusionnée est encodé RLE puis relu via
//!    `write_psd` / `read_psd`, avec vérification des pixels du calque et du
//!    composite. Aucun budget n'est imposé à ce stade ; les temps et la taille
//!    du PSD sont informatifs (P2.1/P3.1/P3.5).
//!
//! Options : `--passes N` (défaut 3), `--archive-passes N` (défaut 1),
//! `--decode-budget-ms MS` (défaut 1500), `--export-budget-ms MS` (défaut
//! 800), `--help`. Sort en code 1 si la médiane du décodage JPEG ou de
//! l'export JPEG dépasse son budget, ou si une vérification échoue ; code 2
//! pour des arguments invalides.
//!
//! Limite honnête : les mesures portent sur le moteur hôte (release, Apple M4
//! ici) et non sur une tablette Android réelle ; la latence FFI/Flutter et
//! l'affichage ne sont pas inclus.

use std::process::ExitCode;
use std::sync::Arc;
use std::time::Instant;

use pixelity_app::SessionArchive;
use pixelity_core::{
    compose_document, ContentMap, DocModel, Document, Layer, LayerKind, Rgba8, TileGrid,
};
use pixelity_io::{
    decode_image, detect_format, encode_image, read_archive, read_psd, write_archive, write_psd,
    DecodedImage, EncodeOptions, ImageFormat, PsdDocument, PsdLayer,
};

const WIDTH: u32 = 4000;
const HEIGHT: u32 = 3000;
const JPEG_QUALITY: f32 = 0.9;
const DEFAULT_PASSES: usize = 3;
const DEFAULT_ARCHIVE_PASSES: usize = 1;
const DEFAULT_DECODE_BUDGET_MS: f64 = 1500.0;
const DEFAULT_EXPORT_BUDGET_MS: f64 = 800.0;

struct Args {
    passes: usize,
    archive_passes: usize,
    decode_budget_ms: f64,
    export_budget_ms: f64,
    help: bool,
}

impl Default for Args {
    fn default() -> Self {
        Self {
            passes: DEFAULT_PASSES,
            archive_passes: DEFAULT_ARCHIVE_PASSES,
            decode_budget_ms: DEFAULT_DECODE_BUDGET_MS,
            export_budget_ms: DEFAULT_EXPORT_BUDGET_MS,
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
                "--passes" | "--archive-passes" | "--decode-budget-ms" | "--export-budget-ms" => {
                    let value = iter
                        .next()
                        .ok_or_else(|| format!("{argument} attend une valeur"))?;
                    match argument.as_str() {
                        "--passes" => args.passes = parse_count(&argument, &value)?,
                        "--archive-passes" => args.archive_passes = parse_count(&argument, &value)?,
                        "--decode-budget-ms" => {
                            args.decode_budget_ms = parse_budget(&argument, &value)?
                        }
                        "--export-budget-ms" => {
                            args.export_budget_ms = parse_budget(&argument, &value)?
                        }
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
        "io_bench — E/S M6 : ouverture, export et aller-retour .pixelity 12 MP

Usage : io_bench [OPTIONS]

Options :
  --passes N               passes mesurées pour décodage et export (défaut 3)
  --archive-passes N       passes mesurées pour .pixelity (défaut 1)
  --decode-budget-ms MS    budget médian du décodage JPEG 12 MP (défaut 1500)
  --export-budget-ms MS    budget médian de l'export JPEG 12 MP (défaut 800)
  --help, -h               affiche cette aide

Le budget de décodage porte sur decode_image seul ; le décodage suivi de la
reconstruction des tuiles est rapporté et comparé au même budget à titre
d'information. L'export couvre compose_document + encode_image JPEG qualité 0,9."
    }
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
            eprintln!("io_bench : {message}");
            return ExitCode::from(2);
        }
    };
    if args.help {
        println!("{}", Args::usage());
        return ExitCode::SUCCESS;
    }

    println!(
        "Pixelity — E/S M6 : image synthétique {WIDTH}×{HEIGHT} ({} MP), {} passes, budget décodage JPEG {:.1} ms, budget export JPEG {:.1} ms",
        (u64::from(WIDTH) * u64::from(HEIGHT)) as f64 / 1_000_000.0,
        args.passes,
        args.decode_budget_ms,
        args.export_budget_ms
    );

    let mut failures = Vec::new();
    match run_decode_scenario(args.passes, args.decode_budget_ms) {
        Ok(decode_ok) => {
            if !decode_ok {
                failures.push(format!(
                    "budget de décodage JPEG dépassé (médiane > {:.1} ms)",
                    args.decode_budget_ms
                ));
            }
        }
        Err(message) => {
            eprintln!("io_bench : ouverture : {message}");
            return ExitCode::FAILURE;
        }
    }

    match run_export_scenario(args.passes, args.export_budget_ms) {
        Ok(export_ok) => {
            if !export_ok {
                failures.push(format!(
                    "budget d'export JPEG dépassé (médiane > {:.1} ms)",
                    args.export_budget_ms
                ));
            }
        }
        Err(message) => {
            eprintln!("io_bench : export : {message}");
            return ExitCode::FAILURE;
        }
    }

    if let Err(message) = run_archive_scenario(args.archive_passes) {
        eprintln!("io_bench : archive .pixelity : {message}");
        return ExitCode::FAILURE;
    }

    if let Err(message) = run_psd_scenario(args.archive_passes) {
        eprintln!("io_bench : PSD : {message}");
        return ExitCode::FAILURE;
    }

    if failures.is_empty() {
        ExitCode::SUCCESS
    } else {
        for failure in failures {
            eprintln!("io_bench : {failure}");
        }
        ExitCode::FAILURE
    }
}

// ---------------------------------------------------------------------------
// Image synthétique
// ---------------------------------------------------------------------------

/// Pixels RGBA8 d'une image synthétique 12 MP : dégradé, damier, rayures,
/// aplats et bande à alpha variable.
fn synthetic_rgba() -> Vec<u8> {
    let mut pixels = Vec::with_capacity((WIDTH as usize) * (HEIGHT as usize) * 4);
    for y in 0..HEIGHT {
        for x in 0..WIDTH {
            let [r, g, b, a] = synthetic_pixel(x, y);
            pixels.extend_from_slice(&[r, g, b, a]);
        }
    }
    pixels
}

#[inline]
fn synthetic_pixel(x: u32, y: u32) -> [u8; 4] {
    // Aplats francs dans deux coins.
    if x < WIDTH / 10 && y < HEIGHT / 10 {
        return [210, 90, 40, 255];
    }
    if x >= WIDTH * 9 / 10 && y < HEIGHT / 12 {
        return [30, 60, 180, 255];
    }
    // Bande avec alpha variable (partiellement transparente).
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

fn options(format: ImageFormat, quality: f32, transparent: bool) -> EncodeOptions {
    EncodeOptions {
        format,
        quality,
        keep_metadata: false,
        transparent,
    }
}

// ---------------------------------------------------------------------------
// Scénario 1 : ouverture 12 MP
// ---------------------------------------------------------------------------

fn run_decode_scenario(passes: usize, decode_budget_ms: f64) -> Result<bool, String> {
    println!();
    println!("== Ouverture 12 MP ({WIDTH}×{HEIGHT}) ==");
    let started = Instant::now();
    let rgba = synthetic_rgba();
    let generated_ms = started.elapsed().as_secs_f64() * 1_000.0;

    let started = Instant::now();
    let jpeg_bytes = encode_image(
        WIDTH,
        HEIGHT,
        &rgba,
        &options(ImageFormat::Jpeg, JPEG_QUALITY, true),
    )
    .map_err(|error| format!("encodage JPEG de préparation : {error}"))?;
    let jpeg_encode_ms = started.elapsed().as_secs_f64() * 1_000.0;
    let started = Instant::now();
    let png_bytes = encode_image(
        WIDTH,
        HEIGHT,
        &rgba,
        &options(ImageFormat::Png, JPEG_QUALITY, true),
    )
    .map_err(|error| format!("encodage PNG de préparation : {error}"))?;
    let png_encode_ms = started.elapsed().as_secs_f64() * 1_000.0;
    drop(rgba);

    if detect_format(&jpeg_bytes) != Some(ImageFormat::Jpeg) {
        return Err("signature JPEG de préparation invalide".to_string());
    }
    if detect_format(&png_bytes) != Some(ImageFormat::Png) {
        return Err("signature PNG de préparation invalide".to_string());
    }
    println!(
        "  préparation hors mesure : image {} octets en {:.1} ms ; JPEG q0.9 {} octets en {:.1} ms ; PNG {} octets en {:.1} ms",
        (u64::from(WIDTH) * u64::from(HEIGHT) * 4),
        generated_ms,
        jpeg_bytes.len(),
        jpeg_encode_ms,
        png_bytes.len(),
        png_encode_ms
    );

    // Décodage JPEG seul (scénario budgété).
    let jpeg_stats = measure_decode("JPEG", &jpeg_bytes, WIDTH, HEIGHT, passes)?;
    println!(
        "  décodage JPEG : min {:.2} ms | médiane {:.2} ms | p95 {:.2} ms | max {:.2} ms | budget {:.1} ms (marge médiane {:.0} %)",
        jpeg_stats.min,
        jpeg_stats.median,
        jpeg_stats.p95,
        jpeg_stats.max,
        decode_budget_ms,
        margin_percent(decode_budget_ms, jpeg_stats.median)
    );
    let jpeg_ok = jpeg_stats.median <= decode_budget_ms;

    // Décodage PNG seul (information).
    let png_stats = measure_decode("PNG", &png_bytes, WIDTH, HEIGHT, passes)?;
    println!(
        "  décodage PNG (information) : min {:.2} ms | médiane {:.2} ms | p95 {:.2} ms | max {:.2} ms",
        png_stats.min, png_stats.median, png_stats.p95, png_stats.max
    );

    // Décodage JPEG de référence pour mesurer les tuiles seules.
    let reference = decode_image(&jpeg_bytes)
        .map_err(|error| format!("décodage JPEG de référence : {error}"))?;
    validate_decoded(&reference, WIDTH, HEIGHT, "JPEG de référence")?;

    // Tuiles seules.
    let mut tile_samples = Vec::with_capacity(passes);
    drop(grid_from_pixels(&reference.pixels, WIDTH, HEIGHT));
    for pass in 0..passes {
        let started = Instant::now();
        let grid = grid_from_pixels(&reference.pixels, WIDTH, HEIGHT);
        let elapsed = started.elapsed().as_secs_f64() * 1_000.0;
        validate_grid(&grid, &reference, WIDTH, HEIGHT, "tuiles seules")?;
        println!(
            "  tuiles seules passe {:>2} : {:>8.2} ms ({} tuiles)",
            pass + 1,
            elapsed,
            grid.tile_count()
        );
        tile_samples.push(elapsed);
    }
    let tile_stats = Stats::from_samples(&tile_samples);
    println!(
        "  tuiles seules (information) : min {:.2} ms | médiane {:.2} ms | p95 {:.2} ms | max {:.2} ms",
        tile_stats.min, tile_stats.median, tile_stats.p95, tile_stats.max
    );

    // Décodage JPEG + reconstruction des tuiles.
    let mut combined_samples = Vec::with_capacity(passes);
    let (warm_decoded, warm_grid) = decode_and_tiles(&jpeg_bytes, WIDTH, HEIGHT)?;
    validate_grid(
        &warm_grid,
        &warm_decoded,
        WIDTH,
        HEIGHT,
        "décodage+tuiles warmup",
    )?;
    drop(warm_grid);
    drop(warm_decoded);
    for pass in 0..passes {
        let started = Instant::now();
        let (decoded, grid) = decode_and_tiles(&jpeg_bytes, WIDTH, HEIGHT)?;
        let elapsed = started.elapsed().as_secs_f64() * 1_000.0;
        validate_grid(&grid, &decoded, WIDTH, HEIGHT, "décodage+tuiles")?;
        println!(
            "  décodage JPEG + tuiles passe {:>2} : {:>8.2} ms",
            pass + 1,
            elapsed
        );
        combined_samples.push(elapsed);
    }
    let combined_stats = Stats::from_samples(&combined_samples);
    println!(
        "  décodage JPEG + tuiles : min {:.2} ms | médiane {:.2} ms | p95 {:.2} ms | max {:.2} ms | budget {:.1} ms (information, marge médiane {:.0} %)",
        combined_stats.min,
        combined_stats.median,
        combined_stats.p95,
        combined_stats.max,
        decode_budget_ms,
        margin_percent(decode_budget_ms, combined_stats.median)
    );
    println!(
        "  budget de décodage appliqué à : décodage JPEG seul (médiane {:.2} ms ≤ {:.1} ms : {})",
        jpeg_stats.median,
        decode_budget_ms,
        if jpeg_ok { "oui" } else { "NON" }
    );

    Ok(jpeg_ok)
}

fn measure_decode(
    label: &str,
    bytes: &[u8],
    width: u32,
    height: u32,
    passes: usize,
) -> Result<Stats, String> {
    let warmup = decode_image(bytes).map_err(|error| format!("{label} warmup : {error}"))?;
    let non_transparent = validate_decoded(&warmup, width, height, label)?;
    drop(warmup);
    let mut samples = Vec::with_capacity(passes);
    for pass in 0..passes {
        let started = Instant::now();
        let decoded = decode_image(bytes).map_err(|error| format!("{label} passe : {error}"))?;
        let elapsed = started.elapsed().as_secs_f64() * 1_000.0;
        let checked = validate_decoded(&decoded, width, height, label)?;
        if checked != non_transparent {
            return Err(format!(
                "{label} : nombre de pixels non transparents incohérent ({checked} ≠ {non_transparent})"
            ));
        }
        println!(
            "  décodage {label} passe {:>2} : {:>8.2} ms ({}×{}, {} px non transparents)",
            pass + 1,
            elapsed,
            decoded.width,
            decoded.height,
            checked
        );
        samples.push(elapsed);
    }
    Ok(Stats::from_samples(&samples))
}

fn validate_decoded(
    decoded: &DecodedImage,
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
    let expected = (width as usize) * (height as usize) * 4;
    if decoded.pixels.len() != expected {
        return Err(format!(
            "{label} : {} octets de pixels au lieu de {expected}",
            decoded.pixels.len()
        ));
    }
    let non_transparent = decoded
        .pixels
        .chunks_exact(4)
        .filter(|pixel| pixel[3] != 0)
        .count();
    if non_transparent == 0 {
        return Err(format!("{label} : image décodée entièrement transparente"));
    }
    let non_zero = decoded
        .pixels
        .chunks_exact(4)
        .any(|pixel| pixel[0] != 0 || pixel[1] != 0 || pixel[2] != 0);
    if !non_zero {
        return Err(format!("{label} : image décodée entièrement noire"));
    }
    Ok(non_transparent)
}

fn decode_and_tiles(
    bytes: &[u8],
    width: u32,
    height: u32,
) -> Result<(DecodedImage, TileGrid), String> {
    let decoded = decode_image(bytes).map_err(|error| format!("décodage + tuiles : {error}"))?;
    let grid = grid_from_pixels(&decoded.pixels, width, height);
    Ok((decoded, grid))
}

fn validate_grid(
    grid: &TileGrid,
    decoded: &DecodedImage,
    width: u32,
    height: u32,
    label: &str,
) -> Result<(), String> {
    if grid.width() != width || grid.height() != height {
        return Err(format!(
            "{label} : grille {}×{} au lieu de {width}×{height}",
            grid.width(),
            grid.height()
        ));
    }
    if grid.tile_count() == 0 {
        return Err(format!("{label} : grille de tuiles vide"));
    }
    let samples = [
        (0, 0),
        (width / 2, height / 2),
        (width - 1, 0),
        (0, height - 1),
        (width - 1, height - 1),
    ];
    for (x, y) in samples {
        let offset = ((y * width + x) * 4) as usize;
        let expected = Rgba8::new(
            decoded.pixels[offset],
            decoded.pixels[offset + 1],
            decoded.pixels[offset + 2],
            decoded.pixels[offset + 3],
        );
        let actual = grid.get(x as i32, y as i32);
        if actual != expected {
            return Err(format!(
                "{label} : pixel ({x}, {y}) = {actual:?} au lieu de {expected:?}"
            ));
        }
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Scénario 2 : export 12 MP
// ---------------------------------------------------------------------------

fn run_export_scenario(passes: usize, export_budget_ms: f64) -> Result<bool, String> {
    println!();
    println!(
        "== Export 12 MP ({WIDTH}×{HEIGHT}), JPEG qualité {:.1} ==",
        JPEG_QUALITY
    );
    let started = Instant::now();
    let grid = TileGrid::from_fn(WIDTH, HEIGHT, |x, y| {
        let [r, g, b, _] = synthetic_pixel(x, y);
        Rgba8::rgb(r, g, b)
    });
    let mut content = ContentMap::new();
    content.set_raster("layer-0", Arc::new(grid));
    let layers = [Layer::new("layer-0", "Calque 12 MP", LayerKind::Raster)];
    let document = DocModel::from_layers(WIDTH, HEIGHT, &layers, &content, 1);
    let setup_ms = started.elapsed().as_secs_f64() * 1_000.0;
    println!(
        "  préparation hors mesure : grille + document 1 calque en {:.1} ms",
        setup_ms
    );

    let expected_bytes = (WIDTH as usize) * (HEIGHT as usize) * 4;
    let jpeg_options = options(ImageFormat::Jpeg, JPEG_QUALITY, true);
    let mut total_samples = Vec::with_capacity(passes);
    let mut compose_samples = Vec::with_capacity(passes);
    let mut encode_samples = Vec::with_capacity(passes);
    let mut frame_pixels: Option<Vec<u8>> = None;
    let mut last_jpeg_len = 0usize;

    for pass in 0..passes {
        let started = Instant::now();
        let frame = compose_document(&document);
        let compose_ms = started.elapsed().as_secs_f64() * 1_000.0;
        if frame.width != WIDTH || frame.height != HEIGHT || frame.pixels.len() != expected_bytes {
            return Err(format!(
                "frame composée {}×{} ({} octets) au lieu de {WIDTH}×{HEIGHT} ({expected_bytes})",
                frame.width,
                frame.height,
                frame.pixels.len()
            ));
        }
        let non_zero = frame.pixels.iter().any(|byte| *byte != 0);
        if !non_zero {
            return Err("frame composée entièrement vide".to_string());
        }

        let started_encode = Instant::now();
        let jpeg = encode_image(WIDTH, HEIGHT, &frame.pixels, &jpeg_options)
            .map_err(|error| format!("encodage JPEG passe {} : {error}", pass + 1))?;
        let encode_ms = started_encode.elapsed().as_secs_f64() * 1_000.0;
        let total_ms = started.elapsed().as_secs_f64() * 1_000.0;

        if detect_format(&jpeg) != Some(ImageFormat::Jpeg) {
            return Err(format!("passe {} : signature JPEG invalide", pass + 1));
        }
        if jpeg.is_empty() {
            return Err(format!("passe {} : JPEG vide", pass + 1));
        }
        last_jpeg_len = jpeg.len();
        println!(
            "  passe {:>2} : total {:>8.2} ms (composition {:>7.2} ms + JPEG {:>7.2} ms, {} octets)",
            pass + 1,
            total_ms,
            compose_ms,
            encode_ms,
            jpeg.len()
        );
        total_samples.push(total_ms);
        compose_samples.push(compose_ms);
        encode_samples.push(encode_ms);
        frame_pixels = Some(frame.pixels);
    }

    let total_stats = Stats::from_samples(&total_samples);
    let compose_stats = Stats::from_samples(&compose_samples);
    let encode_stats = Stats::from_samples(&encode_samples);
    println!(
        "  composition seule : min {:.2} ms | médiane {:.2} ms | p95 {:.2} ms | max {:.2} ms",
        compose_stats.min, compose_stats.median, compose_stats.p95, compose_stats.max
    );
    println!(
        "  encodage JPEG seul : min {:.2} ms | médiane {:.2} ms | p95 {:.2} ms | max {:.2} ms ({} octets)",
        encode_stats.min,
        encode_stats.median,
        encode_stats.p95,
        encode_stats.max,
        last_jpeg_len
    );
    println!(
        "  export total (composition + JPEG) : min {:.2} ms | médiane {:.2} ms | p95 {:.2} ms | max {:.2} ms | budget {:.1} ms (marge médiane {:.0} %)",
        total_stats.min,
        total_stats.median,
        total_stats.p95,
        total_stats.max,
        export_budget_ms,
        margin_percent(export_budget_ms, total_stats.median)
    );
    let export_ok = total_stats.median <= export_budget_ms;

    // Formats complémentaires, un encodage chacun à titre d'information.
    let Some(pixels) = frame_pixels.as_deref() else {
        return Err("aucune frame composée pour les formats complémentaires".to_string());
    };
    for (format, label, transparent) in [
        (ImageFormat::Png, "PNG", true),
        (ImageFormat::Tiff, "TIFF", true),
        (ImageFormat::WebP, "WebP sans perte", true),
    ] {
        let started = Instant::now();
        let bytes = encode_image(
            WIDTH,
            HEIGHT,
            pixels,
            &options(format, JPEG_QUALITY, transparent),
        )
        .map_err(|error| format!("encodage {label} : {error}"))?;
        let elapsed = started.elapsed().as_secs_f64() * 1_000.0;
        if detect_format(&bytes) != Some(format) || bytes.is_empty() {
            return Err(format!("encodage {label} : signature ou taille invalide"));
        }
        println!(
            "  info {label} (1 passe, encodage seul) : {:.2} ms, {} octets",
            elapsed,
            bytes.len()
        );
    }

    Ok(export_ok)
}

// ---------------------------------------------------------------------------
// Scénario 3 : aller-retour .pixelity 12 MP
// ---------------------------------------------------------------------------

fn run_archive_scenario(passes: usize) -> Result<(), String> {
    println!();
    println!("== Aller-retour .pixelity 12 MP ({WIDTH}×{HEIGHT}), sans perte ==");
    let started = Instant::now();
    let grid = TileGrid::from_fn(WIDTH, HEIGHT, |x, y| {
        let [r, g, b, a] = synthetic_pixel(x, y);
        Rgba8::new(r, g, b, a)
    });
    let mut content = ContentMap::new();
    content.set_raster("layer-0", Arc::new(grid));
    let document = Document {
        name: "Benchmark M6 12 MP".to_string(),
        width: WIDTH,
        height: HEIGHT,
        resolution: 300.0,
        color_space: "sRGB".to_string(),
        bit_depth: 8,
        icc_profile: None,
        seed: 0,
        dirty: false,
    };
    let archive = SessionArchive {
        document: Some(document),
        layers: vec![Layer::new("layer-0", "Calque 12 MP", LayerKind::Raster)],
        selected_layer: Some("layer-0".to_string()),
        content,
        source_width: WIDTH,
        source_height: HEIGHT,
        ..SessionArchive::default()
    };
    let setup_ms = started.elapsed().as_secs_f64() * 1_000.0;
    let source_grid = archive
        .content
        .tiles("layer-0")
        .ok_or_else(|| "grille source absente de l'archive".to_string())?;
    let tile_count = source_grid.tile_count();
    let tile_bytes = source_grid.byte_len();
    println!(
        "  préparation hors mesure : grille {} tuiles ({} octets) en {:.1} ms",
        tile_count, tile_bytes, setup_ms
    );

    let mut write_samples = Vec::with_capacity(passes);
    let mut read_samples = Vec::with_capacity(passes);
    let mut last_size = 0usize;
    let mut last_compared = 0usize;

    for pass in 0..passes {
        let started = Instant::now();
        let bytes = write_archive(&archive).map_err(|error| format!("écriture : {error}"))?;
        let write_ms = started.elapsed().as_secs_f64() * 1_000.0;
        if !bytes.starts_with(b"PK\x03\x04") {
            return Err(format!("passe {} : signature ZIP absente", pass + 1));
        }
        if bytes.is_empty() {
            return Err(format!("passe {} : archive vide", pass + 1));
        }
        last_size = bytes.len();

        let started = Instant::now();
        let read = read_archive(&bytes).map_err(|error| format!("lecture : {error}"))?;
        let read_ms = started.elapsed().as_secs_f64() * 1_000.0;
        let compared = verify_roundtrip(&archive, &read)?;
        last_compared = compared;
        println!(
            "  passe {:>2} : écriture {:>8.2} ms | lecture {:>8.2} ms | {} octets ({:.2} Mo) | {} octets de tuiles comparés à l'identique",
            pass + 1,
            write_ms,
            read_ms,
            bytes.len(),
            bytes.len() as f64 / (1024.0 * 1024.0),
            compared
        );
        write_samples.push(write_ms);
        read_samples.push(read_ms);
    }

    let write_stats = Stats::from_samples(&write_samples);
    let read_stats = Stats::from_samples(&read_samples);
    println!(
        "  write_archive : min {:.2} ms | médiane {:.2} ms | p95 {:.2} ms | max {:.2} ms (information)",
        write_stats.min, write_stats.median, write_stats.p95, write_stats.max
    );
    println!(
        "  read_archive : min {:.2} ms | médiane {:.2} ms | p95 {:.2} ms | max {:.2} ms (information)",
        read_stats.min, read_stats.median, read_stats.p95, read_stats.max
    );
    println!(
        "  archive : {} octets ({:.2} Mo) pour {} tuiles / {} octets ({} px vérifiés à l'identique)",
        last_size,
        last_size as f64 / (1024.0 * 1024.0),
        tile_count,
        last_compared,
        last_compared / 4
    );
    Ok(())
}

// ---------------------------------------------------------------------------
// Scénario 4 : aller-retour PSD 12 MP
// ---------------------------------------------------------------------------

fn run_psd_scenario(passes: usize) -> Result<(), String> {
    println!();
    println!("== Aller-retour PSD 12 MP ({WIDTH}×{HEIGHT}), RGB 8 bits RLE ==");
    let started = Instant::now();
    let mut composite = Vec::with_capacity((WIDTH as usize) * (HEIGHT as usize) * 4);
    let mut layer_pixels = Vec::with_capacity((WIDTH as usize) * (HEIGHT as usize) * 4);
    for y in 0..HEIGHT {
        for x in 0..WIDTH {
            let [r, g, b, a] = synthetic_pixel(x, y);
            composite.extend_from_slice(&[r, g, b, 255]);
            layer_pixels.extend_from_slice(&[r, g, b, a]);
        }
    }
    let document = PsdDocument {
        width: WIDTH,
        height: HEIGHT,
        layers: vec![PsdLayer::new("Calque 12 MP", WIDTH, HEIGHT, layer_pixels)],
        composite,
        icc_profile: None,
        resolution: 300.0,
    };
    let setup_ms = started.elapsed().as_secs_f64() * 1_000.0;
    println!("  préparation hors mesure : calque + composite en {setup_ms:.1} ms");

    let mut write_samples = Vec::with_capacity(passes);
    let mut read_samples = Vec::with_capacity(passes);
    let mut last_size = 0usize;
    for pass in 0..passes {
        let started = Instant::now();
        let bytes = write_psd(&document).map_err(|error| format!("écriture : {error}"))?;
        let write_ms = started.elapsed().as_secs_f64() * 1_000.0;
        if !bytes.starts_with(b"8BPS") || bytes.len() < 26 {
            return Err(format!("passe {} : en-tête PSD invalide", pass + 1));
        }
        last_size = bytes.len();

        let started = Instant::now();
        let parsed = read_psd(&bytes).map_err(|error| format!("lecture : {error}"))?;
        let read_ms = started.elapsed().as_secs_f64() * 1_000.0;
        if (parsed.width, parsed.height) != (WIDTH, HEIGHT) {
            return Err(format!(
                "passe {} : dimensions relues {}×{}",
                pass + 1,
                parsed.width,
                parsed.height
            ));
        }
        if parsed.layers.len() != 1 {
            return Err(format!(
                "passe {} : {} calque(s) relu(s) au lieu de 1",
                pass + 1,
                parsed.layers.len()
            ));
        }
        if parsed.layers[0].pixels != document.layers[0].pixels {
            return Err(format!("passe {} : pixels du calque différents", pass + 1));
        }
        let composite_match = document
            .composite
            .chunks_exact(4)
            .zip(parsed.composite.chunks_exact(4))
            .all(|(source, read)| {
                source[0] == read[0]
                    && source[1] == read[1]
                    && source[2] == read[2]
                    && read[3] == 255
            });
        if !composite_match {
            return Err(format!("passe {} : composite PSD différent", pass + 1));
        }
        println!(
            "  passe {:>2} : écriture {:>8.2} ms | lecture {:>8.2} ms | {} octets ({:.2} Mo)",
            pass + 1,
            write_ms,
            read_ms,
            bytes.len(),
            bytes.len() as f64 / (1024.0 * 1024.0)
        );
        write_samples.push(write_ms);
        read_samples.push(read_ms);
    }
    let write_stats = Stats::from_samples(&write_samples);
    let read_stats = Stats::from_samples(&read_samples);
    println!(
        "  write_psd : min {:.2} ms | médiane {:.2} ms | p95 {:.2} ms | max {:.2} ms (information)",
        write_stats.min, write_stats.median, write_stats.p95, write_stats.max
    );
    println!(
        "  read_psd : min {:.2} ms | médiane {:.2} ms | p95 {:.2} ms | max {:.2} ms (information)",
        read_stats.min, read_stats.median, read_stats.p95, read_stats.max
    );
    println!(
        "  PSD : {} octets ({:.2} Mo) pour 1 calque 12 MP + composite, pixels vérifiés à l'identique",
        last_size,
        last_size as f64 / (1024.0 * 1024.0)
    );
    Ok(())
}

/// Vérifie dimensions, calques et égalité octet à octet de toutes les tuiles.
fn verify_roundtrip(original: &SessionArchive, read: &SessionArchive) -> Result<usize, String> {
    let original_doc = original
        .document
        .as_ref()
        .ok_or_else(|| "document source absent".to_string())?;
    let read_doc = read
        .document
        .as_ref()
        .ok_or_else(|| "document relu absent".to_string())?;
    if (read_doc.width, read_doc.height) != (original_doc.width, original_doc.height) {
        return Err("dimensions du document différentes après relecture".to_string());
    }
    if read_doc.name != original_doc.name || read_doc.color_space != original_doc.color_space {
        return Err("propriétés du document différentes après relecture".to_string());
    }
    if read.layers != original.layers {
        return Err("calques différents après relecture".to_string());
    }
    let source = original
        .content
        .tiles("layer-0")
        .ok_or_else(|| "grille source absente".to_string())?;
    let target = read
        .content
        .tiles("layer-0")
        .ok_or_else(|| "grille relue absente".to_string())?;
    if (target.width(), target.height()) != (source.width(), source.height()) {
        return Err("dimensions de grille différentes après relecture".to_string());
    }
    if target.tile_count() != source.tile_count() {
        return Err(format!(
            "nombre de tuiles différent : {} relues au lieu de {}",
            target.tile_count(),
            source.tile_count()
        ));
    }
    let mut compared = 0usize;
    for (id, tile) in source.iter_tiles() {
        let read_tile = target
            .tile(id)
            .ok_or_else(|| format!("tuile ({}, {}) absente après relecture", id.x, id.y))?;
        if read_tile.as_bytes() != tile.as_bytes() {
            return Err(format!(
                "tuile ({}, {}) différente après relecture",
                id.x, id.y
            ));
        }
        compared += tile.as_bytes().len();
    }
    Ok(compared)
}
