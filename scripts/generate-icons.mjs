import fs from "node:fs";
import path from "node:path";
import zlib from "node:zlib";

const iconsDir = path.resolve("src-tauri/icons");
fs.mkdirSync(iconsDir, { recursive: true });

// CRC32 table for PNG chunk generation
const crcTable = new Uint32Array(256);
for (let i = 0; i < 256; i++) {
  let c = i;
  for (let k = 0; k < 8; k++) {
    c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1;
  }
  crcTable[i] = c >>> 0;
}

function crc32(buf) {
  let crc = 0xffffffff;
  for (let i = 0; i < buf.length; i++) {
    crc = crcTable[(crc ^ buf[i]) & 0xff] ^ (crc >>> 8);
  }
  return (crc ^ 0xffffffff) >>> 0;
}

function pngChunk(type, data) {
  const len = Buffer.alloc(4);
  len.writeUInt32BE(data.length, 0);
  const typeBuf = Buffer.from(type, "ascii");
  const crcBuf = Buffer.alloc(4);
  crcBuf.writeUInt32BE(crc32(Buffer.concat([typeBuf, data])), 0);
  return Buffer.concat([len, typeBuf, data, crcBuf]);
}

function encodePng(width, height, rgba) {
  const signature = Buffer.from([137, 80, 78, 71, 13, 10, 26, 10]);
  const ihdr = Buffer.alloc(13);
  ihdr.writeUInt32BE(width, 0);
  ihdr.writeUInt32BE(height, 4);
  ihdr[8] = 8; // bit depth
  ihdr[9] = 6; // RGBA
  ihdr[10] = 0;
  ihdr[11] = 0;
  ihdr[12] = 0;

  const stride = width * 4;
  const raw = Buffer.alloc((stride + 1) * height);
  for (let y = 0; y < height; y++) {
    const rowStart = y * (stride + 1);
    raw[rowStart] = 0; // filter type 0
    rgba.copy(raw, rowStart + 1, y * stride, (y + 1) * stride);
  }
  const compressed = zlib.deflateSync(raw, { level: 9 });
  return Buffer.concat([
    signature,
    pngChunk("IHDR", ihdr),
    pngChunk("IDAT", compressed),
    pngChunk("IEND", Buffer.alloc(0)),
  ]);
}

function blendPixel(rgba, size, x, y, r, g, b, a) {
  if (x < 0 || y < 0 || x >= size || y >= size || a <= 0) return;
  const idx = (y * size + x) * 4;
  const srcA = Math.min(1, Math.max(0, a));
  const dstA = rgba[idx + 3] / 255;
  const outA = srcA + dstA * (1 - srcA);
  if (outA <= 0) return;
  rgba[idx] = Math.round((r * srcA + rgba[idx] * dstA * (1 - srcA)) / outA);
  rgba[idx + 1] = Math.round((g * srcA + rgba[idx + 1] * dstA * (1 - srcA)) / outA);
  rgba[idx + 2] = Math.round((b * srcA + rgba[idx + 2] * dstA * (1 - srcA)) / outA);
  rgba[idx + 3] = Math.round(outA * 255);
}

function distToSegment(px, py, x1, y1, x2, y2) {
  const dx = x2 - x1;
  const dy = y2 - y1;
  const lenSq = dx * dx + dy * dy;
  if (lenSq === 0) return Math.hypot(px - x1, py - y1);
  const t = Math.max(0, Math.min(1, ((px - x1) * dx + (py - y1) * dy) / lenSq));
  return Math.hypot(px - (x1 + t * dx), py - (y1 + t * dy));
}

