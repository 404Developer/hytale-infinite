// Pictures for cards and banners: little pixel-art scenes in the style of the background (floating
// voxel islands at night), drawn on a canvas. Original art, no game assets, so built-in cards show
// places of their own rather than icons on gradients. Each is drawn once at a low resolution, scaled
// up with crisp pixels, then lit with smooth glows.

import { PAL, hexToRgb, rng } from "./scene";

export type ArtKind = "welcome" | "create" | "pack" | "browse" | "island";

type RGB = [number, number, number];

/** One art pixel, in CSS pixels. */
const PX = 3;

const WHITE: RGB = [255, 255, 255];
const BLACK: RGB = [0, 0, 0];
const css = (c: RGB, a = 1) => `rgba(${c[0]},${c[1]},${c[2]},${a})`;
const mix = (a: RGB, b: RGB, t: number): RGB => [
  Math.round(a[0] + (b[0] - a[0]) * t),
  Math.round(a[1] + (b[1] - a[1]) * t),
  Math.round(a[2] + (b[2] - a[2]) * t),
];

const C = {
  grass: hexToRgb(PAL.grass[0]),
  grassLit: hexToRgb(PAL.grass[2]),
  grassDark: hexToRgb(PAL.grassDark),
  dirt: hexToRgb(PAL.dirt[0]),
  stone: hexToRgb(PAL.stone[0]),
  stoneDeep: hexToRgb(PAL.stoneDeep[0]),
  wood: hexToRgb(PAL.wood),
  woodDark: hexToRgb(PAL.woodDark),
  leaves: hexToRgb(PAL.leaves[1]),
  leavesLit: hexToRgb(PAL.leaves[3]),
  leavesDark: hexToRgb(PAL.leaves[2]),
  wall: hexToRgb(PAL.wall),
  roof: hexToRgb(PAL.roof[0]),
  roofLit: hexToRgb(PAL.roof[2]),
  brass: hexToRgb(PAL.brass),
  brassLit: hexToRgb(PAL.brassLit),
  brassDark: hexToRgb(PAL.brassDark),
  crystal: hexToRgb(PAL.crystal),
  iron: [88, 102, 108] as RGB,
  ironLit: [150, 166, 170] as RGB,
  ironDark: [44, 53, 58] as RGB,
  cloth: [214, 199, 160] as RGB,
  clothLit: [240, 229, 198] as RGB,
  clothDark: [156, 134, 96] as RGB,
  rope: [52, 38, 26] as RGB,
  door: [58, 38, 24] as RGB,
  lamp: [255, 207, 122] as RGB,
  ember: [255, 150, 56] as RGB,
  spark: [255, 232, 160] as RGB,
  starlight: [205, 242, 234] as RGB,
  hill: [8, 42, 50] as RGB,
};

/** The night sky's bands, top to bottom. */
const NIGHT: RGB[] = [
  [3, 16, 22],
  [5, 26, 34],
  [7, 38, 47],
  [10, 51, 59],
  [14, 65, 71],
];

/** 4×4 ordered-dither thresholds: bands blend in a checker, the way pixel artists shade. */
const BAYER = [0, 8, 2, 10, 12, 4, 14, 6, 3, 11, 1, 9, 15, 7, 13, 5].map((v) => (v + 0.5) / 16);
const dither = (x: number, y: number) => BAYER[(y & 3) * 4 + (x & 3)];

interface Light {
  x: number;
  y: number;
  r: number;
  c: RGB;
  a: number;
}

/** A picture being drawn: art-pixel coordinates, a seeded random source, and its lights. */
class Art {
  readonly canvas = document.createElement("canvas");
  readonly g: CanvasRenderingContext2D;
  readonly lights: Light[] = [];
  readonly w: number;
  readonly h: number;
  readonly r: () => number;
  readonly accent: RGB;

  constructor(w: number, h: number, seed: number, accent: RGB) {
    this.w = w;
    this.h = h;
    this.r = rng(seed);
    this.accent = accent;
    this.canvas.width = w;
    this.canvas.height = h;
    this.g = this.canvas.getContext("2d")!;
  }

