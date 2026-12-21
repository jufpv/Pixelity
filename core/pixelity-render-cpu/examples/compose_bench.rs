//! Mesure de la composition CPU : document plein écran, cache vidé entre
//! chaque passe.
//!
//! ```sh
//! cargo run -p pixelity-render-cpu --release --example compose_bench
//! cargo run -p pixelity-render-cpu --release --example compose_bench -- 4000 3000 8 5
//! ```
//!
//! Arguments optionnels : `largeur` (défaut 4000), `hauteur` (3000), `calques`
//! (8), `passes` (3). Le document de référence empile des calques rasters
//! pleins ; trois d'entre eux (les plus hauts) portent un mode de fusion
//! (`Produit`, `Superposition`, `Incrustation`) et les autres sont `Normal`,
//! de sorte que tous contribuent réellement au résultat. Le programme affiche
//! min / médiane / max en millisecondes et sort en erreur (code 1) si la
//! médiane dépasse le budget de 120 ms.

use std::process::ExitCode;
use std::sync::Arc;
use std::time::Instant;

use pixelity_app::ports::{RenderRequest, Renderer};
use pixelity_core::{
    BlendMode, ContentMap, DocModel, Layer, LayerKind, Rgba8, TileGrid, TileId, Viewport,
};
use pixelity_render_cpu::CpuRenderer;

/// Budget du jalon M3 : 8 calques 12 MP composés en moins de 120 ms.
const BUDGET_MS: f64 = 120.0;

/// Surface maximale acceptée pour éviter d'épuiser la mémoire de la machine.
const MAX_PIXELS: u64 = 200_000_000;

struct Args {
    width: u32,
    height: u32,
    layers: u32,
    passes: u32,
    budget_ms: f64,
}

impl Default for Args {
    fn default() -> Self {
        Self {
            width: 4000,
            height: 3000,
            layers: 8,
            passes: 3,
            budget_ms: BUDGET_MS,
        }
    }
}

impl Args {
    fn parse() -> Result<Self, String> {
        let mut args = Self::default();
        let mut values = Vec::new();
        let mut iter = std::env::args().skip(1);
        while let Some(argument) = iter.next() {
            if argument == "--budget-ms" {
                let value = iter
                    .next()
                    .ok_or_else(|| "--budget-ms attend une valeur".to_string())?;
                args.budget_ms = value
                    .parse::<f64>()
                    .map_err(|_| format!("budget invalide : {value:?}"))?;
                if !args.budget_ms.is_finite() || args.budget_ms <= 0.0 {
                    return Err("le budget doit être un nombre positif".to_string());
                }
                continue;
            }
            let parsed = argument
                .parse::<u32>()
                .map_err(|_| format!("argument invalide : {argument:?} (entier attendu)"))?;
            values.push(parsed);
        }
        if values.len() > 4 {
            return Err("au plus 4 arguments : largeur hauteur calques passes".to_string());
        }
        if let Some(value) = values.first() {
            args.width = *value;
        }
        if let Some(value) = values.get(1) {
            args.height = *value;
        }
        if let Some(value) = values.get(2) {
            args.layers = *value;
        }
        if let Some(value) = values.get(3) {
            args.passes = *value;
        }
        if args.width == 0 || args.height == 0 {
            return Err("largeur et hauteur doivent être supérieures à zéro".to_string());
        }
        if args.layers == 0 || args.passes == 0 {
            return Err("calques et passes doivent être supérieurs à zéro".to_string());
        }
        if u64::from(args.width) * u64::from(args.height) > MAX_PIXELS {
            return Err(format!(
                "surface trop grande : {} pixels (maximum {MAX_PIXELS})",
                u64::from(args.width) * u64::from(args.height)
            ));
        }
        Ok(args)
    }
}

fn main() -> ExitCode {
    let args = match Args::parse() {
        Ok(args) => args,
        Err(message) => {
            eprintln!("compose_bench : {message}");
            return ExitCode::from(2);
        }
    };

    let document = match build_document(args.width, args.height, args.layers) {
        Ok(document) => document,
        Err(message) => {
            eprintln!("compose_bench : {message}");
            return ExitCode::from(2);
        }
    };

    println!(
        "Pixelity — composition {} calques {}×{} ({} passes, cache vidé entre chaque)",
        args.layers, args.width, args.height, args.passes
    );

    let request = RenderRequest {
        viewport: Viewport::fit(args.width, args.height, args.width, args.height),
        dirty: Vec::new(),
    };
    let mut renderer = CpuRenderer::new();
    let expected = args.width as usize * args.height as usize * 4;
    let mut samples = Vec::with_capacity(args.passes as usize);

    for pass in 0..args.passes {
        // Cache froid : chaque passe compose réellement toutes les tuiles.
        renderer.reset(document.revision);
        let started = Instant::now();
        let frame = match renderer.render_viewport(&document, &request) {
            Ok(frame) => frame,
            Err(error) => {
                eprintln!("compose_bench : rendu impossible : {error}");
                return ExitCode::FAILURE;
            }
        };
        let elapsed = started.elapsed().as_secs_f64() * 1_000.0;
        if frame.pixels.len() != expected {
            eprintln!(
                "compose_bench : frame de {} octets au lieu de {expected}",
                frame.pixels.len()
            );
            return ExitCode::FAILURE;
        }
        let center =
            ((args.height as usize / 2) * args.width as usize + args.width as usize / 2) * 4;
        let alpha = frame.pixels.get(center + 3).copied().unwrap_or(0);
        if alpha == 0 {
            eprintln!("compose_bench : frame centrale transparente, composition suspecte");
            return ExitCode::FAILURE;
        }
        println!("  passe {:>2} : {:>8.2} ms", pass + 1, elapsed);
        samples.push(elapsed);
    }

    samples.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let minimum = samples.first().copied().unwrap_or(0.0);
    let maximum = samples.last().copied().unwrap_or(0.0);
    let median = if samples.is_empty() {
        0.0
    } else if samples.len() % 2 == 1 {
        samples[samples.len() / 2]
    } else {
        let middle = samples.len() / 2;
        (samples[middle - 1] + samples[middle]) / 2.0
    };

    println!(
        "  min {minimum:.2} ms | médiane {median:.2} ms | max {maximum:.2} ms | budget {:.0} ms",
        args.budget_ms
    );

    if median > args.budget_ms {
        eprintln!(
            "compose_bench : budget dépassé (médiane {median:.2} ms > {:.0} ms)",
            args.budget_ms
        );
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}

/// Grille pleine d'une couleur, remplie tuile par tuile sans passer par une
/// fermeture par pixel (le coût de mise en place ne doit pas polluer la mesure).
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

fn build_document(width: u32, height: u32, count: u32) -> Result<DocModel, String> {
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

    let mut layers = Vec::with_capacity(count as usize);
    let mut content = ContentMap::new();
    for index in 0..count {
        let (color, blend) = PALETTE[index as usize % PALETTE.len()];
        let id = format!("layer-{index}");
        content.set_raster(id.as_str(), Arc::new(solid_grid(width, height, color)));
        let mut layer = Layer::new(id.as_str(), format!("Calque {index}"), LayerKind::Raster);
        layer.blend = blend.label().to_string();
        layer.opacity = if index % 3 == 0 { 0.85 } else { 1.0 };
        layers.push(layer);
    }
    Ok(DocModel::from_layers(width, height, &layers, &content, 1))
}
