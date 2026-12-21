//! Mesure la latence de commande du cœur, sans interface.
//!
//! ```bash
//! cargo run -p pixelity-bench --bin latency -- 1000 3
//! ```
//!
//! Arguments : nombre de commandes par série (défaut 1000), nombre de séries
//! (défaut 3). Sort en erreur si la médiane des p95 dépasse 16 ms.

use std::process::ExitCode;

use pixelity_bench::{measure_dispatch_series, median_p95};

fn main() -> ExitCode {
    let count = std::env::args()
        .nth(1)
        .and_then(|value| value.parse::<usize>().ok())
        .unwrap_or(1000);
    let series = std::env::args()
        .nth(2)
        .and_then(|value| value.parse::<usize>().ok())
        .unwrap_or(3);

    let results = measure_dispatch_series(count, series);
    for (index, stats) in results.iter().enumerate() {
        println!(
            "série {} : commandes={} p50={} µs p95={} µs p99={} µs max={} µs",
            index + 1,
            stats.samples,
            stats.p50_us,
            stats.p95_us,
            stats.p99_us,
            stats.max_us
        );
    }
    let median = median_p95(&results);
    println!("médiane p95 = {median} µs (seuil 16 000 µs)");
    if median < 16_000 {
        ExitCode::SUCCESS
    } else {
        eprintln!("échec : la médiane des p95 dépasse le budget de 16 ms");
        ExitCode::FAILURE
    }
}