  rect(x: number, y: number, w: number, h: number, c: RGB, a = 1) {
    this.g.fillStyle = css(c, a);
    this.g.fillRect(Math.round(x), Math.round(y), Math.round(w), Math.round(h));
  }

  px(x: number, y: number, c: RGB, a = 1) {
    this.rect(x, y, 1, 1, c, a);
  }

  line(x0: number, y0: number, x1: number, y1: number, c: RGB, a = 1) {
    let x = Math.round(x0);
    let y = Math.round(y0);
    const xe = Math.round(x1);
    const ye = Math.round(y1);
    const dx = Math.abs(xe - x);
    const dy = -Math.abs(ye - y);
    const sx = x < xe ? 1 : -1;
    const sy = y < ye ? 1 : -1;
    let err = dx + dy;
    for (;;) {
      this.px(x, y, c, a);
      if (x === xe && y === ye) break;
      const e2 = 2 * err;
      if (e2 >= dy) {
        err += dy;
        x += sx;
      }
      if (e2 <= dx) {
        err += dx;
        y += sy;
      }
    }
  }

  light(x: number, y: number, r: number, c: RGB, a: number) {
    this.lights.push({ x, y, r, c, a });
  }
}

export interface ArtOptions {
  /** The accent colour (#rrggbb): the aurora, crystals and magic. */
  accent: string;
  /** Varies the picture; each kind has its own by default. */
  seed?: number;
  /** Size in CSS pixels, and the device pixel ratio to draw for. */
  width: number;
  height: number;
  dpr: number;
}

const SEEDS: Record<ArtKind, number> = { welcome: 11, create: 23, pack: 37, browse: 41, island: 53 };

/** Paint a picture of `kind` into `target`, sized to `width`×`height` CSS pixels. */
export function paintArt(target: HTMLCanvasElement, kind: ArtKind, o: ArtOptions) {
  const w = Math.max(8, Math.ceil(o.width / PX));
  const h = Math.max(8, Math.ceil(o.height / PX));
  const art = new Art(w, h, o.seed ?? SEEDS[kind], hexToRgb(o.accent));
  SCENES[kind](art);

  const s = PX * o.dpr;
  target.width = Math.max(1, Math.round(o.width * o.dpr));
  target.height = Math.max(1, Math.round(o.height * o.dpr));
  const out = target.getContext("2d");
  if (!out) return;
  out.imageSmoothingEnabled = false;
  out.drawImage(art.canvas, 0, 0, w * s, h * s);
  out.globalCompositeOperation = "lighter";
  for (const l of art.lights) {
    const x = (l.x + 0.5) * s;
    const y = (l.y + 0.5) * s;
    const rad = l.r * s;
    const grad = out.createRadialGradient(x, y, 0, x, y, rad);
    grad.addColorStop(0, css(l.c, l.a));
    grad.addColorStop(0.35, css(l.c, l.a * 0.45));
    grad.addColorStop(1, css(l.c, 0));
    out.fillStyle = grad;
    out.fillRect(x - rad, y - rad, rad * 2, rad * 2);
  }
  out.globalCompositeOperation = "source-over";
}

/** `hsl(hue 65% 60%)` as #rrggbb: a colour of its own for a pack without one. */
export function hueColor(hue: number): string {
  const s = 0.65;
  const l = 0.6;
  const k = (n: number) => (n + hue / 30) % 12;
  const f = (n: number) => l - s * Math.min(l, 1 - l) * Math.max(-1, Math.min(k(n) - 3, 9 - k(n), 1));
  const to = (v: number) =>
    Math.round(v * 255)
      .toString(16)
      .padStart(2, "0");
  return `#${to(f(0))}${to(f(8))}${to(f(4))}`;
}

// ---------------------------------------------------------------------------------------------
// Pieces
// ---------------------------------------------------------------------------------------------

