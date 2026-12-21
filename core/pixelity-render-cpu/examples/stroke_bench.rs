//! Mesure de latence d'un trait de pinceau (moteur pur, sans UI).
//!
//! ```sh
//! cargo run -p pixelity-render-cpu --release --example stroke_bench
//! cargo run -p pixelity-render-cpu --release --example stroke_bench -- 2048 40 240
//! ```
//!
//! Arguments optionnels : côté du document carré (2048), diamètre du pinceau
//! (40), nombre d'échantillons du trait (240, soit 2 s à 120 Hz). Le programme
//! mesure chaque `PaintStroke::update` (échantillonnage, espacement, touches,
//! écriture des tuiles) et vérifie que le p95 reste sous le budget de
//! **8,33 ms** (120 Hz) de la porte M4.

use std::process::ExitCode;
use std::time::Instant;

use pixelity_core::paint::{BrushSettings, PaintStroke, PointerSample};
use pixelity_core::{BlendMode, Rgba8, TileGrid};

/// Budget de référence M4 : 120 Hz (1000 / 120 ms).
const BUDGET_MS: f64 = 1000.0 / 120.0;

fn main() -> ExitCode {
    let mut side: u32 = 2048;
    let mut size: f32 = 40.0;
    let mut samples: usize = 240;
    let mut budget_ms = BUDGET_MS;
    let mut positional = Vec::new();
    let mut arguments = std::env::args().skip(1);
    while let Some(argument) = arguments.next() {
        if argument == "--budget-ms" {
            let Some(value) = arguments.next() else {
                eprintln!("stroke_bench : --budget-ms attend une valeur");
                return ExitCode::from(2);
            };
            match value.parse::<f64>() {
                Ok(value) if value.is_finite() && value > 0.0 => budget_ms = value,
                _ => {
                    eprintln!("stroke_bench : budget invalide : {value:?}");
                    return ExitCode::from(2);
                }
            }
            continue;
        }
        positional.push(argument);
    }
    if let Some(value) = positional.first() {
        match value.parse::<u32>() {
            Ok(value) if value > 0 => side = value,
            _ => {
                eprintln!("stroke_bench : côté invalide : {value:?}");
                return ExitCode::from(2);
            }
        }
    }
    if let Some(value) = positional.get(1) {
        match value.parse::<f32>() {
            Ok(value) if value.is_finite() && value > 0.0 => size = value,
            _ => {
                eprintln!("stroke_bench : diamètre invalide : {value:?}");
                return ExitCode::from(2);
            }
        }
    }
    if let Some(value) = positional.get(2) {
        match value.parse::<usize>() {
            Ok(value) if value >= 2 => samples = value,
            _ => {
                eprintln!("stroke_bench : nombre d'échantillons invalide : {value:?}");
                return ExitCode::from(2);
            }
        }
    }
    if positional.len() > 3 {
        eprintln!("stroke_bench : au plus 3 arguments positionnels (côté diamètre échantillons)");
        return ExitCode::from(2);
    }

    let base = TileGrid::new(side, side);
    let mut target = base.clone();
    let settings = BrushSettings {
        size,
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
    let mut stroke = PaintStroke::new(side, side, settings, color, None);

    // Trait diagonal en va-et-vient couvrant une large partie du canevas.
    let margin = side as f32 * 0.1;
    let span = side as f32 - 2.0 * margin;
    let sample_at = |index: usize| -> PointerSample {
        let t = index as f32 / (samples - 1) as f32;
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
    let _ = stroke.begin(first, &base, &mut target);

    let mut durations = Vec::with_capacity(samples - 1);
    let started_all = Instant::now();
    for index in 1..samples {
        let sample = sample_at(index);
        let start = Instant::now();
        let dirty = stroke.update(sample, &base, &mut target);
        let elapsed = start.elapsed().as_secs_f64() * 1000.0;
        durations.push(elapsed);
        let _ = dirty;
    }
    let _ = stroke.finish(&base, &mut target);
    let total = started_all.elapsed().as_secs_f64() * 1000.0;

    durations.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let at = |percent: usize| -> f64 {
        let index = (durations.len() * percent / 100).min(durations.len() - 1);
        durations[index]
    };
    let p50 = at(50);
    let p95 = at(95);
    let p99 = at(99);
    let max = durations.last().copied().unwrap_or(0.0);

    println!(
        "Pixelity — trait pinceau {side}², diamètre {size} px, {samples} échantillons ({} touches)",
        stroke.dabs()
    );
    println!(
        "  p50 {p50:.3} ms | p95 {p95:.3} ms | p99 {p99:.3} ms | max {max:.3} ms | total {total:.2} ms"
    );
    println!(
        "  budget : {budget_ms:.2} ms/échantillon — p95 {} ({}%)",
        if p95 <= budget_ms { "OK" } else { "DÉPASSÉ" },
        ((budget_ms - p95) / budget_ms * 100.0).round()
    );
    if p95 > budget_ms {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}
