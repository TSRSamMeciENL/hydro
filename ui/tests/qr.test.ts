import { test } from "node:test";
import assert from "node:assert/strict";
import { encodeQr, formatBits, qrPath, rsRemainder, versionBits, type Qr } from "../src/lib/qr.ts";

// Known vectors (ISO/IEC 18004 and the thonky.com QR tutorial), and an independent reader below that checks a
// symbol the way a scanner would: format bits, unmasking, the zigzag, de-interleaving, RS syndromes, byte mode.

test("Reed-Solomon: the 1-M 'HELLO WORLD' data gives its known 10 error correction codewords", () => {
  const data = [32, 91, 11, 120, 209, 114, 220, 77, 67, 64, 236, 17, 236, 17, 236, 17];
  assert.deepEqual(rsRemainder(data, 10), [196, 35, 39, 119, 235, 215, 231, 226, 93, 23]);
});

const FORMAT: Record<string, string[]> = {
  L: ["111011111000100", "111001011110011", "111110110101010", "111100010011101", "110011000101111", "110001100011000", "110110001000001", "110100101110110"],
  M: ["101010000010010", "101000100100101", "101111001111100", "101101101001011", "100010111111001", "100000011001110", "100111110010111", "100101010100000"],
};

test("format information matches the standard's table for levels L and M and all 8 masks", () => {
  for (const ecl of ["L", "M"] as const) for (let mask = 0; mask < 8; mask++) assert.equal(formatBits(ecl, mask).toString(2).padStart(15, "0"), FORMAT[ecl][mask], `${ecl}${mask}`);
});

test("version information matches the standard's table (versions 7 to 10)", () => {
  assert.deepEqual([7, 8, 9, 10].map(versionBits), [0x07c94, 0x085bc, 0x09a99, 0x0a4d3]);
});

test("byte mode: 'hydro' at 1-M is mode, count, the bytes, terminator, then 236/17 padding", () => {
  const q = encodeQr("hydro");
  assert.deepEqual([q.version, q.ecl, q.size], [1, "M", 21]);
  assert.deepEqual(read(q).data, [0x40, 0x56, 0x87, 0x96, 0x47, 0x26, 0xf0, 236, 17, 236, 17, 236, 17, 236, 17, 236]);
});

const pairing = (n: number) => {
  const base = "hydro://pair?url=http://fl-pc.tail1.ts.net:7420&code=HYD-7K2P-91QX";
  return base.length >= n ? base.slice(0, n) : base + "x".repeat(n - base.length);
};

test("the smallest version that holds the text at level M: 14 bytes v1, 84 v5, 122 v7, 213 v10", () => {
  assert.equal(encodeQr("a".repeat(14)).version, 1);
  assert.equal(encodeQr("a".repeat(15)).version, 2);
  assert.equal(encodeQr(pairing(84)).version, 5);
  assert.equal(encodeQr(pairing(85)).version, 6);
  assert.equal(encodeQr(pairing(122)).version, 7);
  assert.equal(encodeQr(pairing(213)).version, 10);
  assert.equal(encodeQr(pairing(213)).ecl, "M");
  assert.equal(encodeQr(pairing(214)).ecl, "L");
  assert.throws(() => encodeQr("x".repeat(272)), /too long/);
});

test("symbols read back as their text, for pairing payloads from version 1 to 10", () => {
  for (const text of ["hydro", pairing(66), pairing(84), "hydro://pair?url=http://[fd7a:115c:a1e0::1]:7420&code=HYD-7K2P-91QX ñ", pairing(120), pairing(200), pairing(260)]) {
    const q = encodeQr(text);
    const r = read(q);
    assert.equal(r.text, text, `v${q.version}`);
    assert.equal(r.ecl, q.ecl);
    assert.equal(r.mask, q.mask);
    if (q.version >= 7) assert.equal(r.version, versionBits(q.version));
  }
});

