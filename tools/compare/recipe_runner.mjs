#!/usr/bin/env node
/**
 * recipe_runner — rejeu minimal de recettes JSON (étapes commande, session,
 * comparaison d'images) sur une session mock déterministe ou la vraie session
 * Rust `pixelity_app::SessionState` via le petit CLI
 * `tools/compare/rust_session/` (cargo, sans dépendance externe).
 *
 * Format de recette (schema 1) :
 *   {
 *     "schema": 1,
 *     "name": "30 undo/redo sans dérive",
 *     "session": "mock",                      // ou "rust"
 *     "variables": { "foo": "bar" },
 *     "steps": [
 *       { "type": "session", "op": "add_layer", "kind": "Raster",
 *         "name": "Calque ${foo}", "repeat": 30, "expect": { "layers": 35 } },
 *       { "type": "session", "op": "undo", "repeat": 30, "expect": { ... } },
 *       { "type": "command", "command": "echo ok", "expectExit": 0,
 *         "expectStdoutContains": "ok", "timeoutMs": 5000 },
 *       { "type": "imageDiff", "a": "a.png", "b": "b.png",
 *         "maxRmse": 0.01, "minSsim": 0.995, "maxDeltaE": 3 }
 *     ]
 *   }
 *
 * Ops session supportées (mock et rust) : reset, snapshot, add_layer,
 * select_tool, set_number, set_choice, begin_stroke, update_stroke,
 * end_stroke, cancel_stroke, undo, redo.
 * `${variable}` est substitué dans toutes les chaînes de la recette
 * (`--var clé=valeur` en surcharge).
 *
 * Usage :
 *   node tools/compare/recipe_runner.mjs <recette.json>
 *   node tools/compare/recipe_runner.mjs <recette.json> --session rust
 *   node tools/compare/recipe_runner.mjs <recette.json> --dry-run --var x=y
 *   node tools/compare/recipe_runner.mjs <recette.json> --rust-bin /chemin/cli
 *
 * Limites : le mock n'est pas un moteur d'image (il reproduit les compteurs
 * d'historique/calques/contrôles pour les recettes d'orchestration) ; le
 * backend rust exécute la vraie `SessionState` (calques, historique, undo/redo,
 * contrôles, gestes) mais n'expose ni pixels ni rendu dans ce protocole minimal.
 */

import { spawn, spawnSync } from "node:child_process";
import { existsSync, readFileSync } from "node:fs";
import path from "node:path";
import process from "node:process";
import { fileURLToPath } from "node:url";
import { createInterface } from "node:readline";
import { compareFiles } from "./image_diff.mjs";

const HERE = path.dirname(fileURLToPath(import.meta.url));
export const DEFAULT_ROOT = path.resolve(HERE, "..", "..");

export class MockSession {
  constructor() {
    this.reset();
  }

  reset() {
    const initial = { layers: 5, controls: new Map() };
    this.entries = Array.from({ length: 5 }, () => this.cloneState(initial));
    this.cursor = 4;
    this.activeTool = "brush";
    this.activeStroke = null;
    this.state = this.cloneState(this.entries[this.cursor]);
  }

  cloneState(state) {
    return { layers: state.layers, controls: new Map(state.controls) };
  }

  pushHistory(mutator) {
    this.state = this.cloneState(this.state);
    mutator(this.state);
    this.entries = this.entries.slice(0, this.cursor + 1);
    this.entries.push(this.cloneState(this.state));
    this.cursor = this.entries.length - 1;
  }

  snapshot(ok = true, error = null) {
    return {
      ok,
      error,
      has_document: true,
      layers: this.state.layers,
      history: this.entries.length,
      history_index: this.cursor,
      can_undo: this.cursor > 0,
      can_redo: this.cursor < this.entries.length - 1,
      active_tool: this.activeTool,
      controls: this.state.controls.size,
    };
  }

  fail(message) {
    return this.snapshot(false, message);
  }

