//! Outils de mesure du cœur ImagIN.
//!
//! M2 mesure la latence d'application des commandes et de publication des
//! instantanés, sans interface. Les benchmarks de rendu (criterion) arrivent
//! avec le moteur en M3.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

use std::time::{Duration, Instant};

use imagin_app::{SessionActor, SessionCommand};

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

/// Mesure `count` allers-retours de commande sur un acteur réel.
pub fn measure_dispatch(count: usize) -> LatencyStats {
    let mut actor = SessionActor::spawn(|_| {});
    let mut samples = Vec::with_capacity(count);
    for _ in 0..count {
        let start = Instant::now();
        let result = actor.dispatch(SessionCommand::ToggleSnap);
        samples.push(start.elapsed());
        if result.is_err() {
            break;
        }
    }
    actor.shutdown();
    LatencyStats::from_durations(samples)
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
    fn serie_vide_renvoie_des_zeros() {
        let stats = LatencyStats::from_durations(Vec::new());
        assert_eq!(
            stats,
            LatencyStats {
                samples: 0,
                p50_us: 0,
                p95_us: 0,
                p99_us: 0,
                max_us: 0,
            }
        );
    }

    #[test]
    fn un_seul_echantillon_alimente_tous_les_centiles() {
        let stats = LatencyStats::from_durations(vec![Duration::from_micros(42)]);
        assert_eq!(stats.samples, 1);
        assert_eq!(stats.p50_us, 42);
        assert_eq!(stats.p95_us, 42);
        assert_eq!(stats.p99_us, 42);
        assert_eq!(stats.max_us, 42);
    }

    #[test]
    fn centiles_sur_cent_valeurs_triees() {
        let samples = (1..=100).map(Duration::from_micros).collect();
        let stats = LatencyStats::from_durations(samples);
        assert_eq!(stats.samples, 100);
        assert_eq!(stats.p50_us, 51);
        assert_eq!(stats.p95_us, 96);
        assert_eq!(stats.p99_us, 100);
        assert_eq!(stats.max_us, 100);
    }

    #[test]
    fn mesure_nulle_ne_bloque_pas() {
        let stats = measure_dispatch(0);
        assert_eq!(stats.samples, 0);
        assert_eq!(stats.max_us, 0);
    }
}
