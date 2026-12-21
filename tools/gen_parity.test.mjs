import test from "node:test";
import assert from "node:assert/strict";
import { mkdtempSync, mkdirSync, writeFileSync, readFileSync, rmSync } from "node:fs";
import { spawnSync } from "node:child_process";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";
import {
  DEFAULT_ROOT,
  BEGIN_MARKER,
  END_MARKER,
  parseFeatures,
  parsePlanBudgets,
  buildParity,
  checkParity,
  writeParity,
} from "./gen_parity.mjs";

const HERE = path.dirname(fileURLToPath(import.meta.url));
const SCRIPT = path.join(HERE, "gen_parity.mjs");

test("parseFeatures compte les 146 lignes et 141 hors HORS", () => {
  const features = parseFeatures(DEFAULT_ROOT);
  assert.equal(features.counts.total, 146);
  assert.equal(features.counts.active, 141);
  assert.equal(features.counts.hors, 5);
  assert.deepEqual(features.counts.byPriority, { MVP: 25, V1: 70, V2: 46, HORS: 5 });
  assert.equal(features.byDomain.get(12).active, 14, "les IDs UI-xx à 2 lettres sont comptés");
  assert.equal(features.byId.get("PLT-06").priority, "V2");
});

test("parsePlanBudgets extrait les 10 lignes du PLAN §6", () => {
  const budgets = parsePlanBudgets(DEFAULT_ROOT);
  assert.equal(budgets.length, 10);
  const scenarios = budgets.map((b) => b.scenario).join("\n");
  for (const expected of [
    "Ouverture 12 MP",
    "Pan/zoom",
    "Trait de pinceau",
    "Slider de réglage",
    "réglage pleine résolution",
    "Composition 8 calques",
    "Export JPEG",
    "Mémoire",
    "Taille APK",
    "Cold start",
  ]) {
    assert.match(scenarios, new RegExp(expected));
  }
});

test("le rapport généré est complet, daté, compté et démarqué", () => {
  const report = buildParity(DEFAULT_ROOT);
  assert.ok(report.startsWith("# Tableau de bord de parité"));
  assert.ok(report.includes(BEGIN_MARKER));
  assert.ok(report.includes(END_MARKER));
  assert.ok(report.indexOf(BEGIN_MARKER) < report.indexOf(END_MARKER));
  assert.match(report, /Date \| 2026-12-16/);
  assert.match(report, /\*\*146\*\* lignes : 25 MVP, 70 V1, 46 V2, 5 HORS ; \*\*141\*\* fonctions hors HORS/);
  assert.match(report, /\*\*48 \/ 141\*\*/);
  assert.match(report, /M9 — Parité, performance, finition/);
  assert.match(report, /feature Cargo `gpu` \*\*opt-in\*\*|Feature Cargo `gpu` opt-in/);
  assert.match(report, /halo/i);
  assert.match(report, /effets? tuil/i);
  assert.match(report, /repair/i);
  assert.match(report, /Accessibilité/i);
  assert.match(report, /FR\/EN/);
  assert.match(report, /Android/);
  for (const scenario of parsePlanBudgets(DEFAULT_ROOT)) {
    assert.ok(report.includes(scenario.scenario.replace(/\|/g, "\\|")), `budget manquant : ${scenario.scenario}`);
  }
  assert.match(report, /10 \/ 10 rendues/);
  for (let n = 1; n <= 12; n += 1) {
    assert.match(report, new RegExp(`\\| ${n} \\| `), `parcours ${n} manquant`);
  }
  assert.ok(report.includes("Détail complet des métriques"), "table baseline complète attendue");
  const metrics = JSON.parse(
    readFileSync(path.join(DEFAULT_ROOT, "core", "pixelity-bench", "m9", "baseline.json"), "utf8"),
  ).scenarios;
  for (const metric of metrics) {
    assert.ok(report.includes(`| ${metric.name} |`), `métrique baseline manquante : ${metric.name}`);
  }
  const lines = report.split("\n");
  assert.equal(lines.at(-1), "");
  assert.ok(lines.length > 150);
});