  async execute(op, args = {}) {
    const name = String(op ?? "").toLowerCase();
    switch (name) {
      case "reset":
        this.reset();
        return this.snapshot();
      case "snapshot":
        return this.snapshot();
      case "add_layer":
        this.pushHistory((state) => {
          state.layers += 1;
        });
        return this.snapshot();
      case "select_tool":
        this.activeTool = String(args.tool ?? "brush");
        return this.snapshot();
      case "set_number":
      case "set_choice": {
        const owner = String(args.owner ?? args.owner_id ?? "");
        const control = String(args.control ?? args.control_id ?? "");
        const value = name === "set_number" ? Number(args.value ?? 0) : String(args.value ?? "");
        this.pushHistory((state) => {
          state.controls.set(`${owner}:${control}`, value);
        });
        return this.snapshot();
      }
      case "begin_stroke":
        this.activeStroke = [{ x: Number(args.x ?? 0), y: Number(args.y ?? 0) }];
        return this.snapshot();
      case "update_stroke":
        if (this.activeStroke) {
          this.activeStroke.push({ x: Number(args.x ?? 0), y: Number(args.y ?? 0) });
        }
        return this.snapshot();
      case "end_stroke":
        if (this.activeStroke) {
          this.activeStroke = null;
          this.pushHistory(() => {});
        }
        return this.snapshot();
      case "cancel_stroke":
        this.activeStroke = null;
        return this.snapshot();
      case "undo":
        if (this.cursor > 0) {
          this.cursor -= 1;
          this.state = this.cloneState(this.entries[this.cursor]);
        }
        return this.snapshot();
      case "redo":
        if (this.cursor < this.entries.length - 1) {
          this.cursor += 1;
          this.state = this.cloneState(this.entries[this.cursor]);
        }
        return this.snapshot();
      default:
        return this.fail(`unknown_op:${name}`);
    }
  }
}

function sanitizeTab(value) {
  return String(value ?? "").replace(/[\t\r\n]+/g, " ");
}

function encodeRustLine(op, args = {}) {
  const name = String(op ?? "").toLowerCase();
  const table = {
    reset: () => "RESET",
    snapshot: () => "SNAPSHOT",
    add_layer: () =>
      `ADD_LAYER\t${sanitizeTab(String(args.kind ?? "Raster").toLowerCase())}\t${sanitizeTab(args.name ?? "Calque")}`,
    select_tool: () => `SELECT_TOOL\t${sanitizeTab(args.tool ?? "brush")}`,
    set_number: () =>
      `SET_NUMBER\t${sanitizeTab(args.owner ?? args.owner_id ?? "")}\t${sanitizeTab(args.control ?? args.control_id ?? "")}\t${Number(args.value ?? 0)}`,
    set_choice: () =>
      `SET_CHOICE\t${sanitizeTab(args.owner ?? args.owner_id ?? "")}\t${sanitizeTab(args.control ?? args.control_id ?? "")}\t${sanitizeTab(args.value ?? "")}`,
    begin_stroke: () =>
      `BEGIN_STROKE\t${Number(args.x ?? 0)}\t${Number(args.y ?? 0)}\t${Number(args.pressure ?? 1)}\t${Number(args.tilt_x ?? 0)}\t${Number(args.tilt_y ?? 0)}`,
    update_stroke: () =>
      `UPDATE_STROKE\t${Number(args.x ?? 0)}\t${Number(args.y ?? 0)}\t${Number(args.pressure ?? 1)}\t${Number(args.tilt_x ?? 0)}\t${Number(args.tilt_y ?? 0)}`,
    end_stroke: () => "END_STROKE",
    cancel_stroke: () => "CANCEL_STROKE",
    undo: () => "UNDO",
    redo: () => "REDO",
  };
  const build = table[name];
  if (!build) throw new Error(`op session inconnue : ${op}`);
  return build();
}

export class RustSession {
  constructor({ root = DEFAULT_ROOT, bin = null, noBuild = false } = {}) {
    this.root = root;
    this.binOption = bin;
    this.noBuild = noBuild;
    this.proc = null;
    this.waiters = [];
    this.queue = [];
    this.stderr = "";
  }

  resolveBinary() {
    if (this.binOption) {
      const resolved = path.resolve(this.binOption);
      if (!existsSync(resolved)) throw new Error(`binaire session Rust introuvable : ${resolved}`);
      return resolved;
    }
    if (process.env.PIXELITY_RUST_SESSION_BIN) {
      const resolved = path.resolve(process.env.PIXELITY_RUST_SESSION_BIN);
      if (!existsSync(resolved)) {
        throw new Error(`PIXELITY_RUST_SESSION_BIN introuvable : ${resolved}`);
      }
      return resolved;
    }
    const manifest = path.join(HERE, "rust_session", "Cargo.toml");
    const targetDir = path.join(HERE, "rust_session", "target");
    const bin = path.join(targetDir, "debug", "pixelity-parity-rust-session");
    if (!existsSync(bin) && !this.noBuild) {
      const build = spawnSync(
        "cargo",
        ["build", "--manifest-path", manifest, "--target-dir", targetDir, "--quiet"],
        { cwd: this.root, encoding: "utf8" },
      );
      if (build.status !== 0) {
        throw new Error(
          `échec de compilation du CLI session Rust :\n${build.stderr || build.stdout || "erreur cargo"}`,
        );
      }
    }
    if (!existsSync(bin)) {
      throw new Error(
        `binaire session Rust absent (${bin}) ; lancer cargo build --manifest-path ${manifest} ou retirer --no-build`,
      );
    }
    return bin;
  }