/** The night: dithered bands, an aurora of the accent colour, and stars. */
function sky(a: Art, aurora = 0.3) {
  const { w, h, g, r } = a;
  const img = g.createImageData(w, h);
  const phase = r() * Math.PI * 2;
  const base = h * 0.32;
  for (let y = 0; y < h; y++) {
    for (let x = 0; x < w; x++) {
      const t = (y / Math.max(1, h - 1)) * (NIGHT.length - 1);
      const i = Math.min(NIGHT.length - 2, Math.floor(t));
      let c = t - i > dither(x, y) ? NIGHT[i + 1] : NIGHT[i];
      // A curtain of light, brightest along its lower edge, fading upwards.
      const edge = base + Math.sin(x * 0.07 + phase) * h * 0.07 + Math.sin(x * 0.17 + phase * 1.7) * h * 0.03;
      const dy = y - edge;
      const k = dy < 0 ? Math.max(0, 1 + dy / (h * 0.3)) ** 2 : Math.max(0, 1 - dy / 2);
      const level = Math.floor(k * aurora * 5 + dither(x + 1, y + 2)) / 5;
      if (level > 0) c = mix(c, a.accent, Math.min(0.5, level * 0.8));
      const o = (y * w + x) * 4;
      img.data[o] = c[0];
      img.data[o + 1] = c[1];
      img.data[o + 2] = c[2];
      img.data[o + 3] = 255;
    }
  }
  g.putImageData(img, 0, 0);
  const stars = Math.round(w * h * 0.007);
  for (let n = 0; n < stars; n++) {
    const x = Math.floor(r() * w);
    const y = Math.floor(r() * h * 0.72);
    const b = r();
    a.px(x, y, C.starlight, 0.25 + b * 0.6);
    if (b > 0.93) {
      for (const [dx, dy] of [
        [1, 0],
        [-1, 0],
        [0, 1],
        [0, -1],
      ])
        a.px(x + dx, y + dy, C.starlight, 0.3);
      a.light(x, y, 2.5, C.starlight, 0.3);
    }
  }
}

/** Distant hills along the bottom, their tops caught by the aurora. */
function hills(a: Art, base: number, amp: number) {
  const { w, h, r } = a;
  const p1 = r() * 6;
  const p2 = r() * 6;
  const rim = mix(C.hill, a.accent, 0.3);
  for (let x = 0; x < w; x += 2) {
    const n = Math.sin(x * 0.045 + p1) * 0.65 + Math.sin(x * 0.12 + p2) * 0.35;
    const y = Math.round(base - n * amp);
    a.rect(x, y, 2, h - y, C.hill);
    a.rect(x, y, 2, 1, rim);
  }
}

/** A floating island of `cols` blocks of `B` art pixels; `haze` fades it into the distance. */
function island(a: Art, x0: number, top: number, cols: number, depth: number, B: number, haze = 0, crystals = 0) {
  const { r } = a;
  const tint = (c: RGB) => (haze > 0 ? mix(c, NIGHT[3], haze) : c);
  const depths = Array.from({ length: cols }, (_, i) => {
    const d = Math.abs(i - (cols - 1) / 2) / (cols / 2);
    return Math.max(1, Math.round(depth * Math.max(0, 1 - d) ** 1.1 + r() * 1.2));
  });
  depths.forEach((d, i) => {
    const x = x0 + i * B;
    for (let j = 0; j < d; j++) {
      const base = j === 0 ? C.grass : j < 2 ? C.dirt : j < d - 1 ? C.stone : C.stoneDeep;
      const y = top + j * B;
      a.rect(x, y, B, B, tint(base));
      a.rect(x, y, B, 1, tint(mix(base, WHITE, j === 0 ? 0.3 : 0.12)));
      a.rect(x, y + B - 1, B, 1, tint(mix(base, BLACK, 0.28)));
      if (B > 3 && r() < 0.7) a.px(x + 1 + Math.floor(r() * (B - 2)), y + 1 + Math.floor(r() * (B - 2)), tint(mix(base, BLACK, 0.2)));
    }
    if (r() < 0.45) a.px(x + Math.floor(r() * B), top - 1, tint(C.grassLit));
    if (r() < 0.4) a.rect(x + Math.floor(r() * B), top + B, 1, 1 + Math.floor(r() * 2), tint(C.grassDark));
    if (i > 0 && i < cols - 1 && r() < 0.22) a.rect(x + (B >> 1), top + d * B, 1, 1 + Math.floor(r() * 4), tint(C.grassDark));
  });
  for (let k = 0; k < crystals; k++) {
    const i = 1 + Math.floor(r() * (cols - 2));
    if (depths[i] < 4) continue;
    crystal(a, x0 + i * B + (B >> 1), top + (2 + Math.floor(r() * (depths[i] - 3))) * B + (B >> 1));
  }
}