function renderIcon(size) {
  const rgba = Buffer.alloc(size * size * 4);
  const pad = size * 0.08;
  const half = size / 2 - pad;
  const radius = size * 0.22;

  // Rounded dark slate tile with subtle cobalt-teal top highlight + precision gauge glyph
  for (let y = 0; y < size; y++) {
    for (let x = 0; x < size; x++) {
      const cx = x + 0.5 - size / 2;
      const cy = y + 0.5 - size / 2;
      const qx = Math.abs(cx) - (half - radius);
      const qy = Math.abs(cy) - (half - radius);
      const sdf = Math.hypot(Math.max(qx, 0), Math.max(qy, 0)) + Math.min(Math.max(qx, qy), 0) - radius;

      if (sdf < 1.0) {
        const alpha = Math.max(0, Math.min(1, 0.5 - sdf));
        const grad = (y / size);
        const r = Math.round(18 + grad * 10);
        const g = Math.round(25 + grad * 12);
        const b = Math.round(38 + grad * 16);
        blendPixel(rgba, size, x, y, r, g, b, alpha);
      }

      // Gauge arc centered slightly lower
      const gx = x + 0.5 - size * 0.5;
      const gy = y + 0.5 - size * 0.56;
      const dist = Math.hypot(gx, gy);
      const arcR = size * 0.28;
      const strokeW = Math.max(1.2, size * 0.055);
      const angle = Math.atan2(gy, gx); // -PI..PI; top arc is around -PI..0, plus slight wrap
      const inArc = angle <= 0.45 || angle >= Math.PI - 0.45;
      if (inArc) {
        const arcDist = Math.abs(dist - arcR) - strokeW * 0.5;
        if (arcDist < 1.0) {
          const a = Math.max(0, Math.min(1, 0.5 - arcDist));
          // Left-to-right cobalt-teal to green highlight
          const isAccent = gx > 0 && gy > -size * 0.06;
          if (isAccent) {
            blendPixel(rgba, size, x, y, 52, 211, 153, a);
          } else {
            blendPixel(rgba, size, x, y, 125, 198, 255, a);
          }
        }
      }

      // Needle
      const nx1 = size * 0.5;
      const ny1 = size * 0.56;
      const nx2 = size * 0.67;
      const ny2 = size * 0.37;
      const nDist = distToSegment(x + 0.5, y + 0.5, nx1, ny1, nx2, ny2) - Math.max(1.0, size * 0.036);
      if (nDist < 1.0) {
        const a = Math.max(0, Math.min(1, 0.5 - nDist));
        blendPixel(rgba, size, x, y, 245, 248, 255, a);
      }

      // Center pivot
      const pivotDist = dist - Math.max(1.3, size * 0.055);
      if (pivotDist < 1.0) {
        const a = Math.max(0, Math.min(1, 0.5 - pivotDist));
        blendPixel(rgba, size, x, y, 245, 248, 255, a);
      }
    }
  }
  return encodePng(size, size, rgba);
}

fs.writeFileSync(path.join(iconsDir, "32x32.png"), renderIcon(32));
fs.writeFileSync(path.join(iconsDir, "128x128.png"), renderIcon(128));
fs.writeFileSync(path.join(iconsDir, "128x128@2x.png"), renderIcon(256));
fs.writeFileSync(path.join(iconsDir, "icon.png"), renderIcon(512));

function buildIcns(entries) {
  const chunks = [];
  let totalLen = 8;
  for (const [osType, pngBuf] of entries) {
    const header = Buffer.alloc(8);
    header.write(osType, 0, 4, "ascii");
    header.writeUInt32BE(8 + pngBuf.length, 4);
    chunks.push(header, pngBuf);
    totalLen += 8 + pngBuf.length;
  }
  const fileHeader = Buffer.alloc(8);
  fileHeader.write("icns", 0, 4, "ascii");
  fileHeader.writeUInt32BE(totalLen, 4);
  return Buffer.concat([fileHeader, ...chunks]);
}

// Clean up any partial iconset directory from earlier runs
fs.rmSync(path.join(iconsDir, "Metered.iconset"), { recursive: true, force: true });

const icnsBuf = buildIcns([
  ["ic11", renderIcon(32)],
  ["ic12", renderIcon(64)],
  ["ic07", renderIcon(128)],
  ["ic08", renderIcon(256)],
  ["ic09", renderIcon(512)],
  ["ic10", renderIcon(1024)],
]);
fs.writeFileSync(path.join(iconsDir, "icon.icns"), icnsBuf);
console.log("Generated Tauri icons in src-tauri/icons/");