test("the SVG path draws one unit square per dark module inside a 4-module quiet zone", () => {
  const q = encodeQr("hydro");
  const path = qrPath(q);
  const dark = q.modules.flat().filter(Boolean).length;
  assert.equal(path.match(/M/g)?.length, dark);
  assert.ok(path.startsWith("M4 4h1v1h-1z"), "top-left finder corner at (4,4)");
});

// ---- An independent reader ----

const ALIGN: number[][] = [[], [], [6, 18], [6, 22], [6, 26], [6, 30], [6, 34], [6, 22, 38], [6, 24, 42], [6, 26, 46], [6, 28, 50]];
/** Total codewords, then [error correction codewords per block, blocks] for L and M. */
const TABLE: Record<number, [number, Record<"L" | "M", [number, number]>]> = {
  1: [26, { L: [7, 1], M: [10, 1] }],
  2: [44, { L: [10, 1], M: [16, 1] }],
  3: [70, { L: [15, 1], M: [26, 1] }],
  4: [100, { L: [20, 1], M: [18, 2] }],
  5: [134, { L: [26, 1], M: [24, 2] }],
  6: [172, { L: [18, 2], M: [16, 4] }],
  7: [196, { L: [20, 2], M: [18, 4] }],
  8: [242, { L: [24, 2], M: [22, 4] }],
  9: [292, { L: [30, 2], M: [22, 5] }],
  10: [346, { L: [18, 4], M: [26, 5] }],
};
const MASKS = [
  (x: number, y: number) => (x + y) % 2 === 0,
  (_: number, y: number) => y % 2 === 0,
  (x: number) => x % 3 === 0,
  (x: number, y: number) => (x + y) % 3 === 0,
  (x: number, y: number) => (Math.floor(x / 3) + Math.floor(y / 2)) % 2 === 0,
  (x: number, y: number) => ((x * y) % 2) + ((x * y) % 3) === 0,
  (x: number, y: number) => (((x * y) % 2) + ((x * y) % 3)) % 2 === 0,
  (x: number, y: number) => (((x + y) % 2) + ((x * y) % 3)) % 2 === 0,
];

function functionModules(version: number): boolean[][] {
  const size = version * 4 + 17;
  const f = Array.from({ length: size }, () => new Array<boolean>(size).fill(false));
  const fill = (x0: number, y0: number, w: number, h: number) => {
    for (let y = y0; y < y0 + h; y++) for (let x = x0; x < x0 + w; x++) f[y][x] = true;
  };
  fill(0, 0, 9, 9); // finder, separator, format
  fill(size - 8, 0, 8, 9);
  fill(0, size - 8, 9, 8);
  fill(6, 0, 1, size); // timing
  fill(0, 6, size, 1);
  const pos = ALIGN[version];
  for (const ay of pos) for (const ax of pos) {
    const corner = (ax === 6 && ay === 6) || (ax === 6 && ay === pos.at(-1)) || (ax === pos.at(-1) && ay === 6);
    if (!corner) fill(ax - 2, ay - 2, 5, 5);
  }
  if (version >= 7) {
    fill(size - 11, 0, 3, 6);
    fill(0, size - 11, 6, 3);
  }
  return f;
}

const EXP: number[] = [];
const LOG: number[] = [];
for (let i = 0, v = 1; i < 255; i++, v = (v << 1) ^ (v & 0x80 ? 0x11d : 0)) {
  EXP[i] = v;
  LOG[v] = i;
}
const mul = (a: number, b: number) => (a && b ? EXP[(LOG[a] + LOG[b]) % 255] : 0);

