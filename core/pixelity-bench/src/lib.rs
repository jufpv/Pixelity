//! Outils de mesure du cœur Pixelity.
//!
//! M2 mesure la latence d'application des commandes et de publication des
//! instantanés, sans interface. Les benchmarks de rendu (criterion) arrivent
//! avec le moteur en M3.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

use std::time::{Duration, Instant};

use pixelity_app::{SessionActor, SessionCommand};

/// Nombre de commandes d'échauffement ignorées avant chaque campagne.
pub const WARMUP: usize = 100;

/// Statistiques de latence, en microsecondes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LatencyStats {
    /// Nombre d'échantillons.
    pub samples: usize,
    /// Médiane.
    pub p50_us: u64,
    /// 95e centile.
    pub p95_us: u64,
    /// 99e centile.
    pub p99_us: u64,
    /// Maximum observé.
    pub max_us: u64,
}

impl LatencyStats {
    /// Calcule les centiles d'une série de mesures.
    pub fn from_durations(mut samples: Vec<Duration>) -> Self {
        samples.sort();
        let at = |percent: usize| -> u64 {
            if samples.is_empty() {
                return 0;
            }
            let index = (samples.len() * percent / 100).min(samples.len() - 1);
            samples[index].as_micros() as u64
        };
        Self {
            samples: samples.len(),
            p50_us: at(50),
            p95_us: at(95),
            p99_us: at(99),
            max_us: samples.last().map_or(0, |value| value.as_micros() as u64),
        }
    }
}

/// Médiane des p95 d'une campagne multi-séries.
pub fn median_p95(series: &[LatencyStats]) -> u64 {
    let mut values: Vec<u64> = series.iter().map(|stats| stats.p95_us).collect();
    if values.is_empty() {
        return 0;
    }
    values.sort_unstable();
    values[values.len() / 2]
}

/// Alterne trois commandes légères représentatives de l'interface.
fn command_for(index: usize) -> SessionCommand {
    match index % 3 {
        0 => SessionCommand::ToggleSnap,
        1 => SessionCommand::ToggleGrid,
        _ => SessionCommand::ToggleRulers,
    }
}

/// Mesure une série de `count` allers-retours de commande sur un acteur réel.
pub fn measure_dispatch(count: usize) -> LatencyStats {
    measure_dispatch_series(count, 1)
        .into_iter()
        .next()
        .unwrap_or(LatencyStats {
            samples: 0,
            p50_us: 0,
            p95_us: 0,
            p99_us: 0,
            max_us: 0,
        })
}

/// Mesure `series` séries de `count` commandes, après `WARMUP` commandes
/// d'échauffement non mesurées.
pub fn measure_dispatch_series(count: usize, series: usize) -> Vec<LatencyStats> {
    let mut actor = SessionActor::spawn(|_| {}).expect("acteur de mesure");
    for index in 0..WARMUP {
        let _ = actor.dispatch(command_for(index));
    }

    let mut results = Vec::with_capacity(series.max(1));
    for _ in 0..series.max(1) {
        let mut samples = Vec::with_capacity(count);
        for index in 0..count {
            let start = Instant::now();
            let result = actor.dispatch(command_for(index));
            samples.push(start.elapsed());
            if result.is_err() {
                break;
            }
        }
        results.push(LatencyStats::from_durations(samples));
    }
    actor.shutdown();
    results
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn centiles_stables() {
        let stats = LatencyStats::from_durations(vec![
            Duration::from_micros(10),
            Duration::from_micros(20),
            Duration::from_micros(30),
            Duration::from_micros(40),
            Duration::from_micros(100),
        ]);
        assert_eq!(stats.samples, 5);
        assert_eq!(stats.p50_us, 30);
        assert_eq!(stats.p95_us, 100);
        assert_eq!(stats.max_us, 100);
    }

    #[test]
    fn mesure_reelle_sous_budget() {
        let stats = measure_dispatch(100);
        assert_eq!(stats.samples, 100);
        assert!(stats.p95_us < 16_000, "p95 = {} µs", stats.p95_us);
    }

    #[test]
    fn series_multiples_et_mediane() {
        let series = measure_dispatch_series(20, 3);
        assert_eq!(series.len(), 3);
        assert!(series.iter().all(|stats| stats.samples == 20));
        let median = median_p95(&series);
        assert!(series.iter().any(|stats| stats.p95_us == median));
        assert!(median < 16_000);
    }
}
