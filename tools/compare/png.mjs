/**
 * Codec PNG minimal en Node stdlib (zlib uniquement) pour tools/compare.
 *
 * Limites documentées : PNG 8 bits non entrelacés, types couleur 0 (gris),
 * 2 (RGB), 3 (palette + PLTE/tRNS), 4 (gris+alpha), 6 (RGBA). Rejette
 * explicitement les autres variantes (16 bits, entrelacement Adam7) avec une
 * erreur claire. Aucune dépendance externe.
 */

import { deflateSync, inflateSync } from "node:zlib";

const SIGNATURE = Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]);

let crcTable = null;
function makeCrcTable() {
  const table = new Uint32Array(256);
  for (let n = 0; n < 256; n += 1) {
    let c = n;
    for (let k = 0; k < 8; k += 1) c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1;
    table[n] = c >>> 0;
  }
  return table;
}

function crc32(buffer) {
  if (!crcTable) crcTable = makeCrcTable();
  let crc = 0xffffffff;
  for (let i = 0; i < buffer.length; i += 1) {
    crc = crcTable[(crc ^ buffer[i]) & 0xff] ^ (crc >>> 8);
  }
  return (crc ^ 0xffffffff) >>> 0;
}

function paeth(a, b, c) {
  const p = a + b - c;
  const pa = Math.abs(p - a);
  const pb = Math.abs(p - b);
  const pc = Math.abs(p - c);
  if (pa <= pb && pa <= pc) return a;
  if (pb <= pc) return b;
  return c;
}

function channelsFor(colorType) {
  switch (colorType) {
    case 0:
      return 1;
    case 2:
      return 3;
    case 3:
      return 1;
    case 4:
      return 2;
    case 6:
      return 4;
    default:
      throw new Error(`PNG : type couleur ${colorType} non supporté`);
  }
}

/** Décode un PNG 8 bits non entrelacé en RGBA8. */
export function decodePng(buffer) {
  const data = Buffer.isBuffer(buffer) ? buffer : Buffer.from(buffer);
  if (data.length < 8 || !data.subarray(0, 8).equals(SIGNATURE)) {
    throw new Error("PNG : signature invalide");
  }
  let offset = 8;
  let ihdr = null;
  let palette = null;
  let trns = null;
  const idat = [];
  while (offset + 8 <= data.length) {
    const length = data.readUInt32BE(offset);
    const type = data.subarray(offset + 4, offset + 8).toString("ascii");
    const start = offset + 8;
    const end = start + length;
    if (end + 4 > data.length) throw new Error(`PNG : chunk ${type} tronqué`);
    const chunk = data.subarray(start, end);
    if (type === "IHDR") {
      if (length !== 13) throw new Error("PNG : IHDR de taille invalide");
      ihdr = {
        width: chunk.readUInt32BE(0),
        height: chunk.readUInt32BE(4),
        bitDepth: chunk[8],
        colorType: chunk[9],
        compression: chunk[10],
        filter: chunk[11],
        interlace: chunk[12],
      };
    } else if (type === "PLTE") {
      palette = [];
      for (let i = 0; i + 2 < chunk.length; i += 3) {
        palette.push([chunk[i], chunk[i + 1], chunk[i + 2], 255]);
      }
    } else if (type === "tRNS") {
      trns = Buffer.from(chunk);
    } else if (type === "IDAT") {
      idat.push(Buffer.from(chunk));
    } else if (type === "IEND") {
      break;
    }
    offset = end + 4;
  }
  if (!ihdr) throw new Error("PNG : IHDR absent");
  if (ihdr.width <= 0 || ihdr.height <= 0) throw new Error("PNG : dimensions invalides");
  if (ihdr.bitDepth !== 8) {
    throw new Error(`PNG : profondeur ${ihdr.bitDepth} non supportée (8 bits seulement)`);
  }
  if (ihdr.compression !== 0 || ihdr.filter !== 0) {
    throw new Error("PNG : méthode de compression/filtre non supportée");
  }
  if (ihdr.interlace !== 0) {
    throw new Error("PNG : entrelacement Adam7 non supporté");
  }
  if (idat.length === 0) throw new Error("PNG : aucun IDAT");
  const bpp = channelsFor(ihdr.colorType);
  if (ihdr.colorType === 3 && !palette) throw new Error("PNG : palette PLTE absente");
  const stride = ihdr.width * bpp;
  const raw = inflateSync(Buffer.concat(idat));
  if (raw.length < (stride + 1) * ihdr.height) {
    throw new Error("PNG : données IDAT insuffisantes");
  }
  const pixels = Buffer.alloc(stride * ihdr.height);
  let pos = 0;
  for (let y = 0; y < ihdr.height; y += 1) {
    const filter = raw[pos];
    pos += 1;
    const rowStart = y * stride;
    for (let x = 0; x < stride; x += 1) {
      const byte = raw[pos + x];
      const left = x >= bpp ? pixels[rowStart + x - bpp] : 0;
      const up = y > 0 ? pixels[rowStart - stride + x] : 0;
      const upLeft = y > 0 && x >= bpp ? pixels[rowStart - stride + x - bpp] : 0;
      let value;
      switch (filter) {
        case 0:
          value = byte;
          break;
        case 1:
          value = byte + left;
          break;
        case 2:
          value = byte + up;
          break;
        case 3:
          value = byte + Math.floor((left + up) / 2);
          break;
        case 4:
          value = byte + paeth(left, up, upLeft);
          break;
        default:
          throw new Error(`PNG : filtre ${filter} inconnu ligne ${y}`);
      }
      pixels[rowStart + x] = value & 0xff;
    }
    pos += stride;
  }

  let transparentGray = null;
  const trnsRgb = { r: null, g: null, b: null };
  if (trns) {
    if (ihdr.colorType === 0 && trns.length >= 2) transparentGray = trns.readUInt16BE(0);
    if (ihdr.colorType === 2 && trns.length >= 6) {
      trnsRgb.r = trns.readUInt16BE(0);
      trnsRgb.g = trns.readUInt16BE(2);
      trnsRgb.b = trns.readUInt16BE(4);
    }
    if (ihdr.colorType === 3) {
      for (let i = 0; i < palette.length; i += 1) {
        palette[i][3] = i < trns.length ? trns[i] : 255;
      }
    }
  }

  const rgba = Buffer.alloc(ihdr.width * ihdr.height * 4);
  let src = 0;
  let dst = 0;
  for (let p = 0; p < ihdr.width * ihdr.height; p += 1) {
    let r;
    let g;
    let b;
    let a = 255;
    if (ihdr.colorType === 0) {
      r = g = b = pixels[src];
      if (transparentGray !== null && r === transparentGray) a = 0;
    } else if (ihdr.colorType === 2) {
      r = pixels[src];
      g = pixels[src + 1];
      b = pixels[src + 2];
      if (trnsRgb.r !== null && r === trnsRgb.r && g === trnsRgb.g && b === trnsRgb.b) a = 0;
    } else if (ihdr.colorType === 3) {
      const entry = palette[pixels[src]];
      if (!entry) throw new Error("PNG : index de palette hors limites");
      [r, g, b, a] = entry;
    } else if (ihdr.colorType === 4) {
      r = g = b = pixels[src];
      a = pixels[src + 1];
    } else {
      r = pixels[src];
      g = pixels[src + 1];
      b = pixels[src + 2];
      a = pixels[src + 3];
    }
    rgba[dst] = r;
    rgba[dst + 1] = g;
    rgba[dst + 2] = b;
    rgba[dst + 3] = a;
    src += bpp;
    dst += 4;
  }
  return { width: ihdr.width, height: ihdr.height, rgba };
}