function crystal(a: Art, x: number, y: number) {
  const c = mix(C.crystal, a.accent, 0.25);
  a.px(x, y - 1, c);
  a.px(x - 1, y, c);
  a.px(x + 1, y, c);
  a.px(x, y + 1, c);
  a.px(x, y, WHITE);
  a.light(x, y, 4, c, 0.5);
}

function tree(a: Art, x: number, ground: number, height: number) {
  a.rect(x, ground - height, 2, height, C.wood);
  a.rect(x + 1, ground - height, 1, height, C.woodDark);
  const top = ground - height - 4;
  a.rect(x - 3, top + 1, 8, 3, C.leaves);
  a.rect(x - 2, top - 1, 6, 2, C.leaves);
  a.rect(x - 1, top - 2, 4, 1, C.leavesLit);
  a.rect(x - 2, top - 1, 3, 1, C.leavesLit);
  a.rect(x - 3, top + 1, 2, 1, C.leavesLit);
  a.rect(x - 3, top + 3, 8, 1, C.leavesDark);
  a.px(x + 4, top + 2, C.leavesDark);
}

/** A small house with a copper roof and a lit window. */
function hut(a: Art, x: number, ground: number) {
  a.rect(x, ground - 4, 7, 4, C.wall);
  a.rect(x + 6, ground - 4, 1, 4, mix(C.wall, BLACK, 0.22));
  a.rect(x, ground - 4, 1, 4, C.wood);
  a.rect(x + 1, ground - 3, 2, 3, C.door);
  a.rect(x + 4, ground - 3, 2, 1, C.lamp);
  a.light(x + 4.5, ground - 2.5, 5, C.lamp, 0.55);
  a.rect(x - 1, ground - 5, 9, 1, C.roof);
  a.rect(x, ground - 6, 7, 1, C.roofLit);
  a.rect(x + 1, ground - 7, 5, 1, C.roof);
  a.rect(x + 2, ground - 8, 3, 1, C.roofLit);
}

function moon(a: Art, cx: number, cy: number, R: number) {
  for (let y = -R; y <= R; y++) {
    for (let x = -R; x <= R; x++) {
      const d = Math.hypot(x, y);
      if (d > R + 0.3) continue;
      a.px(cx + x, cy + y, d > R - 0.8 ? [196, 226, 216] : [226, 247, 238]);
    }
  }
  a.px(cx - 1, cy - 1, [184, 214, 204]);
  a.px(cx + 1, cy + 1, [190, 220, 210]);
  a.light(cx, cy, R * 4, [210, 250, 240], 0.22);
}

function cloud(a: Art, x: number, y: number, w: number) {
  const body: RGB = [22, 66, 73];
  const lit: RGB = [38, 94, 99];
  a.rect(x, y, w, 2, body, 0.92);
  a.rect(x + 2, y - 1, w - 4, 1, lit, 0.92);
  a.rect(x + 4, y - 2, Math.max(2, Math.round(w / 3)), 1, lit, 0.92);
  a.rect(x + Math.round(w * 0.55), y - 2, Math.max(2, Math.round(w / 4)), 1, lit, 0.92);
}

