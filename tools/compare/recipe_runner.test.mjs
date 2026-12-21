import test from "node:test";
import assert from "node:assert/strict";
import { mkdtempSync, writeFileSync, rmSync } from "node:fs";
import { spawnSync } from "node:child_process";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { encodePng } from "./png.mjs";
import {
  DEFAULT_ROOT,
  MockSession,
  runRecipe,
  runRecipeFile,
} from "./recipe_runner.mjs";

const HERE = path.dirname(fileURLToPath(import.meta.url));
const CLI = path.join(HERE, "recipe_runner.mjs");
const quiet = () => {};

test("MockSession : 30 ajouts, 30 undo, 30 redo sans dérive de compteurs", async () => {
  const session = new MockSession();
  let result = await session.execute("snapshot");
  assert.equal(result.layers, 5);
  assert.equal(result.history, 5);
  assert.equal(result.history_index, 4);
  for (let i = 0; i < 30; i += 1) result = await session.execute("add_layer", { name: `C${i}` });
  assert.equal(result.layers, 35);
  assert.equal(result.history, 35);
  assert.equal(result.history_index, 34);
  for (let i = 0; i < 30; i += 1) result = await session.execute("undo");
  assert.equal(result.layers, 5);
  assert.equal(result.history_index, 4);
  assert.equal(result.can_redo, true);
  for (let i = 0; i < 30; i += 1) result = await session.execute("redo");
  assert.equal(result.layers, 35);
  assert.equal(result.history_index, 34);
  assert.equal(result.can_redo, false);
  const refused = await session.execute("inconnu");
  assert.equal(refused.ok, false);
});

test("recette 30 undo/redo rejouée sur mock puis sur session Rust réelle", async () => {
  const recipeFile = path.join(HERE, "recipes", "30_undo_redo.json");
  const mock = await runRecipeFile(recipeFile, { log: quiet });
  assert.equal(mock.ok, true);
  assert.equal(mock.session, "mock");
  const rust = await runRecipeFile(recipeFile, { session: "rust", log: quiet });
  assert.equal(rust.ok, true);
  assert.equal(rust.session, "rust");
});

test("recette smoke : commande shell, variable, session et imageDiff", async () => {
  const tmp = mkdtempSync(path.join(os.tmpdir(), "pixelity-recipe-"));
  try {
    const a = path.join(tmp, "a.png");
    const rgba = Buffer.alloc(2 * 2 * 4, 255);
    writeFileSync(a, encodePng(2, 2, rgba));
    const recipe = {
      schema: 1,
      name: "smoke fixture",
      session: "mock",
      variables: { valeur: "42" },
      steps: [
        {
          type: "command",
          command: "printf '%s-%s\\n' '${valeur}' ok",
          expectExit: 0,
          expectStdoutContains: "42-ok",
        },
        {
          type: "session",
          op: "add_layer",
          kind: "Raster",
          name: "Calque ${valeur}",
          expect: { ok: true, layers: 6, history: 6 },
        },
        {
          type: "session",
          op: "undo",
          expect: { ok: true, layers: 5, history_index: 4 },
        },
        {
          type: "imageDiff",
          a,
          b: a,
          maxRmse: 0,
          minSsim: 1,
          maxDeltaE: 0,
        },
      ],
    };
    const result = await runRecipe(recipe, { root: tmp, log: quiet });
    assert.equal(result.executed, 4);
  } finally {
    rmSync(tmp, { recursive: true, force: true });
  }
});

test("une attente non satisfaite échoue avec un diagnostic clair", async () => {
  const recipe = {
    schema: 1,
    name: "échec attendu",
    session: "mock",
    steps: [{ type: "session", op: "add_layer", expect: { layers: 99 } }],
  };
  await assert.rejects(() => runRecipe(recipe, { log: quiet }), /layers attendu 99/);
});

test("CLI : --dry-run n'exécute rien, une recette réaliste passe", () => {
  const recipeFile = path.join(HERE, "recipes", "30_undo_redo.json");
  const dry = spawnSync(process.execPath, [CLI, recipeFile, "--dry-run"], {
    cwd: DEFAULT_ROOT,
    encoding: "utf8",
  });
  assert.equal(dry.status, 0, dry.stderr);
  assert.match(dry.stdout, /dry-run/);
  assert.match(dry.stdout, /recette OK/);
  const smoke = spawnSync(process.execPath, [CLI, path.join(HERE, "recipes", "smoke_commands.json")], {
    cwd: DEFAULT_ROOT,
    encoding: "utf8",
  });
  assert.equal(smoke.status, 0, smoke.stderr || smoke.stdout);
  assert.match(smoke.stdout, /recette OK/);
});
