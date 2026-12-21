#!/usr/bin/env node
/**
 * gen_parity — génère docs/PARITY.md à partir des sources du dépôt.
 *
 * Sources lues (aucune valeur de compteur n'est écrite en dur) :
 *   - docs/FEATURES.md              : inventaire, sections, priorités, HORS ;
 *   - tools/parity_status.json      : annotations de validation M4–M7, parcours,
 *                                     commentaires par domaine, faits/limites M9 ;
 *   - docs/PERFORMANCE.md           : les 10 budgets de performance ;
 *   - core/pixelity-bench/m9/baseline.json : campagne hôte M9 (mesures/statuts) ;
 *   - docs/M9.md                    : statut courant du jalon ;
 *   - annotations de tests / sources locales (wgpu, feature gpu active par défaut,
 *     halo, effets tuilés, tests Rust/Flutter, goldens) : tableau de preuves.
 *
 * Usage :
 *   node tools/gen_parity.mjs             # réécrit docs/PARITY.md
 *   node tools/gen_parity.mjs --check     # code 0 si docs/PARITY.md est synchronisé, 1 sinon
 *   node tools/gen_parity.mjs --root <dir> [--out <fichier>]
 *
 * Le fichier produit est encadré par BEGIN/END GENERATED PARITY et contient
 * toutes les informations utiles (y compris l'historique M6/M7/M8 préservé).
 */

import { existsSync, readFileSync, readdirSync, writeFileSync } from "node:fs";
import { execFileSync } from "node:child_process";
import path from "node:path";
import process from "node:process";
import { fileURLToPath } from "node:url";

const HERE = path.dirname(fileURLToPath(import.meta.url));
export const DEFAULT_ROOT = path.resolve(HERE, "..");

export const BEGIN_MARKER = "<!-- BEGIN GENERATED PARITY -->";
export const END_MARKER = "<!-- END GENERATED PARITY -->";

function readText(file) {
  return readFileSync(file, "utf8");
}

function readJson(file) {
  return JSON.parse(readFileSync(file, "utf8"));
}

function fr(value, digits = 2) {
  return Number(value).toFixed(digits).replace(".", ",");
}

function cell(value) {
  return String(value ?? "").replace(/\|/g, "\\|").replace(/\r?\n/g, " ").trim() || "—";
}

function splitRow(line) {
  const trimmed = line.trim();
  if (!trimmed.startsWith("|") || !trimmed.endsWith("|")) return null;
  return trimmed.slice(1, -1).split("|").map((part) => part.trim());
}

/** Parse l'inventaire docs/FEATURES.md (tableaux par domaine, lignes ID). */
export function parseFeatures(root = DEFAULT_ROOT) {
  const file = path.join(root, "docs", "FEATURES.md");
  const lines = readText(file).split(/\r?\n/);
  const sections = [];
  const rows = [];
  let current = null;
  for (const line of lines) {
    const heading = /^##\s+(\d+)\.\s+(.+?)\s*$/.exec(line);
    if (heading) {
      current = { number: Number(heading[1]), title: heading[2], rows: [] };
      sections.push(current);
      continue;
    }
    if (/^##\s+/.test(line)) {
      current = null;
      continue;
    }
    if (!current) continue;
    const columns = splitRow(line);
    if (!columns || columns.length < 5) continue;
    if (!/^[A-Z]{2,3}-\d{2}$/.test(columns[0])) continue;
    const [id, label, target, priority, ...rest] = columns;
    const row = {
      id,
      label,
      target,
      priority,
      notes: rest.join(" | "),
      section: current.number,
      sectionTitle: current.title,
    };
    if (rows.some((r) => r.id === id)) {
      throw new Error(`FEATURES.md : identifiant dupliqué ${id}`);
    }
    rows.push(row);
    current.rows.push(row);
  }
  const domainSections = sections.filter((s) => s.number >= 1 && s.number <= 13);
  const byPriority = {};
  for (const row of rows) {
    byPriority[row.priority] = (byPriority[row.priority] ?? 0) + 1;
  }
  const hors = byPriority.HORS ?? 0;
  const active = rows.length - hors;
  const byDomain = new Map();
  for (const section of domainSections) {
    const activeRows = section.rows.filter((r) => r.priority !== "HORS");
    byDomain.set(section.number, {
      number: section.number,
      title: section.title,
      total: section.rows.length,
      active: activeRows.length,
      ids: activeRows.map((r) => r.id),
    });
  }
  return {
    rows,
    byId: new Map(rows.map((r) => [r.id, r])),
    sections: domainSections,
    byDomain,
    counts: {
      total: rows.length,
      active,
      hors,
      byPriority,
    },
  };
}