type BlockKind = "grass" | "log" | "stone" | "ore" | "brass" | "crystal";

/** A big block of the pack pile, `S` art pixels wide, lit from the top left. */
function bigBlock(a: Art, x: number, y: number, S: number, kind: BlockKind) {
  const shade = (base: RGB) => {
    a.rect(x, y, S, S, base);
    a.rect(x, y, S, 1, mix(base, WHITE, 0.26));
    a.rect(x, y, 1, S, mix(base, WHITE, 0.12));
    a.rect(x, y + S - 1, S, 1, mix(base, BLACK, 0.36));
    a.rect(x + S - 1, y, 1, S, mix(base, BLACK, 0.22));
  };
  switch (kind) {
    case "grass":
      shade(C.dirt);
      a.rect(x, y, S, 2, C.grass);
      a.rect(x, y, S, 1, C.grassLit);
      for (let i = 0; i < S; i += 2) a.px(x + i + (a.r() < 0.5 ? 0 : 1), y + 2, C.grass);
      a.px(x + 2, y + 5, mix(C.dirt, BLACK, 0.25));
      a.px(x + 5, y + 4, mix(C.dirt, BLACK, 0.25));
      break;
    case "log":
      shade(C.wood);
      for (let i = 2; i < S - 1; i += 2) a.rect(x + i, y + 1, 1, S - 2, C.woodDark);
      break;
    case "stone":
      shade(C.stone);
      a.line(x + 1, y + 2, x + 3, y + 3, mix(C.stone, BLACK, 0.3));
      a.line(x + 4, y + 5, x + 6, y + 5, mix(C.stone, BLACK, 0.3));
      break;
    case "ore": {
      shade(C.stone);
      const c = mix(C.crystal, a.accent, 0.25);
      for (const [dx, dy] of [
        [2, 2],
        [5, 3],
        [3, 5],
      ]) {
        a.px(x + dx, y + dy, c);
        a.px(x + dx + 1, y + dy, mix(c, WHITE, 0.5));
      }
      a.light(x + S / 2, y + S / 2, 6, c, 0.35);
      break;
    }
    case "brass":
      shade(C.brass);
      a.rect(x + 2, y + 2, S - 4, S - 4, mix(C.brass, BLACK, 0.12));
      for (const [dx, dy] of [
        [1, 1],
        [S - 2, 1],
        [1, S - 2],
        [S - 2, S - 2],
      ])
        a.px(x + dx, y + dy, C.brassLit);
      break;
    case "crystal": {
      const c = mix(C.crystal, a.accent, 0.35);
      shade(c);
      a.line(x + 1, y + S - 3, x + S - 3, y + 1, mix(c, WHITE, 0.45));
      a.px(x + 2, y + 2, WHITE);
      a.light(x + S / 2, y + S / 2, 13, c, 0.55);
      break;
    }
  }
}

/** The emblem's mark, drawn in light. */
function infinity(a: Art, cx: number, cy: number, size: number) {
  const c = mix(a.accent, WHITE, 0.3);
  const n = 96;
  for (let i = 0; i < n; i++) {
    const u = (i / n) * Math.PI * 2;
    const d = 1 + Math.sin(u) ** 2;
    const x = cx + (size * Math.cos(u)) / d;
    const y = cy + (size * Math.sin(u) * Math.cos(u)) / d;
    a.px(x, y, c);
    if (i % 8 === 0) a.light(x, y, 4, a.accent, 0.26);
  }
  a.light(cx, cy, size * 1.5, a.accent, 0.16);
}