  async start() {
    const bin = this.resolveBinary();
    this.proc = spawn(bin, [], {
      cwd: this.root,
      stdio: ["pipe", "pipe", "pipe"],
    });
    this.proc.stderr.on("data", (chunk) => {
      this.stderr += chunk.toString();
    });
    const rl = createInterface({ input: this.proc.stdout });
    rl.on("line", (line) => {
      let message;
      try {
        message = JSON.parse(line);
      } catch (error) {
        message = { ok: false, error: `réponse JSON invalide : ${line}` };
      }
      const waiter = this.waiters.shift();
      if (waiter) waiter.resolve(message);
      else this.queue.push(message);
    });
    this.proc.on("exit", (code) => {
      for (const waiter of this.waiters.splice(0)) {
        waiter.reject(new Error(`session Rust terminée (code ${code}) ${this.stderr}`.trim()));
      }
    });
  }

  async send(line) {
    if (!this.proc) await this.start();
    return new Promise((resolve, reject) => {
      const timer = setTimeout(() => {
        reject(new Error(`timeout en attendant la session Rust pour « ${line} »`));
      }, 30000);
      this.waiters.push({
        resolve: (value) => {
          clearTimeout(timer);
          resolve(value);
        },
        reject: (error) => {
          clearTimeout(timer);
          reject(error);
        },
      });
      this.proc.stdin.write(`${line}\n`);
    });
  }

  async execute(op, args = {}) {
    const line = encodeRustLine(op, args);
    try {
      return await this.send(line);
    } catch (error) {
      return { ok: false, error: error.message };
    }
  }

  async close() {
    if (!this.proc) return;
    try {
      this.proc.stdin.write("QUIT\n");
      this.proc.stdin.end();
    } catch {
      // processus déjà terminé
    }
    await new Promise((resolve) => {
      const timer = setTimeout(() => {
        try {
          this.proc.kill("SIGKILL");
        } catch {
          // ignoré
        }
        resolve();
      }, 2000);
      this.proc.once("exit", () => {
        clearTimeout(timer);
        resolve();
      });
    });
    this.proc = null;
  }
}

export function substituteVariables(value, vars) {
  if (typeof value === "string") {
    return value.replace(/\$\{([A-Za-z0-9_]+)\}/g, (match, name) => {
      if (!(name in vars)) throw new Error(`variable de recette manquante : ${name}`);
      return String(vars[name]);
    });
  }
  if (Array.isArray(value)) return value.map((item) => substituteVariables(item, vars));
  if (value && typeof value === "object") {
    const out = {};
    for (const [key, item] of Object.entries(value)) {
      out[key] = substituteVariables(item, vars);
    }
    return out;
  }
  return value;
}

function deepSubset(actual, expected, trail = "") {
  if (expected === null || typeof expected !== "object") {
    if (Array.isArray(expected)) {
      if (!Array.isArray(actual) || actual.length !== expected.length) {
        return `${trail || "valeur"} attendu ${JSON.stringify(expected)}, reçu ${JSON.stringify(actual)}`;
      }
      for (let i = 0; i < expected.length; i += 1) {
        const diff = deepSubset(actual[i], expected[i], `${trail}[${i}]`);
        if (diff) return diff;
      }
      return null;
    }
    if (actual !== expected) {
      return `${trail || "valeur"} attendu ${JSON.stringify(expected)}, reçu ${JSON.stringify(actual)}`;
    }
    return null;
  }
  if (Array.isArray(expected)) {
    if (!Array.isArray(actual) || actual.length !== expected.length) {
      return `${trail || "valeur"} attendu ${JSON.stringify(expected)}, reçu ${JSON.stringify(actual)}`;
    }
    for (let i = 0; i < expected.length; i += 1) {
      const diff = deepSubset(actual[i], expected[i], `${trail}[${i}]`);
      if (diff) return diff;
    }
    return null;
  }
  if (!actual || typeof actual !== "object") {
    return `${trail || "valeur"} attendu objet ${JSON.stringify(expected)}, reçu ${JSON.stringify(actual)}`;
  }
  for (const [key, value] of Object.entries(expected)) {
    const diff = deepSubset(actual[key], value, trail ? `${trail}.${key}` : key);
    if (diff) return diff;
  }
  return null;
}

