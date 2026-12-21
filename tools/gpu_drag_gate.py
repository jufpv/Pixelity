#!/usr/bin/env python3
"""Porte de seuils M9 — fluidité des déplacements de calques GPU vs CPU.

Lit le JSON produit par `core/pixelity-bench/gpu_drag` (`gpu_drag_bench --json`)
et vérifie, pour chaque cas GPU :
  - p95 <= budget GPU (`--gpu-p95-ms`, défaut 16,67 ms = 60 fps) ;
  - le cas CPU apparié (même viewport, même taille de calque) existe ;
  - gain GPU vs CPU = p95_cpu / p95_gpu >= `--min-speedup` (défaut 1,0).

Un JSON `status: "skipped_gpu_unavailable"` (machine sans adaptateur GPU) est
accepté avec code 0 sauf si `--require-gpu` est passé.

Exemple :
    python3 tools/gpu_drag_gate.py \
        --current core/pixelity-bench/gpu_drag/results-host.json

Sort en code 1 si un seuil n'est pas tenu, 0 sinon (ou en cas de skip GPU).
"""

from __future__ import annotations

import argparse
import json
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
DEFAULT_CURRENT = ROOT / "core" / "pixelity-bench" / "gpu_drag" / "results-host.json"


def case_key(case: dict) -> tuple[int, int, int, int]:
    return (
        int(case["viewport_width"]),
        int(case["viewport_height"]),
        int(case["layer_width"]),
        int(case["layer_height"]),
    )


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--current", type=Path, default=DEFAULT_CURRENT)
    parser.add_argument(
        "--gpu-p95-ms",
        type=float,
        default=16.67,
        help="budget de latence GPU p95 par échantillon en ms (défaut 16,67 = 60 fps)",
    )
    parser.add_argument(
        "--min-speedup",
        type=float,
        default=1.0,
        help="gain minimal CPU/GPU sur p95 (défaut 1,0 = GPU au moins aussi rapide)",
    )
    parser.add_argument(
        "--require-gpu",
        action="store_true",
        help="échoue si la campagne a été ignorée faute d'adaptateur GPU",
    )
    args = parser.parse_args()

    try:
        payload = json.loads(args.current.read_text(encoding="utf-8"))
    except (OSError, json.JSONDecodeError) as error:
        print(f"gpu_drag_gate : {error}", file=sys.stderr)
        return 2

    status = payload.get("status")
    if status == "skipped_gpu_unavailable":
        message = payload.get("reason", "aucun adaptateur GPU")
        if args.require_gpu:
            print(f"gpu_drag_gate : ÉCHEC — campagne ignorée (GPU indisponible : {message})")
            return 1
        print(f"gpu_drag_gate : campagne ignorée (GPU indisponible : {message}) — OK (skip).")
        return 0
    if status != "ok":
        print(f"gpu_drag_gate : statut inattendu : {status!r}", file=sys.stderr)
        return 2

    cases = payload.get("cases")
    if not isinstance(cases, list) or not cases:
        print("gpu_drag_gate : aucun cas dans le JSON", file=sys.stderr)
        return 2

    by_renderer: dict[str, dict[tuple[int, int, int, int], dict]] = {"gpu": {}, "cpu": {}}
    for case in cases:
        renderer = case.get("renderer")
        if renderer in by_renderer:
            by_renderer[renderer][case_key(case)] = case

    if not by_renderer["gpu"]:
        print("gpu_drag_gate : aucun cas GPU dans le JSON", file=sys.stderr)
        return 2

    failures: list[str] = []
    rows: list[tuple[str, float, float, float, str]] = []
    for key, gpu in sorted(by_renderer["gpu"].items()):
        viewport_w, viewport_h, layer_w, layer_h = key
        label = f"{viewport_w}x{viewport_h}/{layer_w}x{layer_h}"
        gpu_p95 = float(gpu["p95_ms"])
        cpu = by_renderer["cpu"].get(key)
        statuses: list[str] = []
        if gpu_p95 > args.gpu_p95_ms + 1e-9:
            statuses.append("BUDGET")
            failures.append(
                f"budget GPU dépassé : {label} p95 = {gpu_p95:.3f} ms > {args.gpu_p95_ms:.3f} ms"
            )
        if cpu is None:
            statuses.append("CPU MANQUANT")
            failures.append(f"cas CPU apparié manquant : {label}")
            cpu_p95 = float("nan")
            speedup = float("nan")
        else:
            cpu_p95 = float(cpu["p95_ms"])
            speedup = cpu_p95 / gpu_p95 if gpu_p95 > 0.0 else float("inf")
            if speedup < args.min_speedup - 1e-9:
                statuses.append("GAIN")
                failures.append(
                    f"gain insuffisant : {label} CPU/GPU = {speedup:.2f}× < {args.min_speedup:.2f}×"
                )
        rows.append(
            (
                label,
                gpu_p95,
                cpu_p95,
                speedup,
                "OK" if not statuses else "+".join(statuses),
            )
        )

    print(
        f"{'cas (viewport/calque)':<28} {'GPU p95 ms':>10} {'CPU p95 ms':>10} "
        f"{'gain':>8}  statut"
    )
    for label, gpu_p95, cpu_p95, speedup, status_text in rows:
        print(
            f"{label:<28} {gpu_p95:>10.3f} {cpu_p95:>10.3f} {speedup:>7.2f}×  {status_text}"
        )

    print(
        f"\n{len(rows)} cas GPU vérifié(s) "
        f"(budget p95 {args.gpu_p95_ms:.2f} ms, gain minimal {args.min_speedup:.2f}×) : "
        f"{len(failures)} échec(s)."
    )
    if failures:
        print("Échecs :")
        for failure in failures:
            print(f"  - {failure}")
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
