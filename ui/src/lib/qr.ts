// A minimal QR code encoder for the pairing code (artboard 05): byte mode, error correction M (L when the text only
// fits that way), versions 1 to 10, so up to 271 bytes. Follows ISO/IEC 18004 the way Nayuki's reference does.

export type Ecl = "L" | "M";

export interface Qr {
  version: number;
  size: number;
  ecl: Ecl;
  mask: number;
  /** `modules[y][x]`, true is dark. */
  modules: boolean[][];
}

const MAX_VERSION = 10;
const ECL_BITS: Record<Ecl, number> = { L: 1, M: 0 };
/** Per version (index 0 unused): error correction codewords per block, and the number of blocks. */
const EC_PER_BLOCK: Record<Ecl, number[]> = { L: [0, 7, 10, 15, 20, 26, 18, 20, 24, 30, 18], M: [0, 10, 16, 26, 18, 24, 16, 18, 22, 22, 26] };
const BLOCKS: Record<Ecl, number[]> = { L: [0, 1, 1, 1, 1, 1, 2, 2, 2, 2, 4], M: [0, 1, 1, 1, 2, 2, 4, 4, 4, 5, 5] };

/** Modules left for data and error correction once the function patterns are drawn. */
function rawModules(ver: number): number {
  let n = (16 * ver + 128) * ver + 64;
  if (ver >= 2) {
    const align = Math.floor(ver / 7) + 2;
    n -= (25 * align - 10) * align - 55;
    if (ver >= 7) n -= 36;
  }
  return n;
}

const dataCodewords = (ver: number, ecl: Ecl) => Math.floor(rawModules(ver) / 8) - EC_PER_BLOCK[ecl][ver] * BLOCKS[ecl][ver];
const countBits = (ver: number) => (ver < 10 ? 8 : 16);

function gfMul(x: number, y: number): number {
  let z = 0;
  for (let i = 7; i >= 0; i--) {
    z = (z << 1) ^ ((z >>> 7) * 0x11d);
    z ^= ((y >>> i) & 1) * x;
  }
  return z;
}

/** The Reed-Solomon error correction codewords of `data`. */
export function rsRemainder(data: readonly number[], degree: number): number[] {
  const divisor = new Array<number>(degree).fill(0);
  divisor[degree - 1] = 1;
  let root = 1;
  for (let i = 0; i < degree; i++) {
    for (let j = 0; j < degree; j++) {
      divisor[j] = gfMul(divisor[j], root);
      if (j + 1 < degree) divisor[j] ^= divisor[j + 1];
    }
    root = gfMul(root, 2);
  }
  const rem = new Array<number>(degree).fill(0);
  for (const b of data) {
    const factor = b ^ rem.shift()!;
    rem.push(0);
    for (let i = 0; i < degree; i++) rem[i] ^= gfMul(divisor[i], factor);
  }
  return rem;
}

/** The 15 format bits: level and mask with their BCH code, masked. */
export function formatBits(ecl: Ecl, mask: number): number {
  const data = (ECL_BITS[ecl] << 3) | mask;
  let rem = data;
  for (let i = 0; i < 10; i++) rem = (rem << 1) ^ ((rem >>> 9) * 0x537);
  return ((data << 10) | rem) ^ 0x5412;
}

/** The 18 version bits (versions 7 and up). */
export function versionBits(ver: number): number {
  let rem = ver;
  for (let i = 0; i < 12; i++) rem = (rem << 1) ^ ((rem >>> 11) * 0x1f25);
  return (ver << 12) | rem;
}

function alignmentPositions(ver: number): number[] {
  if (ver === 1) return [];
  const count = Math.floor(ver / 7) + 2;
  const step = Math.ceil((ver * 4 + 4) / (count * 2 - 2)) * 2;
  const result = [6];
  for (let pos = ver * 4 + 10; result.length < count; pos -= step) result.splice(1, 0, pos);
  return result;
}

const MASKS: ((x: number, y: number) => boolean)[] = [
  (x, y) => (x + y) % 2 === 0,
  (_, y) => y % 2 === 0,
  (x) => x % 3 === 0,
  (x, y) => (x + y) % 3 === 0,
  (x, y) => (Math.floor(x / 3) + Math.floor(y / 2)) % 2 === 0,
  (x, y) => ((x * y) % 2) + ((x * y) % 3) === 0,
  (x, y) => (((x * y) % 2) + ((x * y) % 3)) % 2 === 0,
  (x, y) => (((x + y) % 2) + ((x * y) % 3)) % 2 === 0,
];