function resolvePath(root, value) {
  return path.isAbsolute(value) ? value : path.resolve(root, value);
}

async function runCommandStep(step, { root, vars, dryRun, log }) {
  const command = substituteVariables(step.command, vars);
  const cwd = resolvePath(root, substituteVariables(step.cwd ?? ".", vars));
  const env = { ...process.env, ...(substituteVariables(step.env ?? {}, vars)) };
  const expectExit = step.expectExit ?? 0;
  const timeout = step.timeoutMs ?? 120000;
  log(`$ ${command}`);
  if (dryRun) return;
  const result = spawnSync("/bin/sh", ["-c", command], {
    cwd,
    env,
    encoding: "utf8",
    timeout,
    maxBuffer: 64 * 1024 * 1024,
  });
  if (result.error) throw new Error(`commande non exécutée : ${result.error.message}`);
  if (result.status !== expectExit) {
    throw new Error(
      `commande « ${command} » code ${result.status} (attendu ${expectExit})\nstdout: ${result.stdout}\nstderr: ${result.stderr}`,
    );
  }
  const stdoutContains = step.expectStdoutContains ?? [];
  for (const needle of Array.isArray(stdoutContains) ? stdoutContains : [stdoutContains]) {
    const expected = substituteVariables(needle, vars);
    if (!result.stdout.includes(expected)) {
      throw new Error(`stdout de « ${command} » ne contient pas « ${expected} »\nstdout: ${result.stdout}`);
    }
  }
  const stderrContains = step.expectStderrContains ?? [];
  for (const needle of Array.isArray(stderrContains) ? stderrContains : [stderrContains]) {
    const expected = substituteVariables(needle, vars);
    if (!result.stderr.includes(expected)) {
      throw new Error(`stderr de « ${command} » ne contient pas « ${expected} »\nstderr: ${result.stderr}`);
    }
  }
  if (step.recordStdout) vars[step.recordStdout] = result.stdout.trim();
}

async function runSessionStep(step, session) {
  const op = step.op;
  const repeat = step.repeat ?? 1;
  if (!Number.isInteger(repeat) || repeat < 1) throw new Error(`repeat invalide : ${repeat}`);
  let result = null;
  for (let i = 0; i < repeat; i += 1) {
    result = await session.execute(op, step);
    if (!result) throw new Error(`op session ${op} sans réponse`);
    if (result.ok === false) throw new Error(`op session ${op} refusée : ${result.error}`);
    if (step.expectEach) {
      const diff = deepSubset(result, step.expectEach);
      if (diff) throw new Error(`itération ${i + 1}/${repeat} : ${diff}`);
    }
  }
  if (step.expect) {
    const diff = deepSubset(result, step.expect);
    if (diff) throw new Error(`op session ${op} : ${diff}`);
  }
  return result;
}


function runImageDiffStep(step, { root, vars, dryRun, log }) {
  const a = resolvePath(root, substituteVariables(step.a, vars));
  const b = resolvePath(root, substituteVariables(step.b, vars));
  log(`imageDiff ${path.basename(a)} ↔ ${path.basename(b)}`);
  if (dryRun) return;
  const diffPath = step.diff ? resolvePath(root, substituteVariables(step.diff, vars)) : undefined;
  const metrics = compareFiles(a, b, {
    diff: Boolean(diffPath),
    diffPath,
    gain: step.gain ?? 4,
  });
  const failures = [];
  if (step.maxRmse !== undefined && !(metrics.rmse <= step.maxRmse)) {
    failures.push(`RMSE ${metrics.rmse} > ${step.maxRmse}`);
  }
  if (step.minSsim !== undefined && !(metrics.ssim >= step.minSsim)) {
    failures.push(`SSIM ${metrics.ssim} < ${step.minSsim}`);
  }
  if (step.maxDeltaE !== undefined && !(metrics.delta_e76_max <= step.maxDeltaE)) {
    failures.push(`ΔE76 max ${metrics.delta_e76_max} > ${step.maxDeltaE}`);
  }
  if (step.expectMaxDiff !== undefined && !(metrics.max_diff <= step.expectMaxDiff)) {
    failures.push(`écart max ${metrics.max_diff} > ${step.expectMaxDiff}`);
  }
  if (failures.length > 0) throw new Error(`imageDiff : ${failures.join(" ; ")}`);
  return metrics;
}

