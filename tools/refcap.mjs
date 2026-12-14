#!/usr/bin/env node
/**
 * refcap — collecte du matériel de référence (hors dépôt).
 *
 * Usage :
 *   node tools/refcap.mjs list
 *   node tools/refcap.mjs fetch --date 2026-12-14 [--limit 400] [--min 64]
 *   node tools/refcap.mjs manifest
 *
 * Écrit uniquement dans <repo>/reference/. Voir docs/reference/CAPTURE.md.
 */

import { mkdir, readFile, readdir, writeFile } from "node:fs/promises";
import { existsSync } from "node:fs";
import { createHash } from "node:crypto";
import { execFileSync } from "node:child_process";
import path from "node:path";
import process from "node:process";
import { fileURLToPath } from "node:url";

const HERE = path.dirname(fileURLToPath(import.meta.url));
const ROOT = path.resolve(HERE, "..");
const REF = path.join(ROOT, "reference");
const SOURCES = path.join(REF, "sources.txt");
const UA = "refcap/1.0 (internal research; contact: local)";

const EXT = {
  "image/png": "png",
  "image/jpeg": "jpg",
  "image/webp": "webp",
  "image/avif": "avif",
  "image/gif": "gif",
  "image/svg+xml": "svg",
};

const args = process.argv.slice(2);
const cmd = args[0] ?? "list";
const opt = (name, fallback = undefined) => {
  const i = args.indexOf(`--${name}`);
  return i > -1 && args[i + 1] ? args[i + 1] : fallback;
};

const LOCALE_SEGMENTS = new Set(["mac", "macos", "ipados", "ios", "en", "us", "en-euro", "welcome"]);

/** Slug stable et unique par page : dernier segment signifiant du chemin. */
function slugify(url) {
  const u = new URL(url);
  const parts = u.pathname.split("/").filter(Boolean);
  const meaningful = parts.filter((p) => !LOCALE_SEGMENTS.has(p.toLowerCase()));
  const tail = (meaningful.at(-1) ?? parts.at(-1) ?? "page").replace(/\.[a-z]+$/i, "");
  const host = u.hostname.replace(/^www\./, "").split(".")[0];
  return `${host}__${tail}`.replace(/[^a-z0-9_-]+/gi, "-").slice(0, 90);
}

/** Garde-fou : on n'écrit jamais hors de reference/. */
function guard(target) {
  const rel = path.relative(REF, path.resolve(target));
  if (rel.startsWith("..") || path.isAbsolute(rel)) {
    throw new Error(`refus d'écrire hors de reference/ : ${target}`);
  }
}

async function ensureRef() {
  await mkdir(path.join(REF, "captures"), { recursive: true });
  try {
    execFileSync("git", ["check-ignore", "-q", "reference"], { cwd: ROOT, stdio: "ignore" });
  } catch {
    console.warn("⚠️  reference/ n'est PAS ignoré par git. Vérifie .gitignore avant toute capture.");
  }
}

async function readSources() {
  if (!existsSync(SOURCES)) {
    console.log(
      `Aucune source : crée ${path.relative(ROOT, SOURCES)} (modèle : tools/sources.example.txt).`
    );
    return [];
  }
  const raw = await readFile(SOURCES, "utf8");
  return raw
    .split("\n")
    .map((l) => l.trim())
    .filter((l) => l && !l.startsWith("#"));
}

/**
 * Les pages `pixelmator.com` sont désormais servies par Apple et leurs images vivent
 * sur `www.apple.com`. On tente l'hôte d'origine puis le miroir.
 */
function hostCandidates(url) {
  const u = new URL(url);
  if (u.hostname.endsWith("pixelmator.com")) {
    const mirror = new URL(u.pathname + u.search, "https://www.apple.com").toString();
    return [url, mirror];
  }
  return [url];
}

async function fetchImage(url) {
  let lastErr;
  for (const candidate of hostCandidates(url)) {
    try {
      const res = await fetch(candidate, { headers: { "user-agent": UA } });
      if (!res.ok) throw new Error(`HTTP ${res.status}`);
      return { res, candidate };
    } catch (err) {
      lastErr = err;
    }
  }
  throw lastErr;
}

function attr(tag, name) {
  const re = new RegExp(`\\b${name}\\s*=\\s*("([^"]*)"|'([^']*)')`, "i");
  const m = tag.match(re);
  return m ? (m[2] ?? m[3] ?? "").trim() : undefined;
}

/** Choisit la plus grande variante d'un srcset. */
function largestFromSrcset(srcset) {
  let best;
  let bestScore = -1;
  for (const part of srcset.split(",")) {
    const [url, descriptor = "1x"] = part.trim().split(/\s+/);
    if (!url) continue;
    const score = parseFloat(descriptor) || 1;
    if (score > bestScore) {
      bestScore = score;
      best = url;
    }
  }
  return best;
}

