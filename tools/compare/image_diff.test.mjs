import test from "node:test";
import assert from "node:assert/strict";
import { mkdtempSync, writeFileSync, readFileSync, rmSync } from "node:fs";
import { spawnSync } from "node:child_process";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { encodePng, decodePng } from "./png.mjs";
import { compareImages, compareFiles } from "./image_diff.mjs";

const HERE = path.dirname(fileURLToPath(import.meta.url));
const CLI = path.join(HERE, "image_diff.mjs");

function solidPng(width, height, [r, g, b, a = 255]) {
  const rgba = Buffer.alloc(width * height * 4);
  for (let i = 0; i < width * height; i += 1) {
    rgba[i * 4] = r;
    rgba[i * 4 + 1] = g;
    rgba[i * 4 + 2] = b;
    rgba[i * 4 + 3] = a;
  }
  return encodePng(width, height, rgba);
}

test("PNG aller-retour RGBA8", () => {
  const png = solidPng(3, 2, [10, 20, 30, 128]);
  const decoded = decodePng(png);
  assert.equal(decoded.width, 3);
  assert.equal(decoded.height, 2);
  assert.equal(decoded.rgba.length, 3 * 2 * 4);
  assert.deepEqual([...decoded.rgba.subarray(0, 4)], [10, 20, 30, 128]);
});

test("images identiques : métriques neutres", () => {
  const a = solidPng(4, 4, [120, 80, 40, 255]);
  const b = solidPng(4, 4, [120, 80, 40, 255]);
  const { metrics, diffRgba } = compareImages(a, b, { diff: true });
  assert.equal(metrics.width, 4);
  assert.equal(metrics.height, 4);
  assert.equal(metrics.pixels, 16);
  assert.equal(metrics.rmse, 0);
  assert.equal(metrics.mae, 0);
  assert.equal(metrics.max_diff, 0);
  assert.equal(metrics.different_pixels, 0);
  assert.equal(metrics.alpha_max_diff, 0);
  assert.equal(metrics.ssim, 1);
  assert.equal(metrics.delta_e76_mean, 0);
  assert.equal(metrics.delta_e76_max, 0);
  assert.deepEqual([...diffRgba.subarray(0, 4)], [0, 0, 0, 255]);
});

test("un pixel modifié : RMSE/SSIM/ΔE76 réagissent et diff PNG est décodable", () => {
  const a = solidPng(2, 2, [0, 0, 0, 255]);
  const rgbaB = Buffer.from([0, 0, 0, 255, 255, 0, 0, 255, 0, 0, 0, 255, 0, 0, 0, 255]);
  const b = encodePng(2, 2, rgbaB);
  const tmp = mkdtempSync(path.join(os.tmpdir(), "pixelity-diff-"));
  try {
    const fileA = path.join(tmp, "a.png");
    const fileB = path.join(tmp, "b.png");
    const diffFile = path.join(tmp, "diff.png");
    writeFileSync(fileA, a);
    writeFileSync(fileB, b);
    const metrics = compareFiles(fileA, fileB, { diff: true, diffPath: diffFile, gain: 2 });
    assert.ok(metrics.rmse > 0 && metrics.rmse < 1);
    assert.equal(metrics.max_diff, 255);
    assert.equal(metrics.different_pixels, 1);
    assert.ok(metrics.ssim < 1);
    assert.ok(metrics.ssim > 0);
    assert.ok(metrics.delta_e76_max > 50);
    assert.ok(metrics.delta_e76_mean > 0);
    const decodedDiff = decodePng(readFileSync(diffFile));
    assert.equal(decodedDiff.width, 2);
    assert.equal(decodedDiff.height, 2);
    assert.equal(decodedDiff.rgba[4], 255, "pixel rouge du diff (255×gain borné à 255)");
    assert.equal(decodedDiff.rgba[0], 0);
  } finally {
    rmSync(tmp, { recursive: true, force: true });
  }
});

test("alpha compté séparément et dimensions différentes rejetées", () => {
  const a = solidPng(2, 2, [50, 60, 70, 0]);
  const b = solidPng(2, 2, [50, 60, 70, 255]);
  const { metrics } = compareImages(a, b);
  assert.equal(metrics.rmse, 0);
  assert.equal(metrics.alpha_max_diff, 255);
  assert.throws(() => compareImages(a, solidPng(3, 2, [0, 0, 0, 255])), /dimensions différentes/);
});

test("CLI : --json, --diff et seuils (code 0/1/2)", () => {
  const tmp = mkdtempSync(path.join(os.tmpdir(), "pixelity-diff-cli-"));
  try {
    const fileA = path.join(tmp, "a.png");
    const fileB = path.join(tmp, "b.png");
    const diffFile = path.join(tmp, "diff.png");
    writeFileSync(fileA, solidPng(3, 3, [10, 10, 10, 255]));
    writeFileSync(fileB, solidPng(3, 3, [20, 10, 10, 255]));
    const okSame = spawnSync(process.execPath, [CLI, fileA, fileA, "--max-rmse", "0", "--min-ssim", "1"], {
      encoding: "utf8",
    });
    assert.equal(okSame.status, 0, okSame.stderr);
    const drift = spawnSync(process.execPath, [CLI, fileA, fileB, "--max-rmse", "0"], {
      encoding: "utf8",
    });
    assert.equal(drift.status, 1);
    assert.match(drift.stderr, /seuil/);
    const json = spawnSync(process.execPath, [CLI, fileA, fileB, "--json", "--diff", diffFile], {
      encoding: "utf8",
    });
    assert.equal(json.status, 0, json.stderr);
    const metrics = JSON.parse(json.stdout);
    assert.ok(metrics.rmse > 0);
    assert.ok(readFileSync(diffFile).length > 0);
    const missing = spawnSync(process.execPath, [CLI, fileA], { encoding: "utf8" });
    assert.equal(missing.status, 2);
  } finally {
    rmSync(tmp, { recursive: true, force: true });
  }
});