/** A brass telescope on a wooden tripod, aimed at (`aimX`, `aimY`), `k` times its usual size. */
function telescope(a: Art, x: number, ground: number, aimX: number, aimY: number, k = 1) {
  const py = ground - Math.round(8 * k);
  const leg = Math.round(5 * k);
  a.line(x, py, x - leg, ground - 1, C.wood);
  a.line(x, py, x + leg, ground - 1, C.woodDark);
  a.line(x, py, x + 1, ground - 1, C.woodDark);
  let dx = aimX - x;
  let dy = aimY - py;
  const len = Math.hypot(dx, dy);
  dx /= len;
  dy /= len;
  // The normal points to the tube's underside when it aims up and to the right.
  const nx = -dy;
  const ny = dx;
  for (let t = -7 * k; t <= 14 * k; t += 0.5) {
    const half = (t > 10 * k ? 1.6 : t < -4 * k ? 0.6 : 1.1) * Math.min(k, 1.25);
    const band = Math.abs(t - 3 * k) < 0.5 || Math.abs(t - 9.5 * k) < 0.5;
    for (let o = -half; o <= half; o += 0.5) {
      const c = t < -4 * k ? C.ironDark : band ? C.brassDark : o < -0.4 ? C.brassLit : o > 0.6 ? C.brassDark : C.brass;
      a.px(x + dx * t + nx * o, py + dy * t + ny * o, c);
    }
  }
  const lx = x + dx * (14 * k + 0.5);
  const ly = py + dy * (14 * k + 0.5);
  a.px(lx, ly, mix(C.crystal, WHITE, 0.4));
  a.light(lx, ly, 5, mix(C.crystal, a.accent, 0.3), 0.5);
}

/** An anvil with a bar of crystal on it, still glowing from the forge. */
function anvil(a: Art, cx: number, ground: number) {
  const { iron, ironLit, ironDark } = C;
  a.rect(cx - 6, ground - 2, 13, 2, ironDark);
  a.rect(cx - 6, ground - 2, 13, 1, iron);
  a.rect(cx - 3, ground - 5, 7, 3, iron);
  a.rect(cx + 3, ground - 5, 1, 3, ironDark);
  a.rect(cx - 7, ground - 9, 15, 4, iron);
  a.rect(cx - 7, ground - 9, 15, 1, ironLit);
  a.rect(cx - 7, ground - 6, 15, 1, ironDark);
  a.rect(cx - 11, ground - 9, 4, 2, iron);
  a.rect(cx - 11, ground - 9, 4, 1, ironLit);
  a.rect(cx - 13, ground - 9, 2, 1, ironLit);
  a.rect(cx + 8, ground - 9, 2, 2, iron);
  const c = mix(C.crystal, a.accent, 0.3);
  a.rect(cx - 2, ground - 11, 6, 2, c);
  a.rect(cx - 2, ground - 11, 6, 1, mix(c, WHITE, 0.55));
  a.light(cx + 1, ground - 10, 12, c, 0.5);
}

/** A hammer lying on the ground, its head at (`x`, `ground`). */
function hammer(a: Art, x: number, ground: number) {
  a.rect(x, ground - 3, 3, 3, C.iron);
  a.rect(x, ground - 3, 3, 1, C.ironLit);
  a.rect(x + 3, ground - 2, 7, 1, C.wood);
  a.rect(x + 3, ground - 1, 7, 1, C.woodDark);
}

/** A brass gear standing on its edge. */
function gear(a: Art, cx: number, cy: number, R: number) {
  const teeth = 8;
  for (let y = -R - 2; y <= R + 2; y++) {
    for (let x = -R - 2; x <= R + 2; x++) {
      const d = Math.hypot(x, y);
      const tooth = Math.cos(Math.atan2(y, x) * teeth) > 0.35;
      const solid = (d <= R + 0.4 && d >= 1.6) || (tooth && d <= R + 1.6 && d > R - 0.5);
      if (!solid) continue;
      const lit = -(x + y) / (Math.SQRT2 * Math.max(1, d));
      const c = d < 2.6 ? C.brassDark : lit > 0.35 ? C.brassLit : lit < -0.35 ? C.brassDark : C.brass;
      a.px(cx + x, cy + y, c);
    }
  }
}