/** Images principales d'une page : <img>, <source>, hors icônes et data URI. */
function extractImages(html, baseUrl) {
  const found = new Map();

  for (const m of html.matchAll(/<img\b([^>]*)>/gi)) {
    const tag = m[0];
    const src = attr(tag, "src") ?? largestFromSrcset(attr(tag, "srcset") ?? "");
    if (!src || src.startsWith("data:")) continue;
    const w = Number(attr(tag, "width") ?? 0);
    const h = Number(attr(tag, "height") ?? 0);
    let url;
    try {
      url = new URL(src.replace(/&amp;/g, "&"), baseUrl).toString();
    } catch {
      continue;
    }
    found.set(url, { url, width: w || undefined, height: h || undefined, alt: attr(tag, "alt") });
  }

  for (const m of html.matchAll(/<source\b([^>]*)>/gi)) {
    const src = largestFromSrcset(attr(m[0], "srcset") ?? "");
    if (!src) continue;
    try {
      const url = new URL(src.replace(/&amp;/g, "&"), baseUrl).toString();
      if (!found.has(url)) found.set(url, { url, alt: attr(m[0], "media") });
    } catch {
      /* ignore */
    }
  }

  return [...found.values()];
}

async function cmdList() {
  const sources = await readSources();
  if (!sources.length) return;
  console.log(`${sources.length} source(s) :`);
  for (const s of sources) console.log(`  ${slugify(s).padEnd(46)} ${s}`);
}

async function cmdFetch() {
  const date = opt("date", new Date().toISOString().slice(0, 10));
  const limit = Number(opt("limit", "400"));
  const minSize = Number(opt("min", "64"));

  const sources = await readSources();
  if (!sources.length) return;

  await ensureRef();
  const outDir = path.join(REF, "captures", date);
  guard(outDir);
  await mkdir(outDir, { recursive: true });

  const entries = [];
  const seen = new Set();
  let count = 0;

  for (const source of sources) {
    process.stdout.write(`→ ${source}\n`);
    let html;
    try {
      const res = await fetch(source, { headers: { "user-agent": UA } });
      if (!res.ok) throw new Error(`HTTP ${res.status}`);
      html = await res.text();
    } catch (err) {
      console.warn(`  ! page ignorée : ${err.message}`);
      continue;
    }

    const images = extractImages(html, source);
    let kept = 0;

    for (const [i, img] of images.entries()) {
      if (count >= limit) break;
      if (seen.has(img.url)) continue;
      if (img.width && img.height && Math.max(img.width, img.height) < minSize) continue;

      try {
        const { res, candidate } = await fetchImage(img.url);
        const buf = Buffer.from(await res.arrayBuffer());
        const type = (res.headers.get("content-type") ?? "").split(";")[0].trim().toLowerCase();
        const ext = EXT[type];
        if (!ext) throw new Error(`type non image (${type || "inconnu"})`);
        if (buf.length < 2048 && ext !== "svg") throw new Error("image trop petite (icône)");

        const name = `${slugify(source)}__${String(i).padStart(2, "0")}.${ext}`;
        const file = path.join(outDir, name);
        guard(file);
        await writeFile(file, buf);

        seen.add(img.url);
        entries.push({
          file: path.relative(REF, file),
          source_url: source,
          image_url: candidate,
          image_url_declared: candidate === img.url ? undefined : img.url,
          origin: source.includes("support.apple.com") ? "guide" : "site",
          feature: null,
          state: null,
          alt: img.alt ?? null,
          declared_size: img.width && img.height ? `${img.width}x${img.height}` : null,
          content_type: type,
          bytes: buf.length,
          sha256: createHash("sha256").update(buf).digest("hex"),
          captured_at: new Date().toISOString(),
        });
        count += 1;
        kept += 1;
      } catch (err) {
        console.warn(`  · ignorée (${img.url.slice(0, 70)}…) : ${err.message}`);
      }
    }
    console.log(`  ${kept}/${images.length} image(s) retenue(s)`);
  }

  await writeFile(
    path.join(outDir, "entries.json"),
    JSON.stringify({ date, entries }, null, 2) + "\n"
  );
  console.log(`\n${count} image(s) → ${path.relative(ROOT, outDir)}`);
  console.log("Renseigne `feature` et `state` dans entries.json, puis : node tools/refcap.mjs manifest");
}

async function cmdManifest() {
  const dir = path.join(REF, "captures");
  if (!existsSync(dir)) {
    console.log("Aucune capture.");
    return;
  }
  const dates = (await readdir(dir, { withFileTypes: true }))
    .filter((d) => d.isDirectory())
    .map((d) => d.name)
    .sort();

  const entries = [];
  for (const d of dates) {
    try {
      const raw = await readFile(path.join(dir, d, "entries.json"), "utf8");
      entries.push(...JSON.parse(raw).entries);
    } catch {
      console.warn(`  ! ${d} : entries.json absent ou illisible`);
    }
  }

  const manifest = {
    generated_at: new Date().toISOString(),
    app_version_observed: process.env.PIXELMATOR_VERSION ?? null,
    note: "Fichier local, jamais committé. Voir docs/reference/CAPTURE.md.",
    entries,
  };
  guard(path.join(REF, "manifest.json"));
  await writeFile(path.join(REF, "manifest.json"), JSON.stringify(manifest, null, 2) + "\n");
  console.log(`${entries.length} entrée(s) → reference/manifest.json`);
}

switch (cmd) {
  case "list":
    await cmdList();
    break;
  case "fetch":
    await cmdFetch();
    break;
  case "manifest":
    await cmdManifest();
    break;
  default:
    console.log("Usage : node tools/refcap.mjs <list|fetch|manifest> [--date YYYY-MM-DD] [--limit N] [--min PX]");
    process.exitCode = 1;
}