/** Parse le tableau canonique des budgets de docs/PERFORMANCE.md. */
export function parsePerformanceBudgets(root = DEFAULT_ROOT) {
  const file = path.join(root, "docs", "PERFORMANCE.md");
  const lines = readText(file).split(/\r?\n/);
  let start = -1;
  for (let i = 0; i < lines.length; i += 1) {
    if (/^##\s+Budgets de performance\b/.test(lines[i])) {
      start = i + 1;
      break;
    }
  }
  if (start < 0) throw new Error("PERFORMANCE.md : section « Budgets de performance » introuvable");
  const budgets = [];
  for (let i = start; i < lines.length; i += 1) {
    const line = lines[i];
    if (/^---\s*$/.test(line) || /^##\s+/.test(line)) break;
    const columns = splitRow(line);
    if (!columns || columns.length !== 2) continue;
    if (columns[0] === "Scénario" || /^-+$/.test(columns[0].replace(/\s/g, ""))) continue;
    budgets.push({ scenario: columns[0], target: columns[1] });
  }
  if (budgets.length === 0) throw new Error("PERFORMANCE.md : aucun budget extrait");
  return budgets;
}

/** Lit le statut M9 depuis docs/M9.md (repli : status JSON). */
export function parseM9Status(root, fallback) {
  const file = path.join(root, "docs", "M9.md");
  if (!existsSync(file)) return fallback;
  const text = readText(file);
  const match = /^-\s+\*\*Statut\*\*\s*:\s*(.+)$/m.exec(text);
  return match ? match[1].trim() : fallback;
}

function gitHead(root) {
  try {
    return execFileSync("git", ["rev-parse", "--short", "HEAD"], {
      cwd: root,
      encoding: "utf8",
      stdio: ["ignore", "pipe", "ignore"],
    }).trim();
  } catch {
    return null;
  }
}

function walkFiles(dir, predicate, out = []) {
  if (!existsSync(dir)) return out;
  for (const entry of readdirSync(dir, { withFileTypes: true })) {
    if (
      entry.isDirectory() &&
      ["target", "node_modules", ".git", "build", ".dart_tool", "dist"].includes(entry.name)
    ) {
      continue;
    }
    const full = path.join(dir, entry.name);
    if (entry.isDirectory()) walkFiles(full, predicate, out);
    else if (predicate(full)) out.push(full);
  }
  return out;
}

function countMatches(file, regex) {
  if (!existsSync(file)) return 0;
  const text = readText(file);
  const matches = text.match(regex);
  return matches ? matches.length : 0;
}

function relative(root, file) {
  return path.relative(root, file).split(path.sep).join("/");
}

function collectLocalEvidence(root, baseline, status) {
  const read = (rel) => {
    const file = path.join(root, rel);
    return existsSync(file) ? readText(file) : "";
  };
  const gpuCargo = read("core/pixelity-render-gpu/Cargo.toml");
  const ffiCargo = read("core/pixelity-ffi/Cargo.toml");
  const renderRs = read("core/pixelity-core/src/render.rs");
  const rendererRs = read("core/pixelity-render-cpu/src/renderer.rs");
  const sessionRs = read("core/pixelity-app/src/session.rs");
  const metrics = new Map((baseline?.scenarios ?? []).map((m) => [m.name, m]));

  const rustTestFiles = walkFiles(
    path.join(root, "core"),
    (file) => file.endsWith(".rs"),
  );
  let rustTestCount = 0;
  for (const file of rustTestFiles) rustTestCount += countMatches(file, /#\[test\]/g);

  const uiTestDir = path.join(root, "ui", "test");
  const dartTestFiles = walkFiles(uiTestDir, (file) => file.endsWith("_test.dart"));
  let dartTestCount = 0;
  for (const file of dartTestFiles) {
    dartTestCount += countMatches(file, /(?:^|\s)(?:test|testWidgets)\s*\(/gm);
  }
  const m9DartFiles = dartTestFiles
    .filter((file) => path.basename(file).startsWith("m9_"))
    .map((file) => ({
      file: relative(root, file),
      tests: countMatches(file, /(?:^|\s)(?:test|testWidgets)\s*\(/gm),
    }));
  const targeted = [
    ["Moteur GPU headless", "core/pixelity-render-gpu/tests/headless_gpu.rs"],
    ["Halo réglages multi-tuiles", "core/pixelity-render-cpu/tests/m8_adjustment_halo.rs"],
    ["Effets tuilés / halo", "core/pixelity-render-cpu/tests/m8_effects.rs"],
    ["Retouche session M8/M9", "core/pixelity-app/tests/m8_retouch.rs"],
    ["Repli / diagnostic GPU FFI", "core/pixelity-ffi/src/renderer.rs"],
  ].map(([label, rel]) => {
    const file = path.join(root, rel);
    return { label, rel, tests: countMatches(file, /#\[test\]/g), exists: existsSync(file) };
  });

  const goldenDir = path.join(root, "core", "pixelity-render-cpu", "tests", "golden");
  const goldens = existsSync(goldenDir)
    ? readdirSync(goldenDir).filter((name) => name.endsWith(".png")).length
    : 0;

  const repair = metrics.get("m8/retouch/repair");
  const proofRows = [
    [
      "Dépendance `wgpu` dans `pixelity-render-gpu`",
      /\bwgpu\b/.test(gpuCargo),
      "core/pixelity-render-gpu/Cargo.toml",
    ],
    [
      "Feature Cargo `gpu` active par défaut (`default = [\"gpu\"]`, `gpu = [\"dep:pixelity-render-gpu\"]`)",
      /^default\s*=\s*\[\s*\"gpu\"/m.test(ffiCargo) && /^gpu\s*=\s*\[[^\]]*pixelity-render-gpu/m.test(ffiCargo),
      "core/pixelity-ffi/Cargo.toml",
    ],
    [
      "Contrat halo `tile_halo`/`apply_buffer_at` branché dans `render.rs`",
      /tile_halo\(\)/.test(renderRs) && /apply_buffer_at\(/.test(renderRs),
      "core/pixelity-core/src/render.rs",
    ],
    [
      "Prépass d'effets tuilé avec `effect_halo` dans le renderer",
      /effect_halo/.test(rendererRs) && /apply_effect/.test(rendererRs),
      "core/pixelity-render-cpu/src/renderer.rs",
    ],
    [
      "Source clone, `aligned` et `sampleAll` transmis par `session.rs`",
      /"sourceX"/.test(sessionRs) && /aligned/.test(sessionRs) && /sample_all/.test(sessionRs),
      "core/pixelity-app/src/session.rs",
    ],
    [
      "`repair` sous 2 s (≤ 2 000 ms) sur hôte 12 MP",
      repair ? Number(repair.value) <= Number(repair.budget ?? 2000) : false,
      repair
        ? `baseline.json : ${fr(repair.value)} ms (budget ${fr(repair.budget ?? 2000, 0)} ms)`
        : "core/pixelity-bench/m9/baseline.json",
    ],
    [
      "Tests accessibilité / FR-EN / layout présents",
      m9DartFiles.some((t) => t.file.endsWith("m9_accessibility_test.dart")) &&
        m9DartFiles.some((t) => t.file.endsWith("m9_l10n_test.dart")) &&
        m9DartFiles.some((t) => t.file.endsWith("m9_layout_test.dart")),
      "ui/test/m9_*_test.dart",
    ],
    [
      "Campagne hôte M9 présente (budgets PERFORMANCE.md mesurés sur hôte)",
      Boolean(baseline && Array.isArray(baseline.scenarios)),
      "core/pixelity-bench/m9/baseline.json",
    ],
    [
      "Mesures Android réelles présentes dans le dépôt",
      false,
      "aucun appareil/Perfetto/gfxinfo/APK arm64 mesuré (limite documentée)",
    ],
    [
      "Parité complète 141 / 141 validée",
      Object.keys(status.validated ?? {}).length >= 141,
      `${Object.keys(status.validated ?? {}).length} / 141 validées fonctionnellement`,
    ],
  ];
  return {
    rustTestCount,
    dartTestCount,
    m9DartFiles,
    targeted,
    goldens,
    proofRows,
  };
}

function describeBudgetRow(budget, metrics, host) {
  const scenario = budget.scenario;
  const hostLabel = host
    ? `${host.cpu ?? host.machine ?? "hôte"} (${host.system ?? "?"} ${host.machine ?? ""}, release)`
    : "hôte";
  const get = (name) => metrics.get(name);
  const metricText = (name, label) => {
    const m = get(name);
    if (!m) return `${label} : non mesuré`;
    const stat = m.stat ?? "median";
    const statLabel = stat === "median" ? "médiane" : stat === "peak" ? "pic" : stat;
    const extra =
      stat === "p95" && m.median !== undefined
        ? ` (méd. ${fr(m.median)} ${m.unit})`
        : m.p95 !== undefined && stat === "median" && m.max !== undefined
          ? ` (p95 ${fr(m.p95)} ${m.unit})`
          : "";
    return `${label ? `${label} ` : ""}${fr(m.value)} ${m.unit} ${statLabel}${extra}`;
  };
  const okAgainst = (name, fallbackBudget) => {
    const m = get(name);
    if (!m) return false;
    const budgetValue = Number(m.budget ?? fallbackBudget);
    return Number(m.value) <= budgetValue;
  };
  if (/Ouverture 12 MP/i.test(scenario)) {
    return {
      measured: metricText("opening/display_full", "affichage complet"),
      hostStatus: okAgainst("opening/display_full", 1500) ? "✅ hôte" : "❌ hôte",
      deviceStatus: "⬜ non mesuré",
    };
  }
  if (/Pan\/zoom/i.test(scenario)) {
    const pan = get("panzoom/pan");
    const zoom = get("panzoom/zoom");
    const ok = okAgainst("panzoom/pan", 8) && okAgainst("panzoom/zoom", 8);
    return {
      measured: `pan p95 ${fr(pan.value)} ms${pan.median !== undefined ? ` (méd. ${fr(pan.median)})` : ""} ; zoom p95 ${fr(zoom.value)} ms${zoom.median !== undefined ? ` (méd. ${fr(zoom.median)})` : ""} (cache chaud, 1600×900)`,
      hostStatus: ok ? "✅ hôte (≤ 8 ms Rust ; 60 fps écran non mesuré)" : "❌ hôte",
      deviceStatus: "⬜ non mesuré",
    };
  }
  if (/Trait de pinceau/i.test(scenario)) {
    const brush = get("brush/stroke_update");
    const budget = brush.budget ?? 8.3333;
    return {
      measured: `p95 ${fr(brush.value)} ms/éch. (moteur Rust, budget 120 Hz ${fr(budget)} ms) ; input-to-photon ≤ 50 ms non mesuré`,
      hostStatus: okAgainst("brush/stroke_update", 8.3333)
        ? "🟡 hôte moteur OK, bout-en-bout non mesuré"
        : "❌ hôte",
      deviceStatus: "⬜ non mesuré",
    };
  }
  if (/Slider de réglage/i.test(scenario)) {
    return {
      measured: metricText("preview/slider_tick", "tick"),
      hostStatus: okAgainst("preview/slider_tick", 33.33) ? "✅ hôte" : "❌ hôte",
      deviceStatus: "⬜ non mesuré",
    };
  }
  if (/réglage pleine résolution/i.test(scenario)) {
    return {
      measured: metricText("adjustment/full_res_12mp", "application"),
      hostStatus: okAgainst("adjustment/full_res_12mp", 300) ? "✅ hôte" : "❌ hôte",
      deviceStatus: "⬜ non mesuré",
    };
  }
  if (/Composition 8 calques/i.test(scenario)) {
    return {
      measured: metricText("composition/eight_layers_full", ""),
      hostStatus: okAgainst("composition/eight_layers_full", 120) ? "✅ hôte" : "❌ hôte",
      deviceStatus: "⬜ non mesuré",
    };
  }
  if (/Export JPEG/i.test(scenario)) {
    return {
      measured: metricText("export/jpeg_12mp_q90", ""),
      hostStatus: okAgainst("export/jpeg_12mp_q90", 800) ? "✅ hôte" : "❌ hôte",
      deviceStatus: "⬜ non mesuré",
    };
  }
  if (/Mémoire/i.test(scenario)) {
    const m = get("memory24/peak_rss");
    return {
      measured: m
        ? `pic RSS ${fr(m.value)} MiB (budget ${fr(m.budget, 0)} MiB)`
        : "non mesuré",
      hostStatus: okAgainst("memory24/peak_rss", 1536) ? "✅ hôte" : "❌ hôte",
      deviceStatus: "⬜ non mesuré",
    };
  }
  if (/Taille APK/i.test(scenario)) {
    return {
      measured: "non mesuré (aucun build/mesure APK arm64 dans la campagne hôte)",
      hostStatus: "⬜ non mesuré",
      deviceStatus: "⬜ non mesuré",
    };
  }
  if (/Cold start/i.test(scenario)) {
    const m = get("cold/start_wall");
    return {
      measured: m
        ? `cold-ish hôte ${fr(m.value)} ms médiane (processus Rust neuf + ouverture/frame, pas démarrage app Android)`
        : "non mesuré",
      hostStatus: okAgainst("cold/start_wall", 1200)
        ? "🟡 proxy cold-ish hôte (≠ cold start Android)"
        : "❌ hôte",
      deviceStatus: "⬜ non mesuré",
    };
  }
  return {
    measured: "non mappé dans baseline.json",
    hostStatus: "⬜ non mesuré",
    deviceStatus: "⬜ non mesuré",
  };
}

/** Construit le contenu complet de docs/PARITY.md. */
export function buildParity(root = DEFAULT_ROOT) {
  const features = parseFeatures(root);
  const budgets = parsePerformanceBudgets(root);
  const statusFile = path.join(root, "tools", "parity_status.json");
  const status = readJson(statusFile);
  const baselineFile = path.join(root, "core", "pixelity-bench", "m9", "baseline.json");
  const baseline = existsSync(baselineFile) ? readJson(baselineFile) : null;
  const metrics = new Map((baseline?.scenarios ?? []).map((m) => [m.name, m]));
  const evidence = collectLocalEvidence(root, baseline, status);
  const head = gitHead(root);
  const m9Status = parseM9Status(root, status.status);
  const validated = status.validated ?? {};

  for (const id of Object.keys(validated)) {
    const row = features.byId.get(id);
    if (!row) throw new Error(`Statut de parité : ${id} absent de docs/FEATURES.md`);
    if (row.priority === "HORS") throw new Error(`Statut de parité : ${id} est HORS et ne peut être validé`);
  }

  const byMilestone = {};
  for (const milestone of Object.values(validated)) {
    byMilestone[milestone] = (byMilestone[milestone] ?? 0) + 1;
  }
  const milestoneOrder = ["M4", "M5", "M6", "M7", "M8", "M9"];
  const validatedCount = Object.keys(validated).length;
  const milestoneText = milestoneOrder
    .filter((m) => byMilestone[m])
    .map((m) => `${m} : ${byMilestone[m]}`)
    .join(" ; ");
  const validatedIdList = Object.entries(validated)
    .sort(([a], [b]) => a.localeCompare(b))
    .map(([id, m]) => `${id} (${m})`)
    .join(", ");

  const domainRows = [];
  let validatedTotalCheck = 0;
  for (const section of features.sections) {
    const domain = features.byDomain.get(section.number);
    if (!domain) continue;
    const validatedInDomain = domain.ids.filter((id) => validated[id] !== undefined);
    validatedTotalCheck += validatedInDomain.length;
    const ecarts = domain.active - validatedInDomain.length;
    const comment = status.domain_comments?.[String(section.number)] ?? "—";
    domainRows.push(
      `| ${cell(domain.title)} | ${domain.active} | ${validatedInDomain.length} | ${ecarts} | 0 | ${cell(comment)} |`,
    );
  }
  if (validatedTotalCheck !== validatedCount) {
    throw new Error(
      `Incohérence de comptage : ${validatedCount} validées déclarées, ${validatedTotalCheck} rattachées aux domaines`,
    );
  }

  const paths = status.paths ?? [];
  const expectedPaths = Array.from({ length: 12 }, (_, i) => i + 1);
  const pathNumbers = paths.map((p) => p.n);
  if (
    paths.length !== 12 ||
    expectedPaths.some((n) => !pathNumbers.includes(n)) ||
    new Set(pathNumbers).size !== 12
  ) {
    throw new Error(`Statut de parité : 12 parcours attendus (numérotés 1..12), reçu ${pathNumbers.join(",")}`);
  }

  const budgetRows = budgets.map((budget) => {
    const info = describeBudgetRow(budget, metrics, baseline?.host);
    return `| ${cell(budget.scenario)} | ${cell(budget.target)} | ${cell(info.measured)} | ${info.hostStatus} | ${info.deviceStatus} |`;
  });

  const scenarios = baseline?.scenarios ?? [];
  const enforced = scenarios.filter((m) => m.budget !== null && m.budget !== undefined && m.enforced !== false);
  const overBudget = enforced.filter((m) => Number(m.value) > Number(m.budget) + 1e-9);
  const effectMetrics = scenarios.filter((m) => m.name.startsWith("m8/effect/"));
  const effectMax = effectMetrics.reduce(
    (best, m) => (!best || m.value > best.value ? m : best),
    null,
  );
  const retouchMetrics = scenarios.filter((m) => m.name.startsWith("m8/retouch/"));
  const overRetouch = retouchMetrics.filter((m) => Number(m.value) > Number(m.budget ?? 2000));
  const slowest = [...scenarios]
    .filter((m) => Number.isFinite(Number(m.value)))
    .sort((a, b) => Number(b.value) - Number(a.value))[0];

  const baselineRows = scenarios.map((m) => {
    const budgetText =
      m.budget === null || m.budget === undefined
        ? "—"
        : fr(m.budget, Number.isInteger(Number(m.budget)) ? 0 : 2);
    let state = "info";
    if (m.budget !== null && m.budget !== undefined) {
      state = Number(m.value) <= Number(m.budget) ? "✅ OK" : "❌ DÉPASSEMENT";
    }
    return `| ${cell(m.name)} | ${cell(m.scope ?? "")} | ${cell(m.unit ?? "")} | ${cell(m.stat ?? "")} | ${cell(m.samples ?? "")} | ${fr(m.value)} | ${budgetText} | ${state} |`;
  });

  const proofRows = evidence.proofRows.map(
    ([label, ok, source]) => `| ${cell(label)} | ${ok ? "✅" : "❌"} | ${cell(source)} |`,
  );
  const targetedRows = evidence.targeted.map(
    (t) => `| ${cell(t.label)} | \`${t.rel}\` | ${t.exists ? t.tests : "absent"} |`,
  );
  const m9DartRows = evidence.m9DartFiles.map(
    (t) => `| \`${t.file}\` | ${t.tests} |`,
  );
  const goldensRows = (status.goldens?.rows ?? []).map(
    (row) => `| ${row.map((c) => cell(c)).join(" | ")} |`,
  );

  const out = [];
  out.push("# Tableau de bord de parité");
  out.push("");
  out.push(BEGIN_MARKER);
  out.push(
    "> Fichier **généré** par `tools/gen_parity.mjs` à partir de `docs/FEATURES.md`, `tools/parity_status.json`, `docs/PERFORMANCE.md`, `docs/M9.md`, `core/pixelity-bench/m9/baseline.json` et des annotations de tests/sources locales.",
  );
  out.push(
    "> Ne pas éditer à la main : lancer `node tools/gen_parity.mjs` puis vérifier la synchronisation avec `node tools/gen_parity.mjs --check`.",
  );
  out.push("");
  out.push("## Jalon courant");
  out.push("");
  out.push("| | |");
  out.push("|---|---|");
  out.push(`| Jalon | ${cell(status.milestone)} |`);
  out.push(`| Date | ${cell(status.date)} |`);
  out.push(
    `| Base | \`main\`${head ? ` HEAD \`${head}\`` : ""} — ${cell(status.base_note ?? "arbre de travail")} |`,
  );
  out.push(`| Statut | ${cell(m9Status)} |`);
  out.push(
    `| Inventaire \`FEATURES.md\` | **${features.counts.total}** lignes : ${features.counts.byPriority.MVP ?? 0} MVP, ${features.counts.byPriority.V1 ?? 0} V1, ${features.counts.byPriority.V2 ?? 0} V2, ${features.counts.hors} HORS ; **${features.counts.active}** fonctions hors HORS |`,
  );
  out.push(
    `| Fonctions avec point d'entrée UI | ${features.counts.active} / ${features.counts.active} (toutes les lignes hors HORS) |`,
  );
  out.push(
    `| Fonctions validées fonctionnellement | **${validatedCount} / ${features.counts.active}** — compteur calculé depuis \`tools/parity_status.json\` (${milestoneText}) ; aucune nouvelle validation complète M9 |`,
  );
  out.push(
    `| Identifiants validés | ${cell(validatedIdList)} |`,
  );
  out.push("| Écarts ouverts | Voir la section [Écarts ouverts](#écarts-ouverts) ci-dessous (liste complète, non tronquée). |");
  out.push("");

  out.push("## État M9 et faits actuels");
  out.push("");
  out.push(`**Statut M9** : ${m9Status}`);
  out.push("");
  for (const fact of status.facts ?? []) out.push(`- ${fact}`);
  out.push("");
  out.push("### Preuves locales détectées par le générateur");
  out.push("");
  out.push("| Preuve | Détectée | Source / détail |");
  out.push("|---|---|---|");
  out.push(...proofRows);
  out.push("");

  out.push("## Par domaine");
  out.push("");
  out.push("| Domaine | Visées | Validées | Écarts | Bloquants | Commentaire |");
  out.push("|---|---:|---:|---:|---:|---|");
  out.push(...domainRows);
  out.push("");
  out.push(
    `> Synthèse recalculée : ${features.counts.active} visées hors HORS, ${validatedCount} validées, ${features.counts.active - validatedCount} écarts ; ${features.counts.hors} lignes HORS exclues. Les priorités restent un ordre d'implémentation (D1), pas un abandon.`,
  );
  out.push("");

  out.push("## Rendu (goldens)");
  out.push("");
  out.push("| Classe d'opérateur | Cas | Passés | SSIM min | ΔE00 moyen | ΔE00 max |");
  out.push("|---|---|---:|---|---|---|");
  out.push(...goldensRows);
  out.push("");
  out.push(
    `> PNG versionnés détectés dans \`core/pixelity-render-cpu/tests/golden/\` : **${evidence.goldens}**.`,
  );
  out.push("");
  for (const note of status.goldens?.notes ?? []) {
    out.push(`> ${note}`);
    out.push(">");
  }
  if ((status.goldens?.notes ?? []).length > 0) out.pop();
  out.push("");

  out.push("## Budgets de performance (`docs/PERFORMANCE.md`) — complets");
  out.push("");
  out.push(
    `Les **${budgets.length}** lignes du budget de performance sont reprises ci-dessous dans l'ordre de \`docs/PERFORMANCE.md\` (${budgetRows.length} / ${budgets.length} rendues).`,
  );
  out.push("");
  out.push("| Scénario | Cible | Mesuré hôte | Statut hôte | Statut Android |");
  out.push("|---|---|---|---|---|");
  out.push(...budgetRows);
  out.push("");
  out.push(
    `> Campagne hôte : ${baseline?.host ? `${baseline.host.cpu ?? baseline.host.machine} / ${baseline.host.system} ${baseline.host.machine} (${baseline.host.release})` : "hôte inconnu"}, ${cell(status.date)}, profil release, mires synthétiques. Une mesure hôte est une borne optimiste : aucune tablette Android réelle n'est mesurée.`,
  );
  out.push("");

  out.push("## Performance hôte — synthèse et détail");
  out.push("");
  out.push(
    `- Métriques \`baseline.json\` : **${scenarios.length}** ; métriques budgétées/enforced : **${enforced.length}** ; dépassements : **${overBudget.length}**${overBudget.length ? ` (${overBudget.map((m) => `\`${m.name}\` ${fr(m.value)} ${m.unit} > ${fr(m.budget, 0)} ${m.unit}`).join(" ; ")})` : ""}.`,
  );
  out.push(
    `- Effets : **${effectMetrics.filter((m) => m.value <= (m.budget ?? 2000)).length} / ${effectMetrics.length}** sous 2 s${effectMax ? ` ; plus lent : \`${effectMax.name}\` ${fr(effectMax.value)} ms (marge ${fr(((effectMax.budget - effectMax.value) / effectMax.budget) * 100, 1)} %)` : ""}.`,
  );
  out.push(
    `- Retouche : **${retouchMetrics.length - overRetouch.length} / ${retouchMetrics.length}** sous 2 s ; \`repair\` ${metrics.get("m8/retouch/repair") ? fr(metrics.get("m8/retouch/repair").value) : "?"} ms${overRetouch.length ? ` ; hors budget : ${overRetouch.map((m) => `\`${m.name}\` ${fr(m.value)} ms`).join(", ")}` : ""}.`,
  );
  const m9Metrics = scenarios.filter((m) => m.scope === "m9");
  const m9Enforced = enforced.filter((m) => m.scope === "m9");
  const m9Over = overBudget.filter((m) => m.scope === "m9");
  const m8Over = overBudget.filter((m) => m.scope !== "m9");
  out.push(
    `- \`m9_gate.py --scope m9\` : ${m9Metrics.length} métriques M9 vérifiées, ${m9Enforced.length - m9Over.length} / ${m9Enforced.length} budgets enforced tenus${m9Over.length ? ` (dépassements : ${m9Over.map((m) => `\`${m.name}\` ${fr(m.value)} ${m.unit}`).join(", ")})` : ""} ; \`--scope all\` : ${overBudget.length} dépassement(s) enforced${m8Over.length ? ` (${m8Over.map((m) => `\`${m.name}\` ${fr(m.value)} ms > ${fr(m.budget, 0)} ms`).join(" ; ")})` : " (passe si 0)"}.`,
  );
  if (slowest) {
    out.push(`- Mesure la plus lente du JSON : \`${slowest.name}\` ${fr(slowest.value)} ${slowest.unit}.`);
  }
  out.push("");
  out.push("### Détail complet des métriques (`core/pixelity-bench/m9/baseline.json`)");
  out.push("");
  out.push("| Métrique | Portée | Unité | Stat | Éch. | Valeur | Budget | Statut |");
  out.push("|---|---|---|---|---:|---:|---:|---|");
  out.push(...baselineRows);
  out.push("");

  out.push("## Parcours canoniques");
  out.push("");
  out.push("| # | Parcours | État | Durée | Notes |");
  out.push("|---:|---|---|---|---|");
  for (const p of [...paths].sort((a, b) => a.n - b.n)) {
    out.push(`| ${p.n} | ${cell(p.name)} | ${cell(p.state)} | ${cell(p.duration)} | ${cell(p.notes)} |`);
  }
  out.push("");

  out.push("## Écarts ouverts");
  out.push("");
  for (const gap of status.open_gaps ?? []) out.push(`- ${gap}`);
  out.push("");

  out.push("## Limites M9 / M10");
  out.push("");
  for (const limit of status.limits ?? []) out.push(`- ${limit}`);
  out.push("");

  out.push("## Historique des jalons (informations préservées)");
  out.push("");
  for (const note of status.legacy_notes ?? []) {
    out.push(note);
    out.push("");
  }

  out.push("## Vérification et outils");
  out.push("");
  out.push(
    `- Annotations de tests Rust détectées dans \`core/\` (hors \`target/\`) : **${evidence.rustTestCount}** \`#[test]\` ; tests Flutter détectés dans \`ui/test/\` : **${evidence.dartTestCount}** (\`test\`/\`testWidgets\`).`,
  );
  out.push(`- Goldens PNG versionnés : **${evidence.goldens}**.`);
  out.push("");
  out.push("| Preuve ciblée M9/M8 | Fichier | Tests détectés |");
  out.push("|---|---|---:|");
  out.push(...targetedRows);
  out.push("");
  if (m9DartRows.length > 0) {
    out.push("| Tests Flutter M9 | Fichier | Tests détectés |");
    out.push("|---|---:|---|");
    out.push(...m9DartRows);
    out.push("");
  }
  out.push("```bash");
  out.push("# Génération / contrôle du présent tableau de bord");
  out.push("node tools/gen_parity.mjs");
  out.push("node tools/gen_parity.mjs --check");
  out.push("node --test tools/gen_parity.test.mjs tools/compare/*.test.mjs");
  out.push("");
  out.push("# Campagne hôte M9 et porte de seuils");
  out.push("python3 tools/m9_bench.py --output core/pixelity-bench/m9/target/m9-results.json");
  out.push("python3 tools/m9_gate.py --scope m9 \\");
  out.push("  --baseline core/pixelity-bench/m9/baseline.json \\");
  out.push("  --current core/pixelity-bench/m9/target/m9-results.json");
  out.push("");
  out.push("# Comparaison d'images et rejeu de recettes JSON");
  out.push("node tools/compare/image_diff.mjs a.png b.png --json --diff diff.png");
  out.push("node tools/compare/recipe_runner.mjs tools/compare/recipes/30_undo_redo.json");
  out.push("node tools/compare/recipe_runner.mjs tools/compare/recipes/30_undo_redo.json --session rust");
  out.push("```");
  out.push("");
  out.push(END_MARKER);
  out.push("");
  return out.join("\n");
}

export function checkParity(root = DEFAULT_ROOT, outFile) {
  const target = outFile ?? path.join(root, "docs", "PARITY.md");
  const expected = buildParity(root);
  if (!existsSync(target)) {
    return { ok: false, message: `fichier manquant : ${target}` };
  }
  const actual = readText(target);
  if (actual === expected) return { ok: true, message: `${relative(root, target)} est synchronisé.` };
  const actualLines = actual.split("\n");
  const expectedLines = expected.split("\n");
  const max = Math.max(actualLines.length, expectedLines.length);
  let line = 1;
  for (; line <= max; line += 1) {
    if (actualLines[line - 1] !== expectedLines[line - 1]) break;
  }
  return {
    ok: false,
    message: `${relative(root, target)} désynchronisé (première différence ligne ${line} : attendu « ${(expectedLines[line - 1] ?? "<fin>").slice(0, 120)} », trouvé « ${(actualLines[line - 1] ?? "<fin>").slice(0, 120)} »). Lancer : node tools/gen_parity.mjs`,
  };
}

export function writeParity(root = DEFAULT_ROOT, outFile) {
  const target = outFile ?? path.join(root, "docs", "PARITY.md");
  const content = buildParity(root);
  writeFileSync(target, content, "utf8");
  return target;
}

function parseArgs(argv) {
  const args = { check: false, root: DEFAULT_ROOT, out: null };
  for (let i = 0; i < argv.length; i += 1) {
    const arg = argv[i];
    if (arg === "--check") args.check = true;
    else if (arg === "--root") args.root = path.resolve(argv[++i]);
    else if (arg === "--out") args.out = path.resolve(argv[++i]);
    else if (arg === "--help" || arg === "-h") {
      console.log("Usage : node tools/gen_parity.mjs [--check] [--root <dépôt>] [--out <fichier>]");
      process.exit(0);
    } else {
      console.error(`gen_parity : argument inconnu « ${arg} »`);
      process.exit(2);
    }
  }
  return args;
}

async function main() {
  const args = parseArgs(process.argv.slice(2));
  try {
    if (args.check) {
      const result = checkParity(args.root, args.out);
      if (result.ok) {
        console.log(`gen_parity : ${result.message}`);
        process.exit(0);
      }
      console.error(`gen_parity : ${result.message}`);
      process.exit(1);
    }
    const target = writeParity(args.root, args.out);
    console.log(`gen_parity : ${target} généré.`);
  } catch (error) {
    console.error(`gen_parity : ${error.message}`);
    process.exit(2);
  }
}

if (path.resolve(process.argv[1] ?? "") === fileURLToPath(import.meta.url)) {
  await main();
}