function sparks(a: Art, x: number, y: number) {
  for (let k = 0; k < 9; k++) {
    const ang = -Math.PI * (0.12 + a.r() * 0.76);
    const d = 2 + a.r() * 7;
    const sx = x + Math.cos(ang) * d * 1.3;
    const sy = y + Math.sin(ang) * d;
    a.px(sx, sy, a.r() < 0.5 ? C.spark : C.ember);
    a.light(sx, sy, 2.2, C.ember, 0.45);
  }
}

/** The emblem's airship: a cloth envelope with brass bands over a wooden gondola. */
function airship(a: Art, cx: number, cy: number) {
  const rx = 16;
  const ry = 6;
  const half = (y: number, rX: number, rY: number) => Math.round(rX * Math.sqrt(Math.max(0, 1 - (y / (rY + 0.5)) ** 2)));
  const outline = mix(C.clothDark, BLACK, 0.55);
  // Tail fins, swept back from the envelope's stern (drawn first, so the envelope overlaps them).
  for (let k = 0; k < 3; k++) {
    const x = cx + 9 + k * 2;
    const len = rx - 8 - k * 2;
    a.rect(x, cy - ry + 1 - k, len, 1, k === 2 ? C.brassDark : C.brass);
    a.rect(x, cy + ry - 1 + k, len, 1, C.brassDark);
  }
  a.rect(cx + rx - 1, cy - 1, 4, 3, C.brass);
  a.rect(cx + rx - 1, cy + 1, 4, 1, C.brassDark);
  for (let y = -ry - 1; y <= ry + 1; y++) {
    const hw = half(y, rx + 1, ry + 1);
    a.rect(cx - hw, cy + y, hw * 2 + 1, 1, outline);
  }
  for (let y = -ry; y <= ry; y++) {
    const hw = half(y, rx, ry);
    for (let x = -hw; x <= hw; x++) {
      const band = x === -9 || x === -1 || x === 7;
      let c = y <= -ry + 1 ? C.clothLit : y >= ry - 1 ? C.clothDark : C.cloth;
      if (x >= hw - 1) c = mix(c, BLACK, 0.18);
      if (band) c = y < 0 ? C.brassLit : y > ry / 2 ? C.brassDark : C.brass;
      a.px(cx + x, cy + y, c);
    }
  }
  a.rect(cx - 8, cy - ry + 2, 7, 1, mix(C.clothLit, WHITE, 0.45));
  // Rigging and the gondola.
  const gy = cy + ry + 5;
  a.line(cx - 9, cy + ry, cx - 7, gy - 1, C.rope);
  a.line(cx, cy + ry + 1, cx, gy - 1, C.rope);
  a.line(cx + 9, cy + ry, cx + 7, gy - 1, C.rope);
  a.rect(cx - 9, gy, 19, 1, C.brassLit);
  a.rect(cx - 9, gy + 1, 19, 1, C.wood);
  a.rect(cx - 8, gy + 2, 17, 1, C.woodDark);
  a.rect(cx - 6, gy + 3, 13, 1, mix(C.woodDark, BLACK, 0.3));
  a.line(cx - 10, gy + 1, cx - 13, gy, C.wood);
  for (const wx of [cx - 5, cx - 1, cx + 3]) {
    a.px(wx, gy + 1, C.lamp);
    a.light(wx, gy + 1, 3, C.lamp, 0.5);
  }
  // A spinning propeller, and its exhaust.
  a.px(cx + 10, gy + 1, C.brass);
  a.rect(cx + 11, gy - 2, 1, 7, [200, 214, 210], 0.5);
  a.rect(cx + 14, gy - 1, 2, 1, [90, 130, 132], 0.45);
  a.rect(cx + 17, gy - 2, 2, 1, [90, 130, 132], 0.3);
}

// ---------------------------------------------------------------------------------------------
// Scenes
// ---------------------------------------------------------------------------------------------

