//! Mesure la latence de commande du cœur, sans interface.
//!
//! ```bash
//! cargo run -p imagin-bench --bin latency -- 1000
//! ```

use std::process::ExitCode;

fn main() -> ExitCode {
    let count = std::env::args()
        .nth(1)
        .and_then(|value| value.parse::<usize>().ok())
        .unwrap_or(1000);
    let stats = imagin_bench::measure_dispatch(count);
    println!(
        "commandes={} p50={} µs p95={} µs p99={} µs max={} µs",
        stats.samples, stats.p50_us, stats.p95_us, stats.p99_us, stats.max_us
    );
    if stats.p95_us < 16_000 {
        ExitCode::SUCCESS
    } else {
        eprintln!("échec : p95 dépasse le budget de 16 ms");
        ExitCode::FAILURE
    }
}
