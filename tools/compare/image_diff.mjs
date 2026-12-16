#!/usr/bin/env node
/**
 * image_diff — comparaison d'images PNG 8 bits sans dépendance externe.
 *
 * Métriques documentées (calculées sur les canaux RGB 8 bits, alpha compté à part) :
 *   - rmse, mae : erreur quadratique/moyenne normalisée sur [0,1] (canaux RGB) ;
 *   - max_diff : écart absolu maximal par canal (0..255) ;
 *   - ssim : SSIM global simple sur la luminance (Rec. 709 linéaire sRGB),
 *     sans fenêtrage local : formules standard (C1=0,01², C2=0,03²) sur
 *     moyennes/variances/covariance globales de l'image — adapté au tri de
 *     régression, pas à une carte SSIM perceptuelle locale ;
 *   - delta_e76 : ΔE CIE76 (sRGB → XYZ D65 → Lab) moyen et max par pixel ;
 *   - different_pixels, alpha_max_diff : pixels dont un canal RGB diffère /
 *     écart alpha maximal.
 *
 * Usage :
 *   node tools/compare/image_diff.mjs a.png b.png [--json] [--diff out.png]
 *     [--gain 4] [--max-rmse 0.01] [--min-ssim 0.995] [--max-delta-e 3]
 *
 * Code retour : 0 si toutes les seuils optionnels sont respectés, 1 si un seuil
 * est dépassé, 2 sur erreur d'entrée/format.
 */

import { readFileSync, writeFileSync } from "node:fs";
import path from "node:path";
import process from "node:process";
import { fileURLToPath } from "node:url";
import { decodePng, encodePng } from "./png.mjs";

function srgbToLinear(value) {
  const c = value / 255;
  return c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4;
}

function rgbToLab(r, g, b) {
  const lr = srgbToLinear(r);
  const lg = srgbToLinear(g);
  const lb = srgbToLinear(b);
  // sRGB D65 → XYZ (Y normalisé à 1 pour le blanc)
  const x = (0.4124564 * lr + 0.3575761 * lg + 0.1804375 * lb) / 0.95047;
  const y = 0.2126729 * lr + 0.7151522 * lg + 0.072175 * lb;
  const z = (0.0193339 * lr + 0.119192 * lg + 0.9503041 * lb) / 1.08883;
  const f = (t) => (t > 0.008856451679035631 ? Math.cbrt(t) : 7.787037037037035 * t + 16 / 116);
  const fx = f(x);
  const fy = f(y);
  const fz = f(z);
  return [116 * fy - 16, 500 * (fx - fy), 200 * (fy - fz)];
}

/**
 * Compare deux PNG (buffers ou chemin via compareFiles).
 * Retourne les métriques et, si demandé, le buffer RGBA du diff.
 */
export function compareImages(bufferA, bufferB, options = {}) {
  const a = decodePng(bufferA);
  const b = decodePng(bufferB);
  if (a.width !== b.width || a.height !== b.height) {
    throw new Error(
      `dimensions différentes : ${a.width}×${a.height} vs ${b.width}×${b.height}`,
    );
  }
  const width = a.width;
  const height = a.height;
  const count = width * height;
  let sumAbs = 0;
  let sumSq = 0;
  let maxDiff = 0;
  let alphaMaxDiff = 0;
  let differentPixels = 0;
  let sumLumaA = 0;
  let sumLumaB = 0;
  let sumLumaA2 = 0;
  let sumLumaB2 = 0;
  let sumLumaAB = 0;
  let sumDE = 0;
  let maxDE = 0;
  const gain = options.gain ?? 4;
  const diffRgba = options.diff ? Buffer.alloc(count * 4) : null;

  for (let i = 0; i < count; i += 1) {
    const o = i * 4;
    const ar = a.rgba[o];
    const ag = a.rgba[o + 1];
    const ab = a.rgba[o + 2];
    const aa = a.rgba[o + 3];
    const br = b.rgba[o];
    const bg = b.rgba[o + 1];
    const bb = b.rgba[o + 2];
    const ba = b.rgba[o + 3];
    const dr = Math.abs(ar - br);
    const dg = Math.abs(ag - bg);
    const db = Math.abs(ab - bb);
    sumAbs += dr + dg + db;
    sumSq += dr * dr + dg * dg + db * db;
    const pixelMax = Math.max(dr, dg, db);
    if (pixelMax > maxDiff) maxDiff = pixelMax;
    if (pixelMax > 0) differentPixels += 1;
    const alphaDiff = Math.abs(aa - ba);
    if (alphaDiff > alphaMaxDiff) alphaMaxDiff = alphaDiff;

    const lumaA =
      0.2126 * srgbToLinear(ar) + 0.7152 * srgbToLinear(ag) + 0.0722 * srgbToLinear(ab);
    const lumaB =
      0.2126 * srgbToLinear(br) + 0.7152 * srgbToLinear(bg) + 0.0722 * srgbToLinear(bb);
    sumLumaA += lumaA;
    sumLumaB += lumaB;
    sumLumaA2 += lumaA * lumaA;
    sumLumaB2 += lumaB * lumaB;
    sumLumaAB += lumaA * lumaB;

    const labA = rgbToLab(ar, ag, ab);
    const labB = rgbToLab(br, bg, bb);
    const de = Math.hypot(labA[0] - labB[0], labA[1] - labB[1], labA[2] - labB[2]);
    sumDE += de;
    if (de > maxDE) maxDE = de;

    if (diffRgba) {
      diffRgba[o] = Math.min(255, Math.round(dr * gain));
      diffRgba[o + 1] = Math.min(255, Math.round(dg * gain));
      diffRgba[o + 2] = Math.min(255, Math.round(db * gain));
      diffRgba[o + 3] = 255;
    }
  }

  const channels = count * 3;
  const mse = sumSq / channels;
  const rmseNormalized = Math.sqrt(mse) / 255;
  const maeNormalized = sumAbs / channels / 255;
  const muA = sumLumaA / count;
  const muB = sumLumaB / count;
  const varA = Math.max(0, sumLumaA2 / count - muA * muA);
  const varB = Math.max(0, sumLumaB2 / count - muB * muB);
  const covAB = sumLumaAB / count - muA * muB;
  const c1 = 0.01 ** 2;
  const c2 = 0.03 ** 2;
  const ssim =
    ((2 * muA * muB + c1) * (2 * covAB + c2)) /
    ((muA * muA + muB * muB + c1) * (varA + varB + c2));

  const metrics = {
    width,
    height,
    pixels: count,
    rmse: Number(rmseNormalized.toFixed(8)),
    mae: Number(maeNormalized.toFixed(8)),
    max_diff: maxDiff,
    different_pixels: differentPixels,
    alpha_max_diff: alphaMaxDiff,
    ssim: Number(ssim.toFixed(8)),
    delta_e76_mean: Number((sumDE / count).toFixed(6)),
    delta_e76_max: Number(maxDE.toFixed(6)),
  };
  return { metrics, diffRgba };
}