/** Welcome: the airship over the islands. */
function sceneWelcome(a: Art) {
  const { w, h } = a;
  sky(a);
  moon(a, Math.round(w * 0.12), Math.round(h * 0.22), 3);
  hills(a, h * 0.9, 2.5);
  island(a, Math.round(w * 0.8), Math.round(h * 0.5), 4, 2, 3, 0.45);
  const top = Math.round(h * 0.76);
  island(a, 4, top, 8, 4, 4, 0, 1);
  hut(a, 12, top);
  cloud(a, Math.round(w * 0.3), Math.round(h * 0.62), 14);
  airship(a, Math.round(w * 0.56), Math.round(h * 0.34));
  cloud(a, Math.round(w * 0.72), Math.round(h * 0.74), 18);
}

/** Make your own pack: an anvil, a crystal being worked, a gear and a hammer. */
function sceneCreate(a: Art) {
  const { w, h } = a;
  sky(a, 0.16);
  hills(a, h * 0.9, 2.5);
  island(a, Math.round(w * 0.06), Math.round(h * 0.3), 4, 2, 3, 0.55);
  const B = 5;
  const cols = 12;
  const x0 = Math.round(w / 2 - (cols * B) / 2) + 8;
  const top = Math.round(h * 0.7);
  island(a, x0, top, cols, 5, B, 0, 1);
  const ax = x0 + 31;
  anvil(a, ax, top);
  gear(a, x0 + 10, top - 6, 4);
  hammer(a, ax + 13, top);
  sparks(a, ax + 1, top - 12);
}

/** A modpack: a pile of different blocks on an island. */
function scenePack(a: Art) {
  const { w, h } = a;
  sky(a);
  hills(a, h * 0.9, 2.5);
  island(a, Math.round(w * 0.08), Math.round(h * 0.34), 4, 2, 3, 0.55);
  const B = 5;
  const cols = 11;
  const x0 = Math.round(w / 2 - (cols * B) / 2) + 6;
  const top = Math.round(h * 0.74);
  island(a, x0, top, cols, 5, B, 0, 2);
  tree(a, x0 + 6, top, 6);
  const S = 10;
  const pile: [number, number, BlockKind][] = [
    [0, 0, "ore"],
    [1, 0, "log"],
    [2, 0, "grass"],
    [0.5, 1, "brass"],
    [1.5, 1, "stone"],
    [1, 2, "crystal"],
  ];
  for (const [i, j, kind] of pile) bigBlock(a, x0 + 17 + i * S, top - (j + 1) * S, S, kind);
}

/** Find mods: a telescope turned to the infinity sign. */
function sceneBrowse(a: Art) {
  const { w, h } = a;
  sky(a, 0.2);
  hills(a, h * 0.9, 2.5);
  const tx = Math.round(w * 0.74);
  const ty = Math.round(h * 0.3);
  infinity(a, tx, ty, 14);
  island(a, Math.round(w * 0.88), Math.round(h * 0.64), 3, 2, 3, 0.5);
  const top = Math.round(h * 0.74);
  island(a, 5, top, 10, 5, 5, 0, 1);
  tree(a, 11, top, 5);
  telescope(a, 33, top, tx - 12, ty + 2, 1.3);
}

/** A pack's banner: an island of its own, from its seed. */
function sceneBanner(a: Art) {
  const { w, h, r } = a;
  sky(a, 0.2);
  island(a, Math.round(w * (0.3 + r() * 0.12)), Math.round(h * 0.3), 3, 2, 2, 0.5);
  const B = 3;
  const cols = 7 + Math.floor(r() * 4);
  const x0 = Math.round(w * (0.55 + r() * 0.2));
  const top = Math.round(h * 0.6);
  island(a, x0, top, cols, 3, B, 0, 1);
  if (r() < 0.6) tree(a, x0 + 3, top, 3);
  if (r() < 0.5) hut(a, x0 + cols * B - 10, top);
}

const SCENES: Record<ArtKind, (a: Art) => void> = {
  welcome: sceneWelcome,
  create: sceneCreate,
  pack: scenePack,
  browse: sceneBrowse,
  island: sceneBanner,
};