/** Exécute une recette déjà chargée. */
export async function runRecipe(recipe, options = {}) {
  const root = options.root ?? DEFAULT_ROOT;
  const dryRun = Boolean(options.dryRun);
  const sessionKind = options.session ?? recipe.session ?? "mock";
  if (!["mock", "rust"].includes(sessionKind)) {
    throw new Error(`session de recette inconnue : ${sessionKind} (mock ou rust)`);
  }
  if (recipe.schema !== undefined && recipe.schema !== 1) {
    throw new Error(`schema de recette non supporté : ${recipe.schema}`);
  }
  const vars = { ...(recipe.variables ?? {}), ...(options.vars ?? {}) };
  const log = options.log ?? ((line) => console.log(line));
  const session =
    sessionKind === "rust"
      ? new RustSession({
          root,
          bin: options.rustBin ?? null,
          noBuild: Boolean(options.noBuild),
        })
      : new MockSession();

  const steps = recipe.steps ?? [];
  try {
    let executed = 0;
    for (let index = 0; index < steps.length; index += 1) {
      const rawStep = steps[index];
      const step = substituteVariables(rawStep, vars);
      const label = step.name ?? `${step.type ?? "session"}${step.op ? `:${step.op}` : ""}`;
      log(`[${index + 1}/${steps.length}] ${label}`);
      const type = step.type ?? "session";
      if (type === "command") {
        await runCommandStep(step, { root, vars, dryRun, log });
      } else if (type === "session") {
        if (dryRun) {
          log(
            `    (dry-run) ${step.repeat ? `×${step.repeat} ` : ""}${step.op}${step.expect ? ` expect=${JSON.stringify(step.expect)}` : ""}`,
          );
        } else {
          const result = await runSessionStep(step, session);
          if (step.verbose) log(`    -> ${JSON.stringify(result)}`);
        }
      } else if (type === "imageDiff") {
        runImageDiffStep(step, { root, vars, dryRun, log });
      } else {
        throw new Error(`type d'étape inconnu : ${type}`);
      }
      executed += 1;
    }
    log(
      `recette OK : ${recipe.name ?? "(sans nom)"} — ${executed} étape(s), session ${sessionKind}${dryRun ? " (dry-run)" : ""}`,
    );
    return { ok: true, executed, session: sessionKind };
  } finally {
    if (session instanceof RustSession) await session.close();
  }
}

/** Charge puis exécute un fichier de recette. */
export async function runRecipeFile(file, options = {}) {
  const root = options.root ?? DEFAULT_ROOT;
  const full = resolvePath(root, file);
  const recipe = JSON.parse(readFileSync(full, "utf8"));
  return runRecipe(recipe, { ...options, root });
}

function parseArgs(argv) {
  const options = { file: null, session: null, dryRun: false, rustBin: null, noBuild: false, vars: {} };
  for (let i = 0; i < argv.length; i += 1) {
    const arg = argv[i];
    if (arg === "--session") options.session = argv[++i];
    else if (arg === "--dry-run") options.dryRun = true;
    else if (arg === "--rust-bin") options.rustBin = argv[++i];
    else if (arg === "--no-build") options.noBuild = true;
    else if (arg === "--var") {
      const pair = argv[++i] ?? "";
      const eq = pair.indexOf("=");
      if (eq <= 0) {
        console.error(`recipe_runner : --var attend clé=valeur (reçu « ${pair} »)`);
        process.exit(2);
      }
      options.vars[pair.slice(0, eq)] = pair.slice(eq + 1);
    } else if (arg === "--help" || arg === "-h") {
      console.log(
        "Usage : node tools/compare/recipe_runner.mjs <recette.json> [--session mock|rust] [--dry-run] [--var k=v] [--rust-bin <cli>] [--no-build]",
      );
      process.exit(0);
    } else if (!options.file) options.file = arg;
    else {
      console.error(`recipe_runner : argument inconnu « ${arg} »`);
      process.exit(2);
    }
  }
  if (!options.file) {
    console.error("recipe_runner : fichier de recette JSON requis");
    process.exit(2);
  }
  return options;
}

async function main() {
  const args = parseArgs(process.argv.slice(2));
  try {
    await runRecipeFile(args.file, {
      session: args.session,
      dryRun: args.dryRun,
      rustBin: args.rustBin,
      noBuild: args.noBuild,
      vars: args.vars,
    });
  } catch (error) {
    console.error(`recipe_runner : ${error.message}`);
    process.exit(1);
  }
}

if (path.resolve(process.argv[1] ?? "") === fileURLToPath(import.meta.url)) {
  await main();
}
