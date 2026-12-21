#!/usr/bin/env python3
"""Orchestrateur de la campagne hôte M9 de Pixelity.

Construit le binaire autonome `core/pixelity-bench/m9` en release, exécute la
campagne en processus, ajoute le pic RSS isolé du scénario `memory24` et le
temps de démarrage « cold-ish » en processus neuf, puis écrit un JSON unique.

Exemples :
    python3 tools/m9_bench.py
    python3 tools/m9_bench.py --output core/pixelity-bench/m9/target/m9-results.json
    python3 tools/m9_gate.py --baseline core/pixelity-bench/m9/baseline.json \
        --current core/pixelity-bench/m9/target/m9-results.json

Limite : mesures hôte (macOS/Linux, release) uniquement ; la tablette Android
réelle, le pont FFI/Flutter, le GPU et le démarrage applicatif complet restent
à instrumenter séparément.
"""

from __future__ import annotations

import argparse
import json
import platform
import re
import statistics
import subprocess
import sys
import tempfile
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
DEFAULT_MANIFEST = ROOT / "core" / "pixelity-bench" / "m9" / "Cargo.toml"
DEFAULT_OUTPUT = ROOT / "core" / "pixelity-bench" / "m9" / "target" / "m9-results.json"
MEMORY_BUDGET_MIB = 1536.0  # 1,5 Go = 1,5 GiB
COLD_BUDGET_MS = 1200.0


def run_checked(cmd: list[str], **kwargs) -> subprocess.CompletedProcess:
    proc = subprocess.run(cmd, text=True, **kwargs)
    if proc.returncode != 0:
        if proc.stdout:
            print(proc.stdout, file=sys.stderr, end="")
        if proc.stderr:
            print(proc.stderr, file=sys.stderr, end="")
        raise RuntimeError(f"commande en échec ({proc.returncode}) : {' '.join(cmd)}")
    return proc


def host_info() -> dict:
    info = {
        "system": platform.system(),
        "release": platform.release(),
        "machine": platform.machine(),
        "python": platform.python_version(),
    }
    if platform.system() == "Darwin":
        try:
            cpu = subprocess.check_output(
                ["sysctl", "-n", "machdep.cpu.brand_string"], text=True
            ).strip()
            info["cpu"] = cpu
        except Exception:
            pass
    elif platform.system() == "Linux":
        try:
            info["cpu"] = platform.processor() or "inconnu"
        except Exception:
            pass
    return info


def parse_peak_rss(proc: subprocess.CompletedProcess, system: str) -> float:
    """Renvoie le pic RSS du processus enfant en MiB depuis /usr/bin/time."""
    text = (proc.stderr or "") + "\n" + (proc.stdout or "")
    if system == "Darwin":
        match = re.search(r"(\d+)\s+maximum resident set size", text)
        if match:
            return int(match.group(1)) / (1024.0 * 1024.0)
    else:
        match = re.search(r"Maximum resident set size \(kbytes\):\s*(\d+)", text)
        if match:
            return int(match.group(1)) * 1024.0 / (1024.0 * 1024.0)
    raise RuntimeError(
        "impossible de lire le pic RSS depuis /usr/bin/time (installer time ou vérifier le format)"
    )