test("--check détecte la synchronisation et la dérive", () => {
  const result = spawnSync(process.execPath, [SCRIPT, "--check"], {
    cwd: DEFAULT_ROOT,
    encoding: "utf8",
  });
  assert.equal(result.status, 0, result.stderr);
  assert.match(result.stdout, /synchronisé/);

  const tmp = mkdtempSync(path.join(os.tmpdir(), "pixelity-parity-"));
  try {
    const out = path.join(tmp, "PARITY.md");
    writeParity(DEFAULT_ROOT, out);
    assert.equal(checkParity(DEFAULT_ROOT, out).ok, true);
    writeFileSync(out, `${readFileSync(out, "utf8")}\n<!-- dérive -->\n`, "utf8");
    const drift = checkParity(DEFAULT_ROOT, out);
    assert.equal(drift.ok, false);
    assert.match(drift.message, /désynchronisé/);
    const cli = spawnSync(process.execPath, [SCRIPT, "--check", "--out", out], {
      cwd: DEFAULT_ROOT,
      encoding: "utf8",
    });
    assert.equal(cli.status, 1);
    assert.match(cli.stderr, /désynchronisé/);
  } finally {
    rmSync(tmp, { recursive: true, force: true });
  }
});

test("les compteurs sont calculés depuis un dépôt fixture (pas codés en dur)", () => {
  const tmp = mkdtempSync(path.join(os.tmpdir(), "pixelity-parity-fixture-"));
  try {
    mkdirSync(path.join(tmp, "docs"), { recursive: true });
    mkdirSync(path.join(tmp, "tools"), { recursive: true });
    writeFileSync(
      path.join(tmp, "docs", "FEATURES.md"),
      [
        "# Fixture",
        "",
        "## 1. Domaine A",
        "",
        "| ID | Fonction | Source | Cible | Prio | Notes |",
        "|---|---|---|---|---|---|",
        "| AAA-01 | Un | O | Android | MVP | |",
        "| AAA-02 | Deux | O | Android | V1 | |",
        "| AAA-03 | Trois | O | — | HORS | |",
        "",
        "## 2. Domaine B",
        "",
        "| ID | Fonction | Source | Cible | Prio | Notes |",
        "|---|---|---|---|---|---|",
        "| BBB-01 | Quatre | O | Android | V2 | |",
        "",
      ].join("\n"),
      "utf8",
    );
    writeFileSync(
      path.join(tmp, "docs", "PLAN.md"),
      [
        "# Plan",
        "",
        "## 6. Budget de performance",
        "",
        "| Scénario | Cible |",
        "|---|---|",
        "| Ouverture test | ≤ 1 s |",
        "| Cold start | ≤ 2 s |",
        "",
        "---",
        "",
        "## 7. Autre",
        "",
      ].join("\n"),
      "utf8",
    );
    writeFileSync(
      path.join(tmp, "docs", "M9.md"),
      "# M9\n\n- **Statut** : 🟡 fixture\n",
      "utf8",
    );
    const status = {
      schema: 1,
      date: "2099-01-02",
      milestone: "M9 — fixture",
      status: "🟡 fixture",
      base_note: "fixture",
      validated: { "AAA-01": "M4" },
      domain_comments: { "1": "commentaire fixture" },
      paths: Array.from({ length: 12 }, (_, i) => ({
        n: i + 1,
        name: `Parcours ${i + 1}`,
        state: "🟡",
        duration: "",
        notes: "note fixture",
      })),
      facts: ["Fait fixture"],
      open_gaps: ["Écart fixture"],
      limits: ["Limite fixture"],
      legacy_notes: ["Historique fixture"],
    };
    writeFileSync(path.join(tmp, "tools", "parity_status.json"), JSON.stringify(status), "utf8");
    const report = buildParity(tmp);
    assert.match(report, /\*\*4\*\* lignes : 1 MVP, 1 V1, 1 V2, 1 HORS ; \*\*3\*\* fonctions hors HORS/);
    assert.match(report, /\*\*1 \/ 3\*\*/);
    assert.match(report, /Domaine A \| 2 \| 1 \| 1/);
    assert.match(report, /Domaine B \| 1 \| 0 \| 1/);
    assert.match(report, /Date \| 2099-01-02/);
    assert.match(report, /Ouverture test/);
    assert.match(report, /Cold start/);
    assert.match(report, /2 \/ 2 rendues/);
    assert.match(report, /Parcours 12/);
    assert.match(report, /Fait fixture/);
  } finally {
    rmSync(tmp, { recursive: true, force: true });
  }
});
