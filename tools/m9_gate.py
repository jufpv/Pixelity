#!/usr/bin/env python3
"""Porte de seuils M9 : budget dépassé ou régression > 10 % = échec.

Compare un JSON de campagne (`tools/m9_bench.py`) à une référence
(`core/pixelity-bench/m9/baseline.json`) et vérifie :
  - pour chaque métrique budgétée (`budget` non nul, `enforced` vrai) :
    valeur <= budget ;
  - pour chaque métrique présente dans la référence :
    valeur <= référence × (1 + seuil de régression), seuil par défaut 10 % ;
  - aucune métrique de référence ne manque dans la campagne courante.

Exemples :
    python3 tools/m9_gate.py --current core/pixelity-bench/m9/target/m9-results.json
    python3 tools/m9_gate.py --scope m9 --current meilleur.json
    python3 tools/m9_gate.py --baseline autre-baseline.json --current mesures.json

Sort en code 1 si une vérification échoue, 0 sinon.
"""

from __future__ import annotations

import argparse
import json
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
DEFAULT_BASELINE = ROOT / "core" / "pixelity-bench" / "m9" / "baseline.json"
DEFAULT_CURRENT = ROOT / "core" / "pixelity-bench" / "m9" / "target" / "m9-results.json"


def load_scenarios(path: Path) -> tuple[list[dict], list[dict]]:
    payload = json.loads(path.read_text(encoding="utf-8"))
    scenarios = payload.get("scenarios")
    if not isinstance(scenarios, list):
        raise ValueError(f"{path} : clé 'scenarios' absente ou invalide")
    return scenarios, payload


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--baseline", type=Path, default=DEFAULT_BASELINE)
    parser.add_argument("--current", type=Path, default=DEFAULT_CURRENT)
    parser.add_argument(
        "--regression",
        type=float,
        default=0.10,
        help="seuil relatif de régression (défaut 0,10 = 10 %%)",
    )
    parser.add_argument(
        "--scope",
        choices=["all", "m9", "m8"],
        default="all",
        help="ne vérifie que les métriques de cette portée (défaut all)",
    )
    args = parser.parse_args()

    try:
        base_list, base_payload = load_scenarios(args.baseline)
        cur_list, cur_payload = load_scenarios(args.current)
    except (OSError, ValueError, json.JSONDecodeError) as error:
        print(f"m9_gate : {error}", file=sys.stderr)
        return 2

    base_host = base_payload.get("host", {})
    cur_host = cur_payload.get("host", {})
    if base_host and cur_host and (
        base_host.get("system") != cur_host.get("system")
        or base_host.get("machine") != cur_host.get("machine")
    ):
        print(
            "m9_gate : avertissement : hôte différent de la référence "
            f"({base_host.get('system')}/{base_host.get('machine')} → "
            f"{cur_host.get('system')}/{cur_host.get('machine')}) ; "
            "les régressions peuvent refléter la machine.",
            file=sys.stderr,
        )

    base_by_name = {metric["name"]: metric for metric in base_list}
    cur_by_name = {metric["name"]: metric for metric in cur_list}

    def in_scope(metric: dict) -> bool:
        return args.scope == "all" or metric.get("scope") == args.scope

    rows = []
    failures: list[str] = []
    for metric in cur_list:
        if not in_scope(metric):
            continue
        name = metric["name"]
        value = float(metric["value"])
        unit = metric.get("unit", "")
        budget = metric.get("budget")
        enforced = metric.get("enforced", True)
        statuses: list[str] = []

        if budget is not None and enforced and value > float(budget) + 1e-9:
            statuses.append("BUDGET")
            failures.append(
                f"budget dépassé : {name} = {value:.4f} {unit} > {float(budget):.4f} {unit}"
            )

        base_metric = base_by_name.get(name)
        if base_metric is None:
            regression_text = "nouveau"
        else:
            base_value = float(base_metric["value"])
            if base_value > 0.0:
                limit = base_value * (1.0 + args.regression)
                delta_pct = (value - base_value) / base_value * 100.0
                regression_text = f"{delta_pct:+.1f}%"
                if value > limit + 1e-9:
                    statuses.append("RÉGRESSION")
                    failures.append(
                        f"régression > {args.regression * 100:.0f} % : {name} = "
                        f"{value:.4f} > {limit:.4f} (référence {base_value:.4f}, {delta_pct:+.1f}%)"
                    )
            else:
                regression_text = "n/a (base=0)"
        rows.append(
            (
                name,
                value,
                unit,
                "-" if budget is None else f"{float(budget):.3f}",
                "-" if base_metric is None else f"{float(base_metric['value']):.4f}",
                regression_text,
                "OK" if not statuses else "+".join(statuses),
            )
        )

    for base_metric in base_list:
        if not in_scope(base_metric):
            continue
        name = base_metric["name"]
        if name not in cur_by_name:
            failures.append(f"métrique absente de la campagne courante : {name}")

    print(
        f"{'scénario':<40} {'valeur':>10} {'unité':>6} {'budget':>10} "
        f"{'référence':>10} {'delta':>10}  statut"
    )
    for name, value, unit, budget, reference, delta, status in rows:
        print(
            f"{name:<40} {value:>10.3f} {unit:>6} {budget:>10} "
            f"{reference:>10} {delta:>10}  {status}"
        )

    selected_count = len(rows)
    print(
        f"\n{selected_count} métrique(s) vérifiée(s) "
        f"(portée {args.scope}, seuil régression {args.regression * 100:.0f} %) : "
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