def metric_from_samples(
    name: str,
    scope: str,
    unit: str,
    stat: str,
    samples: list[float],
    budget: float | None,
    enforced: bool,
    details: str,
) -> dict:
    ordered = sorted(samples)
    value = statistics.median(ordered)
    median = value
    p95_index = max(0, min(len(ordered) - 1, (len(ordered) * 95 + 99) // 100 - 1))
    p95 = ordered[p95_index] if ordered else 0.0
    metric = {
        "name": name,
        "scope": scope,
        "unit": unit,
        "stat": stat,
        "value": round(value, 4),
        "budget": budget,
        "enforced": enforced,
        "samples": len(ordered),
        "min": round(ordered[0], 4) if ordered else 0.0,
        "median": round(median, 4),
        "p95": round(p95, 4),
        "max": round(ordered[-1], 4) if ordered else 0.0,
        "details": details,
        "ok": budget is None or value <= budget,
    }
    return metric


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--manifest", type=Path, default=DEFAULT_MANIFEST)
    parser.add_argument("--bin", type=Path, default=None)
    parser.add_argument("--skip-build", action="store_true")
    parser.add_argument("--output", type=Path, default=DEFAULT_OUTPUT)
    parser.add_argument("--passes", type=int, default=None)
    parser.add_argument("--warmup", type=int, default=None)
    parser.add_argument("--preview-ticks", type=int, default=None)
    parser.add_argument("--frames", type=int, default=None)
    parser.add_argument("--cold-runs", type=int, default=3)
    args = parser.parse_args()

    manifest = args.manifest.resolve()
    bin_path = (
        args.bin.resolve()
        if args.bin
        else manifest.parent / "target" / "release" / "m9_bench"
    )
    if not args.skip_build:
        print(f"[build] cargo build --release --bin m9_bench ({manifest})", file=sys.stderr)
        run_checked(
            [
                "cargo",
                "build",
                "--manifest-path",
                str(manifest),
                "--release",
                "--bin",
                "m9_bench",
            ]
        )
    if not bin_path.exists():
        print(f"binaire introuvable : {bin_path}", file=sys.stderr)
        return 2

    forward: list[str] = []
    for option, value in [
        ("--passes", args.passes),
        ("--warmup", args.warmup),
        ("--preview-ticks", args.preview_ticks),
        ("--frames", args.frames),
    ]:
        if value is not None:
            forward.extend([option, str(value)])

    with tempfile.TemporaryDirectory(prefix="pixelity-m9-") as temp_dir:
        temp = Path(temp_dir)
        main_json = temp / "main.json"
        print("[campagne] scénarios en processus…", file=sys.stderr)
        proc = run_checked(
            [str(bin_path), "--json", str(main_json), *forward],
            capture_output=True,
        )
        if proc.stdout:
            print(proc.stdout, end="")
        data = json.loads(main_json.read_text(encoding="utf-8"))

        # --- Mémoire 24 MP / 8 calques : processus isolé + /usr/bin/time ---
        system = platform.system()
        mem_json = temp / "memory.json"
        time_flag = "-l" if system == "Darwin" else "-v"
        print("[mémoire] pic RSS isolé memory24…", file=sys.stderr)
        mem_proc = run_checked(
            [
                "/usr/bin/time",
                time_flag,
                str(bin_path),
                "--only",
                "memory24",
                "--json",
                str(mem_json),
            ],
            capture_output=True,
        )
        peak_mib = parse_peak_rss(mem_proc, system)
        mem_data = json.loads(mem_json.read_text(encoding="utf-8"))
        scenarios = data.setdefault("scenarios", [])
        source_metrics = [
            metric
            for metric in mem_data.get("scenarios", [])
            if metric.get("name") == "memory24/source_bytes"
        ]
        scenarios.extend(source_metrics)
        scenarios.append(
            {
                "name": "memory24/peak_rss",
                "scope": "m9",
                "unit": "MiB",
                "stat": "peak",
                "value": round(peak_mib, 4),
                "budget": MEMORY_BUDGET_MIB,
                "enforced": True,
                "samples": 1,
                "min": round(peak_mib, 4),
                "median": round(peak_mib, 4),
                "p95": round(peak_mib, 4),
                "max": round(peak_mib, 4),
                "details": (
                    "pic RSS du processus isolé (8 calques pleins 6000×4000 + frame ajustée "
                    "1600×1200), mesuré par /usr/bin/time"
                ),
                "ok": peak_mib <= MEMORY_BUDGET_MIB,
            }
        )

        # --- Cold-ish : fixture JPEG 12 MP + processus neuf ---
        fixture = temp / "fixture-12mp.jpg"
        print("[cold] fixture JPEG 12 MP et sondes en processus neuf…", file=sys.stderr)
        run_checked([str(bin_path), "--write-fixture", str(fixture)], capture_output=True)
        fixture_bytes = fixture.stat().st_size
        walls: list[float] = []
        internals: list[float] = []
        opens: list[float] = []
        reads: list[float] = []
        for _ in range(max(1, args.cold_runs)):
            started = time.perf_counter()
            probe = run_checked(
                [str(bin_path), "--cold-probe", str(fixture)],
                capture_output=True,
            )
            wall_ms = (time.perf_counter() - started) * 1000.0
            lines = [line for line in probe.stdout.splitlines() if line.strip()]
            if not lines:
                raise RuntimeError("sonde cold : sortie JSON absente")
            payload = json.loads(lines[-1])
            walls.append(wall_ms)
            internals.append(float(payload["internal_ms"]))
            opens.append(float(payload["open_ms"]))
            reads.append(float(payload["read_ms"]))
        cold_metric = metric_from_samples(
            "cold/start_wall",
            "m9",
            "ms",
            "median",
            walls,
            COLD_BUDGET_MS,
            True,
            (
                f"processus neuf : spawn + lecture {statistics.median(reads):.2f} ms + "
                f"décodage/tuiles/première frame {statistics.median(opens):.2f} ms "
                f"(total interne {statistics.median(internals):.2f} ms), "
                f"fixture JPEG {fixture_bytes} octets, {len(walls)} lancements"
            ),
        )
        scenarios.append(cold_metric)

    data["tool"] = "m9_bench"
    data["schema"] = 1
    data["host"] = host_info()
    args.output.parent.mkdir(parents=True, exist_ok=True)
    args.output.write_text(json.dumps(data, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")

    print()
    print(f"{'scénario':<40} {'valeur':>10} {'unité':>6} {'budget':>10} {'marge':>9}  statut")
    for metric in data["scenarios"]:
        value = float(metric["value"])
        budget = metric.get("budget")
        if budget is None:
            budget_text = "-"
            margin_text = "-"
            status = "info"
        else:
            budget_text = f"{float(budget):.3f}"
            margin_text = f"{(float(budget) - value) / float(budget) * 100:.1f}%"
            status = "OK" if value <= float(budget) else "DÉPASSEMENT"
        print(
            f"{metric['name']:<40} {value:>10.3f} {metric['unit']:>6} "
            f"{budget_text:>10} {margin_text:>9}  {status}"
        )
    print(f"\nJSON écrit : {args.output}")
    return 0


if __name__ == "__main__":
    try:
        sys.exit(main())
    except RuntimeError as error:
        print(f"m9_bench : {error}", file=sys.stderr)
        sys.exit(1)