function chunk(type, payload) {
  const length = Buffer.alloc(4);
  length.writeUInt32BE(payload.length, 0);
  const typeBuffer = Buffer.from(type, "ascii");
  const crcBuffer = Buffer.alloc(4);
  crcBuffer.writeUInt32BE(crc32(Buffer.concat([typeBuffer, payload])), 0);
  return Buffer.concat([length, typeBuffer, payload, crcBuffer]);
}

/** Encode un buffer RGBA8 en PNG (type 6, filtre 0, non entrelacé). */
export function encodePng(width, height, rgba) {
  if (!Number.isInteger(width) || !Number.isInteger(height) || width <= 0 || height <= 0) {
    throw new Error("PNG encode : dimensions invalides");
  }
  if (rgba.length !== width * height * 4) {
    throw new Error("PNG encode : buffer RGBA de taille incorrecte");
  }
  const ihdr = Buffer.alloc(13);
  ihdr.writeUInt32BE(width, 0);
  ihdr.writeUInt32BE(height, 4);
  ihdr[8] = 8;
  ihdr[9] = 6;
  ihdr[10] = 0;
  ihdr[11] = 0;
  ihdr[12] = 0;
  const stride = width * 4;
  const pixels = Buffer.isBuffer(rgba)
    ? rgba
    : Buffer.from(rgba.buffer, rgba.byteOffset, rgba.byteLength);
  const raw = Buffer.alloc((stride + 1) * height);
  for (let y = 0; y < height; y += 1) {
    raw[y * (stride + 1)] = 0;
    pixels.copy(raw, y * (stride + 1) + 1, y * stride, (y + 1) * stride);
  }
  const idat = deflateSync(raw, { level: 9 });
  return Buffer.concat([
    SIGNATURE,
    chunk("IHDR", ihdr),
    chunk("IDAT", idat),
    chunk("IEND", Buffer.alloc(0)),
  ]);
}