function read(q: Qr) {
  const m = q.modules;
  const size = m.length;
  const version = (size - 17) / 4;
  assert.equal(size, q.size);
  // The finder pattern rings in the three corners.
  for (const [cx, cy] of [[3, 3], [size - 4, 3], [3, size - 4]]) {
    for (let dy = -4; dy <= 4; dy++) for (let dx = -4; dx <= 4; dx++) {
      const x = cx + dx;
      const y = cy + dy;
      if (x < 0 || y < 0 || x >= size || y >= size) continue;
      const d = Math.max(Math.abs(dx), Math.abs(dy));
      assert.equal(m[y][x], d !== 2 && d !== 4, `finder at ${x},${y}`);
    }
  }
  for (let i = 8; i < size - 8; i++) assert.equal(m[6][i], i % 2 === 0, "timing");
  assert.equal(m[size - 8][8], true, "dark module");
  // Format bits 14..0 around the top-left finder, then the copy split between the other two.
  const bits: boolean[] = [];
  for (let y = 0; y <= 5; y++) bits.push(m[y][8]);
  bits.push(m[7][8], m[8][8], m[8][7]);
  for (let x = 5; x >= 0; x--) bits.push(m[8][x]);
  const format = bits.map((b) => (b ? "1" : "0")).reverse().join("");
  const copy: boolean[] = [];
  for (let i = 0; i < 8; i++) copy.push(m[8][size - 1 - i]);
  for (let i = 8; i < 15; i++) copy.push(m[size - 15 + i][8]);
  assert.equal(copy.map((b) => (b ? "1" : "0")).reverse().join(""), format, "both format copies agree");
  let ecl: "L" | "M" | null = null;
  let mask = -1;
  for (const l of ["L", "M"] as const) if (FORMAT[l].includes(format)) [ecl, mask] = [l, FORMAT[l].indexOf(format)];
  assert.ok(ecl, `format ${format}`);
  let ver = 0;
  if (version >= 7) for (let i = 17; i >= 0; i--) ver = (ver << 1) | (m[Math.floor(i / 3)][size - 11 + (i % 3)] ? 1 : 0);
  // The zigzag, unmasked.
  const fn = functionModules(version);
  const stream: number[] = [];
  let acc = 0;
  let n = 0;
  for (let right = size - 1; right >= 1; right -= 2) {
    if (right === 6) right = 5;
    for (let v = 0; v < size; v++) for (let j = 0; j < 2; j++) {
      const x = right - j;
      const y = ((right + 1) & 2) === 0 ? size - 1 - v : v;
      if (fn[y][x]) continue;
      acc = (acc << 1) | (m[y][x] !== MASKS[mask](x, y) ? 1 : 0);
      if (++n % 8 === 0) {
        stream.push(acc);
        acc = 0;
      }
    }
  }
  const [total, levels] = TABLE[version];
  const [ecLen, blocks] = levels[ecl!];
  assert.equal(stream.length, total);
  const short = blocks - (total % blocks);
  const shortData = Math.floor(total / blocks) - ecLen;
  const lens = Array.from({ length: blocks }, (_, i) => shortData + (i < short ? 0 : 1));
  const parts: number[][] = lens.map(() => []);
  let k = 0;
  for (let i = 0; i <= shortData; i++) for (let b = 0; b < blocks; b++) if (i < lens[b]) parts[b].push(stream[k++]);
  for (let i = 0; i < ecLen; i++) for (let b = 0; b < blocks; b++) parts[b].push(stream[k++]);
  for (const block of parts) {
    for (let r = 0; r < ecLen; r++) {
      let s = 0;
      for (const c of block) s = mul(s, EXP[r]) ^ c;
      assert.equal(s, 0, "RS syndrome");
    }
  }
  const data = parts.flatMap((b) => b.slice(0, b.length - ecLen));
  let bit = 0;
  const take = (len: number) => {
    let v = 0;
    for (let i = 0; i < len; i++, bit++) v = (v << 1) | ((data[bit >> 3] >> (7 - (bit & 7))) & 1);
    return v;
  };
  assert.equal(take(4), 0b0100, "byte mode");
  const count = take(version < 10 ? 8 : 16);
  const bytes = Array.from({ length: count }, () => take(8));
  return { text: new TextDecoder().decode(new Uint8Array(bytes)), ecl, mask, version: ver, data };
}