/** The data codewords: mode, count, bytes, terminator and padding. */
function dataStream(bytes: Uint8Array, ver: number, ecl: Ecl): number[] {
  const bits: number[] = [];
  const put = (value: number, len: number) => {
    for (let i = len - 1; i >= 0; i--) bits.push((value >>> i) & 1);
  };
  put(0b0100, 4);
  put(bytes.length, countBits(ver));
  for (const b of bytes) put(b, 8);
  const capacity = dataCodewords(ver, ecl) * 8;
  put(0, Math.min(4, capacity - bits.length));
  put(0, (8 - (bits.length % 8)) % 8);
  for (let pad = 0xec; bits.length < capacity; pad ^= 0xec ^ 0x11) put(pad, 8);
  const out: number[] = [];
  for (let i = 0; i < bits.length; i += 8) out.push(bits.slice(i, i + 8).reduce((a, b) => (a << 1) | b, 0));
  return out;
}

/** Splits the data into blocks, adds each block's error correction and interleaves them. */
function interleave(data: number[], ver: number, ecl: Ecl): number[] {
  const blocks = BLOCKS[ecl][ver];
  const ecLen = EC_PER_BLOCK[ecl][ver];
  const raw = Math.floor(rawModules(ver) / 8);
  const short = blocks - (raw % blocks);
  const shortLen = Math.floor(raw / blocks);
  const parts: number[][] = [];
  for (let i = 0, k = 0; i < blocks; i++) {
    const dat = data.slice(k, k + shortLen - ecLen + (i < short ? 0 : 1));
    k += dat.length;
    const ecc = rsRemainder(dat, ecLen);
    if (i < short) dat.push(0);
    parts.push([...dat, ...ecc]);
  }
  const out: number[] = [];
  for (let i = 0; i < parts[0].length; i++) {
    for (let j = 0; j < parts.length; j++) if (i !== shortLen - ecLen || j >= short) out.push(parts[j][i]);
  }
  return out;
}

class Matrix {
  ver: number;
  size: number;
  dark: boolean[][];
  fixed: boolean[][];
  constructor(ver: number) {
    this.ver = ver;
    this.size = ver * 4 + 17;
    this.dark = Array.from({ length: this.size }, () => new Array<boolean>(this.size).fill(false));
    this.fixed = Array.from({ length: this.size }, () => new Array<boolean>(this.size).fill(false));
  }
  set(x: number, y: number, dark: boolean) {
    this.dark[y][x] = dark;
    this.fixed[y][x] = true;
  }
  functionPatterns() {
    const { size, ver } = this;
    for (let i = 0; i < size; i++) {
      this.set(6, i, i % 2 === 0);
      this.set(i, 6, i % 2 === 0);
    }
    for (const [cx, cy] of [[3, 3], [size - 4, 3], [3, size - 4]]) {
      for (let dy = -4; dy <= 4; dy++) for (let dx = -4; dx <= 4; dx++) {
        const x = cx + dx;
        const y = cy + dy;
        const d = Math.max(Math.abs(dx), Math.abs(dy));
        if (x >= 0 && y >= 0 && x < size && y < size) this.set(x, y, d !== 2 && d !== 4);
      }
    }
    const pos = alignmentPositions(ver);
    const last = pos.length - 1;
    for (let i = 0; i < pos.length; i++) for (let j = 0; j < pos.length; j++) {
      if ((i === 0 && j === 0) || (i === 0 && j === last) || (i === last && j === 0)) continue;
      for (let dy = -2; dy <= 2; dy++) for (let dx = -2; dx <= 2; dx++) this.set(pos[i] + dx, pos[j] + dy, Math.max(Math.abs(dx), Math.abs(dy)) !== 1);
    }
    this.format("M", 0); // reserves the area; drawn for real once the mask is chosen
    if (ver >= 7) {
      const bits = versionBits(ver);
      for (let i = 0; i < 18; i++) {
        const bit = ((bits >>> i) & 1) === 1;
        const a = size - 11 + (i % 3);
        const b = Math.floor(i / 3);
        this.set(a, b, bit);
        this.set(b, a, bit);
      }
    }
  }
  format(ecl: Ecl, mask: number) {
    const bits = formatBits(ecl, mask);
    const bit = (i: number) => ((bits >>> i) & 1) === 1;
    const { size } = this;
    for (let i = 0; i <= 5; i++) this.set(8, i, bit(i));
    this.set(8, 7, bit(6));
    this.set(8, 8, bit(7));
    this.set(7, 8, bit(8));
    for (let i = 9; i < 15; i++) this.set(14 - i, 8, bit(i));
    for (let i = 0; i < 8; i++) this.set(size - 1 - i, 8, bit(i));
    for (let i = 8; i < 15; i++) this.set(8, size - 15 + i, bit(i));
    this.set(8, size - 8, true);
  }
  codewords(data: number[]) {
    const { size } = this;
    let i = 0;
    for (let right = size - 1; right >= 1; right -= 2) {
      if (right === 6) right = 5;
      for (let v = 0; v < size; v++) for (let j = 0; j < 2; j++) {
        const x = right - j;
        const y = ((right + 1) & 2) === 0 ? size - 1 - v : v;
        if (!this.fixed[y][x] && i < data.length * 8) {
          this.dark[y][x] = ((data[i >>> 3] >>> (7 - (i & 7))) & 1) === 1;
          i++;
        }
      }
    }
  }
  mask(m: number) {
    for (let y = 0; y < this.size; y++) for (let x = 0; x < this.size; x++) if (!this.fixed[y][x] && MASKS[m](x, y)) this.dark[y][x] = !this.dark[y][x];
  }
}