export function compareFiles(fileA, fileB, options = {}) {
  const bufferA = readFileSync(fileA);
  const bufferB = readFileSync(fileB);
  const result = compareImages(bufferA, bufferB, options);
  if (options.diffPath && result.diffRgba) {
    const png = encodePng(result.metrics.width, result.metrics.height, result.diffRgba);
    writeFileSync(options.diffPath, png);
  }
  return result.metrics;
}

export function formatMetrics(metrics) {
  return [
    `dimensions       : ${metrics.width} × ${metrics.height} (${metrics.pixels} px)`,
    `RMSE normalisé   : ${metrics.rmse}`,
    `MAE normalisée   : ${metrics.mae}`,
    `écart max/canal  : ${metrics.max_diff} / 255`,
    `pixels différents: ${metrics.different_pixels}${metrics.alpha_max_diff ? ` (alpha max ${metrics.alpha_max_diff})` : ""}`,
    `SSIM global luma : ${metrics.ssim}`,
    `ΔE76 moyen / max : ${metrics.delta_e76_mean} / ${metrics.delta_e76_max}`,
  ].join("\n");
}

function parseArgs(argv) {
  const options = {
    a: null,
    b: null,
    json: false,
    diffPath: null,
    gain: 4,
    maxRmse: null,
    minSsim: null,
    maxDeltaE: null,
  };
  for (let i = 0; i < argv.length; i += 1) {
    const arg = argv[i];
    if (arg === "--json") options.json = true;
    else if (arg === "--diff") options.diffPath = argv[++i];
    else if (arg === "--gain") options.gain = Number(argv[++i]);
    else if (arg === "--max-rmse") options.maxRmse = Number(argv[++i]);
    else if (arg === "--min-ssim") options.minSsim = Number(argv[++i]);
    else if (arg === "--max-delta-e") options.maxDeltaE = Number(argv[++i]);
    else if (arg === "--help" || arg === "-h") {
      console.log(
        "Usage : node tools/compare/image_diff.mjs <a.png> <b.png> [--json] [--diff <out.png>] [--gain 4] [--max-rmse N] [--min-ssim N] [--max-delta-e N]",
      );
      process.exit(0);
    } else if (!options.a) options.a = arg;
    else if (!options.b) options.b = arg;
    else {
      console.error(`image_diff : argument inconnu « ${arg} »`);
      process.exit(2);
    }
  }
  if (!options.a || !options.b) {
    console.error("image_diff : deux fichiers PNG requis");
    process.exit(2);
  }
  return options;
}

function main() {
  const options = parseArgs(process.argv.slice(2));
  let metrics;
  try {
    metrics = compareFiles(options.a, options.b, {
      diffPath: options.diffPath,
      diff: Boolean(options.diffPath),
      gain: Number.isFinite(options.gain) && options.gain > 0 ? options.gain : 4,
    });
  } catch (error) {
    console.error(`image_diff : ${error.message}`);
    process.exit(2);
  }
  if (options.json) {
    console.log(JSON.stringify(metrics, null, 2));
  } else {
    console.log(formatMetrics(metrics));
    if (options.diffPath) console.log(`diff PNG écrit : ${options.diffPath} (gain ×${options.gain})`);
  }
  const failures = [];
  if (options.maxRmse !== null && !(metrics.rmse <= options.maxRmse)) {
    failures.push(`RMSE ${metrics.rmse} > ${options.maxRmse}`);
  }
  if (options.minSsim !== null && !(metrics.ssim >= options.minSsim)) {
    failures.push(`SSIM ${metrics.ssim} < ${options.minSsim}`);
  }
  if (options.maxDeltaE !== null && !(metrics.delta_e76_max <= options.maxDeltaE)) {
    failures.push(`ΔE76 max ${metrics.delta_e76_max} > ${options.maxDeltaE}`);
  }
  if (failures.length > 0) {
    console.error(`image_diff : seuil(s) dépassé(s) : ${failures.join(" ; ")}`);
    process.exit(1);
  }
}

if (path.resolve(process.argv[1] ?? "") === fileURLToPath(import.meta.url)) {
  main();
}