const FINDER_LIKE = [/10111010000/g, /00001011101/g];

/** The standard's penalty score; the mask with the lowest one is used. */
function penalty(dark: boolean[][]): number {
  const size = dark.length;
  const lines: string[] = [];
  for (let y = 0; y < size; y++) lines.push(dark[y].map((d) => (d ? "1" : "0")).join(""));
  for (let x = 0; x < size; x++) lines.push(dark.map((row) => (row[x] ? "1" : "0")).join(""));
  let score = 0;
  for (const line of lines) {
    for (const run of line.match(/0{5,}|1{5,}/g) ?? []) score += run.length - 2;
    for (const re of FINDER_LIKE) score += 40 * (line.match(re)?.length ?? 0);
  }
  let count = 0;
  for (let y = 0; y < size; y++) {
    for (let x = 0; x < size; x++) {
      if (dark[y][x]) count++;
      if (x < size - 1 && y < size - 1 && dark[y][x] === dark[y][x + 1] && dark[y][x] === dark[y + 1][x] && dark[y][x] === dark[y + 1][x + 1]) score += 3;
    }
  }
  const total = size * size;
  score += (Math.ceil(Math.abs(count * 20 - total * 10) / total) - 1) * 10;
  return score;
}

/** Encodes `text` (UTF-8) in the smallest symbol at level M, else at level L. */
export function encodeQr(text: string): Qr {
  const bytes = new TextEncoder().encode(text);
  let ver = 0;
  let ecl: Ecl = "M";
  for (const level of ["M", "L"] as const) {
    ver = 0;
    for (let v = 1; v <= MAX_VERSION && !ver; v++) if (4 + countBits(v) + bytes.length * 8 <= dataCodewords(v, level) * 8) ver = v;
    ecl = level;
    if (ver) break;
  }
  if (!ver) throw new Error(`text too long for a QR code (${bytes.length} bytes)`);
  const matrix = new Matrix(ver);
  matrix.functionPatterns();
  matrix.codewords(interleave(dataStream(bytes, ver, ecl), ver, ecl));
  let best = 0;
  let bestScore = Infinity;
  for (let m = 0; m < 8; m++) {
    matrix.mask(m);
    matrix.format(ecl, m);
    const score = penalty(matrix.dark);
    if (score < bestScore) [best, bestScore] = [m, score];
    matrix.mask(m);
  }
  matrix.mask(best);
  matrix.format(ecl, best);
  return { version: ver, size: matrix.size, ecl, mask: best, modules: matrix.dark };
}

/** An SVG path with one unit square per dark module, offset by the quiet zone. */
export function qrPath(qr: Qr, border = 4): string {
  let d = "";
  qr.modules.forEach((row, y) => row.forEach((dark, x) => dark && (d += `M${x + border} ${y + border}h1v1h-1z`)));
  return d;
}
