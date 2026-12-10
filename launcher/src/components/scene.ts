// Procedural animated background: a teal night over floating voxel islands.
// Original art (no game assets), in the Hytale: Infinite emblem's colours: deep teal, slate, copper
// and brass. The accent colour lights the aurora and the infinity sign, as the emblem's cyan glow.

type RNG = () => number;

export function rng(seed: number): RNG {
  let s = seed | 0;
  return () => {
    s = (s + 0x6d2b79f5) | 0;
    let t = Math.imul(s ^ (s >>> 15), 1 | s);
    t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

export function hexToRgb(hex: string): [number, number, number] {
  const m = /^#?([0-9a-f]{6})$/i.exec(hex);
  const n = m ? parseInt(m[1], 16) : 0x36d6cb;
  return [(n >> 16) & 255, (n >> 8) & 255, n & 255];
}

const rgba = (c: [number, number, number], a: number) => `rgba(${c[0]},${c[1]},${c[2]},${a})`;

function canvas(w: number, h: number): [HTMLCanvasElement, CanvasRenderingContext2D] {
  const c = document.createElement("canvas");
  c.width = Math.max(1, Math.ceil(w));
  c.height = Math.max(1, Math.ceil(h));
  return [c, c.getContext("2d")!];
}

function glowSprite(color: [number, number, number], size = 64): HTMLCanvasElement {
  const [c, g] = canvas(size, size);
  const grad = g.createRadialGradient(size / 2, size / 2, 0, size / 2, size / 2, size / 2);
  grad.addColorStop(0, rgba(color, 1));
  grad.addColorStop(0.25, rgba(color, 0.55));
  grad.addColorStop(1, rgba(color, 0));
  g.fillStyle = grad;
  g.fillRect(0, 0, size, size);
  return c;
}

// ---------------------------------------------------------------------------------------------
// Voxel islands
// ---------------------------------------------------------------------------------------------

interface IslandSpec {
  x: number; // left edge (layout px)
  y: number; // grass surface (layout px)
  cols: number;
  depth: number;
  block: number;
  seed: number;
  trees?: number[];
  hut?: number;
  crystals?: number;
  waterfall?: boolean;
  bob: number;
  phase: number;
  shade: number; // 0 = full colour, 1 = fully hazed into the sky
}

interface IslandSprite {
  spec: IslandSpec;
  img: HTMLCanvasElement;
  ox: number; // sprite offset relative to spec.x
  oy: number; // sprite offset relative to spec.y
  scale: number;
  windows: { x: number; y: number }[];
  crystals: { x: number; y: number }[];
  waterfall?: { x: number; y: number; w: number };
}

/** The islands' colours, shared with the card art (pixelArt.ts). */
export const PAL = {
  grass: ["#47cf90", "#3dbd83", "#56dc9c"],
  grassDark: "#2b9a72",
  dirt: ["#7a5445", "#6d4a3d", "#83604f"],
  stone: ["#46595c", "#3f5255", "#384a4d", "#4e6467"],
  stoneDeep: ["#283a3d", "#233437", "#2d4043"],
  wood: "#6e4a33",
  woodDark: "#553825",
  leaves: ["#2fa877", "#38bb86", "#279268", "#46c994"],
  wall: "#d7b48d",
  wallShade: "#b8916b",
  roof: ["#a8622c", "#934f24", "#bb7636"],
  vine: "#2f8f6a",
  brass: "#c4924d",
  brassLit: "#efd39b",
  brassDark: "#6c4720",
  crystal: "#8ff7ee",
};

function mixHex(hex: string, toward: [number, number, number], t: number): string {
  const c = hexToRgb(hex);
  const m = c.map((v, i) => Math.round(v + (toward[i] - v) * t)) as [number, number, number];
  return `rgb(${m[0]},${m[1]},${m[2]})`;
}

function buildIsland(spec: IslandSpec, haze: [number, number, number]): IslandSprite {
  const S = 2; // render at 2x for crisp edges
  const B = spec.block * S;
  const r = rng(spec.seed);
  const pick = <T,>(arr: T[]) => arr[Math.floor(r() * arr.length)];
  const col = (hex: string) => mixHex(hex, haze, spec.shade);

  const above = 9; // rows of headroom for trees and huts
  const width = spec.cols * B + B * 4;
  const height = (spec.depth + above + 4) * B;
  const [img, g] = canvas(width, height);
  const x0 = B * 2;
  const y0 = above * B;

  const depthAt: number[] = [];
  for (let i = 0; i < spec.cols; i++) {
    const d = Math.abs(i - (spec.cols - 1) / 2) / (spec.cols / 2);
    depthAt.push(Math.max(1, Math.round(spec.depth * Math.pow(Math.max(0, 1 - d), 1.15) + r() * 1.8)));
  }
  // Surface bumps: a few columns one block higher.
  const lift: number[] = depthAt.map((_, i) => (i > 1 && i < spec.cols - 2 && r() < 0.18 ? 1 : 0));

  const block = (x: number, y: number, fill: string, hi = 0.18, lo = 0.22) => {
    g.fillStyle = fill;
    g.fillRect(x, y, B, B);
    g.fillStyle = `rgba(255,255,255,${hi})`;
    g.fillRect(x, y, B, Math.max(1, B / 7));
    g.fillStyle = `rgba(0,0,0,${lo})`;
    g.fillRect(x, y + B - Math.max(1, B / 7), B, Math.max(1, B / 7));
  };

  for (let i = 0; i < spec.cols; i++) {
    const x = x0 + i * B;
    if (lift[i]) block(x, y0 - B, col(pick(PAL.grass)), 0.3, 0.1);
    for (let j = 0; j < depthAt[i]; j++) {
      const y = y0 + j * B;
      let fill: string;
      if (j === 0) fill = lift[i] ? pick(PAL.dirt) : pick(PAL.grass);
      else if (j < 3) fill = pick(PAL.dirt);
      else if (j < depthAt[i] - 2) fill = pick(PAL.stone);
      else fill = pick(PAL.stoneDeep);
      block(x, y, col(fill), j === 0 ? 0.32 : 0.12, 0.25);
    }
    // Grass drips over the dirt.
    if (r() < 0.45) {
      g.fillStyle = col(PAL.grassDark);
      g.fillRect(x + Math.floor(r() * 3) * (B / 4), y0 + B, B / 4, B * (0.3 + r() * 0.5));
    }
  }

  // Hanging vines from the underside.
  for (let i = 1; i < spec.cols - 1; i++) {
    if (r() < 0.22) {
      const x = x0 + i * B + B * 0.4;
      const y = y0 + depthAt[i] * B;
      const len = B * (1 + r() * 3);
      g.fillStyle = col(PAL.vine);
      g.fillRect(x, y - B * 0.2, Math.max(2, B / 5), len);
      g.fillStyle = col(pick(PAL.leaves));
      g.fillRect(x - B * 0.15, y + len - B * 0.3, B * 0.5, B * 0.35);
    }
  }

  // Crystals embedded in the stone.
  const crystals: { x: number; y: number }[] = [];
  for (let k = 0; k < (spec.crystals ?? 0); k++) {
    const i = 2 + Math.floor(r() * (spec.cols - 4));
    const j = 3 + Math.floor(r() * Math.max(1, depthAt[i] - 4));
    if (j >= depthAt[i]) continue;
    const cx = x0 + i * B + B / 2;
    const cy = y0 + j * B + B / 2;
    g.fillStyle = PAL.crystal;
    g.beginPath();
    g.moveTo(cx, cy - B * 0.45);
    g.lineTo(cx + B * 0.28, cy);
    g.lineTo(cx, cy + B * 0.45);
    g.lineTo(cx - B * 0.28, cy);
    g.closePath();
    g.fill();
    g.fillStyle = "rgba(255,255,255,0.8)";
    g.fillRect(cx - B * 0.06, cy - B * 0.3, B * 0.12, B * 0.3);
    crystals.push({ x: cx / S, y: cy / S });
  }

  // Trees.
  for (const t of spec.trees ?? []) {
    const tx = x0 + t * B;
    const base = y0 - lift[t] * B;
    const h = 3 + Math.floor(r() * 2);
    for (let k = 1; k <= h; k++) block(tx, base - k * B, col(k % 2 ? PAL.wood : PAL.woodDark), 0.08, 0.2);
    const top = base - h * B;
    const shape = [
      [-2, 0], [-1, 0], [0, 0], [1, 0], [2, 0],
      [-2, -1], [-1, -1], [0, -1], [1, -1], [2, -1],
      [-1, -2], [0, -2], [1, -2],
      [0, -3],
    ];
    for (const [dx, dy] of shape) {
      if (Math.abs(dx) === 2 && r() < 0.3) continue;
      block(tx + dx * B, top + dy * B - B, col(pick(PAL.leaves)), 0.22, 0.18);
    }
  }

  // A small hut with a warm window.
  const windows: { x: number; y: number }[] = [];
  if (spec.hut !== undefined) {
    const hx = x0 + spec.hut * B;
    const base = y0;
    const w = 4 * B;
    const wallH = 2.6 * B;
    g.fillStyle = col(PAL.wall);
    g.fillRect(hx, base - wallH, w, wallH);
    g.fillStyle = col(PAL.wallShade);
    g.fillRect(hx + w - B * 0.6, base - wallH, B * 0.6, wallH);
    for (let k = 0; k < 4; k++) {
      g.fillStyle = col(PAL.wood);
      g.fillRect(hx + k * B, base - wallH, B * 0.12, wallH);
    }
    // Stepped roof.
    for (let step = 0; step < 4; step++) {
      g.fillStyle = col(PAL.roof[step % PAL.roof.length]);
      const inset = step * B * 0.55;
      g.fillRect(hx - B * 0.6 + inset, base - wallH - (step + 1) * B * 0.55, w + B * 1.2 - inset * 2, B * 0.6);
    }
    g.fillStyle = "#3a2618";
    g.fillRect(hx + B * 0.5, base - B * 1.5, B * 0.9, B * 1.5);
    g.fillStyle = "#ffcf7a";
    g.fillRect(hx + B * 2.2, base - B * 1.9, B * 1.0, B * 0.8);
    g.fillStyle = "rgba(90,50,20,0.9)";
    g.fillRect(hx + B * 2.65, base - B * 1.9, B * 0.1, B * 0.8);
    windows.push({ x: (hx + B * 2.7) / S, y: (base - B * 1.5) / S });
  }

  let waterfall: IslandSprite["waterfall"];
  if (spec.waterfall) {
    const i = spec.cols - 1;
    waterfall = { x: (x0 + i * B + B * 0.6) / S, y: (y0 - lift[i] * B + B * 0.2) / S, w: (B * 1.1) / S };
  }

  return { spec, img, ox: -x0 / S, oy: -y0 / S, scale: 1 / S, windows, crystals, waterfall };
}

// ---------------------------------------------------------------------------------------------
// Scene
// ---------------------------------------------------------------------------------------------

interface Star { x: number; y: number; r: number; p: number; s: number }
interface Mote { x: number; y: number; vx: number; vy: number; r: number; p: number; warm: boolean }
interface Cloud { x: number; y: number; w: number; h: number; speed: number; a: number }

export interface Scene {
  layout(w: number, h: number): void;
  draw(ctx: CanvasRenderingContext2D, t: number): void;
  /** Whether the airship is in the sky at `t`, so its video need only play while it is. */
  airshipFlying(t: number): boolean;
}

/** The airship's tour, in seconds: first seen soon after the launcher opens, then every period. */
const AIRSHIP = { firstAt: 4, period: 110, out: 30, turn: 4, back: 38 };
/** The airship video's frame: width over height. */
const AIRSHIP_ASPECT = 320 / 210;

interface AirshipPose {
  /** Centre of the ship. */
  x: number;
  y: number;
  /** Width; the height follows from the video's aspect. */
  w: number;
  /** 1 facing left (as drawn), -1 facing right; between the two while it turns. */
  facing: number;
  /** Far off: drawn behind the islands, a little hazed. */
  far: boolean;
}

const lerp = (a: number, b: number, u: number) => a + (b - a) * u;
const smooth = (u: number) => u * u * (3 - 2 * u);

/**
 * @param airship the airship's current video frame, or null while it has none (not loaded yet,
 *   or no airship at all)
 */
export function createScene(accent: string, accentAlt: string, airship?: () => CanvasImageSource | null): Scene {
  const A = hexToRgb(accent);
  const A2 = hexToRgb(accentAlt);
  const haze: [number, number, number] = [20, 64, 72];
  let W = 1024;
  let H = 640;
  let sky: HTMLCanvasElement | null = null;
  let ridges: HTMLCanvasElement | null = null;
  let ground: HTMLCanvasElement | null = null;
  let islands: IslandSprite[] = [];
  let stars: Star[] = [];
  let motes: Mote[] = [];
  let clouds: Cloud[] = [];
  const warmGlow = glowSprite([255, 196, 104]);
  const coolGlow = glowSprite([120, 240, 228]);
  const accentGlow = glowSprite(A);
  const brassGlow = glowSprite(A2);
  const whiteGlow = glowSprite([228, 255, 246]);
  // The aurora's second curtain: the accent leaning green, as auroras do.
  const auroraGreen: [number, number, number] = [
    Math.round(A[0] * 0.55 + 90 * 0.45),
    Math.round(A[1] * 0.55 + 232 * 0.45),
    Math.round(A[2] * 0.55 + 160 * 0.45),
  ];
  const cloudSprite = (() => {
    const [c, g] = canvas(256, 96);
    const grad = g.createRadialGradient(128, 48, 4, 128, 48, 120);
    grad.addColorStop(0, "rgba(140,212,204,0.42)");
    grad.addColorStop(1, "rgba(140,212,204,0)");
    g.fillStyle = grad;
    g.scale(1, 0.4);
    g.beginPath();
    g.arc(128, 120, 120, 0, Math.PI * 2);
    g.fill();
    return c;
  })();

  function buildSky() {
    const [c, g] = canvas(W, H);
    const grad = g.createLinearGradient(0, 0, 0, H);
    grad.addColorStop(0, "#01070b");
    grad.addColorStop(0.35, "#041c25");
    grad.addColorStop(0.62, "#08343e");
    grad.addColorStop(0.82, "#104c53");
    grad.addColorStop(1, "#1a6766");
    g.fillStyle = grad;
    g.fillRect(0, 0, W, H);
    // A glow on the horizon behind the hero island.
    const warm = g.createRadialGradient(W * 0.78, H * 0.78, 10, W * 0.78, H * 0.78, W * 0.55);
    warm.addColorStop(0, "rgba(70,200,186,0.24)");
    warm.addColorStop(0.5, "rgba(30,130,132,0.09)");
    warm.addColorStop(1, "rgba(30,130,132,0)");
    g.fillStyle = warm;
    g.fillRect(0, 0, W, H);
    // Moon.
    const mx = W * 0.86;
    const my = H * 0.24;
    const halo = g.createRadialGradient(mx, my, 10, mx, my, 120);
    halo.addColorStop(0, "rgba(220,255,244,0.3)");
    halo.addColorStop(1, "rgba(220,255,244,0)");
    g.fillStyle = halo;
    g.fillRect(mx - 130, my - 130, 260, 260);
    g.fillStyle = "#e6f7ef";
    g.beginPath();
    g.arc(mx, my, 30, 0, Math.PI * 2);
    g.fill();
    g.fillStyle = "rgba(118,168,158,0.38)";
    for (const [dx, dy, rr] of [[-9, -6, 6], [8, 7, 4], [4, -12, 3], [-4, 12, 3]]) {
      g.beginPath();
      g.arc(mx + dx, my + dy, rr, 0, Math.PI * 2);
      g.fill();
    }
    sky = c;
  }

  function buildRidges() {
    const [c, g] = canvas(W, H);
    const r = rng(7);
    const layers = [
      { base: H * 0.7, amp: 70, col: "#0d3a42", rim: "rgba(120,235,222,0.2)", step: 14 },
      { base: H * 0.78, amp: 60, col: "#0a2d35", rim: "rgba(110,220,210,0.16)", step: 18 },
      { base: H * 0.86, amp: 46, col: "#072229", rim: "rgba(100,205,198,0.14)", step: 22 },
    ];
    for (const L of layers) {
      const p1 = r() * 10;
      const p2 = r() * 10;
      g.fillStyle = L.col;
      const tops: [number, number][] = [];
      for (let x = 0; x <= W + L.step; x += L.step) {
        const n = Math.sin(x * 0.006 + p1) * 0.6 + Math.sin(x * 0.017 + p2) * 0.3 + (r() - 0.5) * 0.25;
        const y = Math.round((L.base - n * L.amp) / 6) * 6;
        tops.push([x, y]);
        g.fillRect(x, y, L.step, H - y);
      }
      g.fillStyle = L.rim;
      for (const [x, y] of tops) g.fillRect(x, y, L.step, 2);
    }
    ridges = c;
  }

  function buildGround() {
    const [c, g] = canvas(W, H);
    const r = rng(11);
    const step = 16;
    for (let x = 0; x < W; x += step) {
      const left = Math.max(0, 1 - x / (W * 0.55));
      const right = Math.max(0, (x - W * 0.82) / (W * 0.18));
      const h = 26 + left * 70 + right * 30 + Math.round(r() * 2) * 8;
      const y = Math.round((H - h) / 8) * 8;
      g.fillStyle = "#04151a";
      g.fillRect(x, y, step, H - y);
      g.fillStyle = "#0f3036";
      g.fillRect(x, y, step, 3);
      if (r() < 0.35) {
        g.fillStyle = "#0a252b";
        const bw = 4 + Math.floor(r() * 3) * 2;
        g.fillRect(x + 4, y - bw, 3, bw);
        g.fillRect(x + 9, y - bw * 0.6, 3, bw * 0.6);
      }
    }
    ground = c;
  }

  function buildIslands() {
    const s = Math.min(W / 1024, H / 640);
    const specs: IslandSpec[] = [
      // The left ~65% is covered by the logo, news and play controls: keep the art to the right.
      { x: W * 0.665, y: H * 0.58, cols: 22, depth: 9, block: 12 * s, seed: 3, trees: [3, 17], hut: 8, crystals: 4, waterfall: true, bob: 4, phase: 0, shade: 0 },
      { x: W * 0.655, y: H * 0.25, cols: 9, depth: 5, block: 8 * s, seed: 21, trees: [4], crystals: 1, bob: 6, phase: 1.7, shade: 0.35 },
      { x: W * 0.9, y: H * 0.43, cols: 8, depth: 5, block: 8 * s, seed: 34, trees: [2], crystals: 1, bob: 5, phase: 3.1, shade: 0.3 },
    ];
    // Far islands first.
    islands = specs.sort((a, b) => b.shade - a.shade).map((spec) => buildIsland(spec, haze));
  }

  function buildParticles() {
    const r = rng(99);
    stars = Array.from({ length: 150 }, () => ({
      x: r() * W,
      y: r() * H * 0.62,
      r: 0.4 + r() * 1.1,
      p: r() * Math.PI * 2,
      s: 0.6 + r() * 1.8,
    }));
    motes = Array.from({ length: 46 }, () => ({
      x: r() * W,
      y: H * 0.35 + r() * H * 0.62,
      vx: (r() - 0.5) * 6,
      vy: -3 - r() * 7,
      r: 5 + r() * 9,
      p: r() * Math.PI * 2,
      warm: r() < 0.6,
    }));
    clouds = Array.from({ length: 6 }, (_, i) => ({
      x: r() * W,
      y: H * (0.42 + r() * 0.3),
      w: 260 + r() * 260,
      h: 70 + r() * 50,
      speed: 3 + r() * 5 + i,
      a: 0.25 + r() * 0.25,
    }));
  }

  function layout(w: number, h: number) {
    W = w;
    H = h;
    buildSky();
    buildRidges();
    buildGround();
    buildIslands();
    buildParticles();
  }

  function drawAurora(ctx: CanvasRenderingContext2D, t: number) {
    ctx.save();
    ctx.globalCompositeOperation = "lighter";
    const bands = [
      { base: H * 0.2, amp: 22, color: A, alpha: 0.27, speed: 0.22, freq: 0.0055, off: 0 },
      { base: H * 0.27, amp: 30, color: auroraGreen, alpha: 0.2, speed: -0.16, freq: 0.0042, off: 2 },
    ];
    for (const b of bands) {
      ctx.beginPath();
      const pts: [number, number][] = [];
      for (let x = 0; x <= W; x += 16) {
        const y = b.base + Math.sin(x * b.freq + t * b.speed + b.off) * b.amp + Math.sin(x * b.freq * 2.3 - t * b.speed * 0.7) * b.amp * 0.4;
        pts.push([x, y]);
      }
      ctx.moveTo(0, pts[0][1] - 90);
      for (const [x, y] of pts) ctx.lineTo(x, y - 90);
      for (let i = pts.length - 1; i >= 0; i--) ctx.lineTo(pts[i][0], pts[i][1] + 14);
      ctx.closePath();
      const grad = ctx.createLinearGradient(0, b.base - 110, 0, b.base + 40);
      grad.addColorStop(0, rgba(b.color, 0));
      grad.addColorStop(0.7, rgba(b.color, b.alpha));
      grad.addColorStop(0.85, rgba(b.color, b.alpha * 1.5));
      grad.addColorStop(1, rgba(b.color, 0));
      ctx.fillStyle = grad;
      ctx.fill();
    }
    ctx.restore();
  }

  function drawInfinity(ctx: CanvasRenderingContext2D, t: number) {
    // Light drifting along a lemniscate: the "infinite" mark in the sky.
    const cx = W * 0.47;
    const cy = H * 0.13;
    const a = Math.min(W, H) * 0.14;
    ctx.save();
    ctx.globalCompositeOperation = "lighter";
    const n = 70;
    for (let i = 0; i < n; i++) {
      const u = (i / n) * Math.PI * 2 + t * 0.35;
      const d = 1 + Math.sin(u) ** 2;
      const x = cx + (a * Math.cos(u)) / d;
      const y = cy + (a * Math.sin(u) * Math.cos(u)) / d;
      const tw = 0.35 + 0.35 * Math.sin(t * 2 + i * 1.7);
      const size = 7 + 5 * tw;
      ctx.globalAlpha = 0.18 + tw * 0.25;
      // Mostly the accent's glow, with white sparks and the odd brass one, as in the emblem.
      const glow = i % 3 === 0 ? whiteGlow : i % 7 === 1 ? brassGlow : accentGlow;
      ctx.drawImage(glow, x - size / 2, y - size / 2, size, size);
    }
    ctx.restore();
  }

  /**
   * Where the airship is at `t`, or null between tours: in from the right, near, cruising to a
   * turn short of the logo; then away to the right, further off and higher, behind the islands.
   */
  function airshipPose(t: number): AirshipPose | null {
    const k = t - AIRSHIP.firstAt;
    if (k < 0) return null;
    const c = k % AIRSHIP.period;
    const nearW = W * 0.125;
    const farW = W * 0.085;
    const nearY = H * 0.23;
    const farY = H * 0.16;
    const turnX = W * 0.42;
    const bob = Math.sin(t * 1.1) * 3 + Math.sin(t * 0.37 + 1) * 2;
    if (c < AIRSHIP.out) {
      // Cruising in, slowing as it nears the turn.
      const u = c / AIRSHIP.out;
      const x = lerp(W + nearW, turnX, 0.55 * u + 0.45 * (1 - (1 - u) ** 2));
      return { x, y: nearY + bob, w: nearW, facing: 1, far: false };
    }
    if (c < AIRSHIP.out + AIRSHIP.turn) {
      // Swinging round, drifting a little further on, and drawing away.
      const v = (c - AIRSHIP.out) / AIRSHIP.turn;
      const e = smooth(v);
      const x = turnX - Math.sin(Math.PI * v) * W * 0.025;
      return { x, y: lerp(nearY, farY, e) + bob, w: lerp(nearW, farW, e), facing: Math.cos(Math.PI * e), far: e > 0.5 };
    }
    if (c < AIRSHIP.out + AIRSHIP.turn + AIRSHIP.back) {
      // Away to the right, gathering speed.
      const u = (c - AIRSHIP.out - AIRSHIP.turn) / AIRSHIP.back;
      const x = lerp(turnX, W + farW, 0.5 * u + 0.5 * u * u);
      return { x, y: farY + bob * 0.7, w: farW, facing: -1, far: true };
    }
    return null;
  }

  function drawAirship(ctx: CanvasRenderingContext2D, pose: AirshipPose, frame: CanvasImageSource) {
    const h = pose.w / AIRSHIP_ASPECT;
    ctx.save();
    ctx.translate(pose.x, pose.y);
    ctx.scale(pose.facing, 1);
    ctx.globalAlpha = pose.far ? 0.88 : 1;
    ctx.drawImage(frame, -pose.w / 2, -h / 2, pose.w, h);
    ctx.restore();
  }

  function draw(ctx: CanvasRenderingContext2D, t: number) {
    if (!sky || !ridges || !ground) return;
    const pose = airshipPose(t);
    const frame = pose ? (airship?.() ?? null) : null;
    ctx.globalAlpha = 1;
    ctx.globalCompositeOperation = "source-over";
    ctx.drawImage(sky, 0, 0, W, H);

    // Stars.
    for (const s of stars) {
      const a = 0.35 + 0.65 * (0.5 + 0.5 * Math.sin(t * s.s + s.p));
      ctx.fillStyle = `rgba(225,250,242,${a * 0.8})`;
      ctx.fillRect(s.x, s.y, s.r * 1.6, s.r * 1.6);
    }
    drawAurora(ctx, t);
    drawInfinity(ctx, t);

    // Clouds behind the ridges.
    for (const c of clouds) {
      const x = ((c.x + t * c.speed) % (W + c.w)) - c.w;
      ctx.globalAlpha = c.a;
      ctx.drawImage(cloudSprite, x, c.y - c.h / 2, c.w, c.h);
    }
    ctx.globalAlpha = 1;
    ctx.drawImage(ridges, 0, 0, W, H);

    // The airship, far off: behind the islands.
    if (pose && frame && pose.far) drawAirship(ctx, pose, frame);

    // Islands (far to near), bobbing gently.
    for (const isl of islands) {
      const s = isl.spec;
      const dy = Math.sin(t * 0.6 + s.phase) * s.bob;
      const ix = s.x + isl.ox;
      const iy = s.y + isl.oy + dy;
      ctx.drawImage(isl.img, ix, iy, isl.img.width * isl.scale, isl.img.height * isl.scale);
      for (const c of isl.crystals) {
        const pulse = 18 + Math.sin(t * 2 + c.x) * 5;
        ctx.globalAlpha = 0.5;
        ctx.globalCompositeOperation = "lighter";
        ctx.drawImage(coolGlow, ix + c.x - pulse / 2, iy + c.y - pulse / 2, pulse, pulse);
        ctx.globalCompositeOperation = "source-over";
        ctx.globalAlpha = 1;
      }
      for (const w of isl.windows) {
        const flick = 34 + Math.sin(t * 7 + s.phase) * 2 + Math.sin(t * 13) * 1.5;
        ctx.globalAlpha = 0.75;
        ctx.globalCompositeOperation = "lighter";
        ctx.drawImage(warmGlow, ix + w.x - flick / 2, iy + w.y - flick / 2, flick, flick);
        ctx.globalCompositeOperation = "source-over";
        ctx.globalAlpha = 1;
      }
      if (isl.waterfall) {
        const wf = isl.waterfall;
        const x = ix + wf.x;
        const y0 = iy + wf.y;
        const len = H - y0;
        const grad = ctx.createLinearGradient(0, y0, 0, H);
        grad.addColorStop(0, "rgba(140,240,232,0.85)");
        grad.addColorStop(0.6, "rgba(110,214,214,0.45)");
        grad.addColorStop(1, "rgba(110,214,214,0.1)");
        ctx.fillStyle = grad;
        ctx.fillRect(x, y0, wf.w, len);
        ctx.fillStyle = "rgba(230,255,250,0.65)";
        for (let k = 0; k < 9; k++) {
          const yy = y0 + ((t * 140 + k * 61) % len);
          ctx.fillRect(x + (k % 3) * (wf.w / 3), yy, Math.max(1.5, wf.w / 6), 14 + (k % 4) * 6);
        }
        ctx.globalAlpha = 0.35;
        ctx.drawImage(whiteGlow, x - 40, H - 70, wf.w + 80, 90);
        ctx.globalAlpha = 1;
      }
    }

    // The airship, near: in front of the islands.
    if (pose && frame && !pose.far) drawAirship(ctx, pose, frame);

    // Fireflies.
    ctx.save();
    ctx.globalCompositeOperation = "lighter";
    for (const m of motes) {
      const x = (((m.x + t * m.vx + Math.sin(t * 0.7 + m.p) * 14) % W) + W) % W;
      const yRange = H * 0.65;
      const y = H * 0.35 + ((((m.y - H * 0.35 + t * m.vy) % yRange) + yRange) % yRange);
      const a = 0.25 + 0.6 * Math.max(0, Math.sin(t * 1.6 + m.p));
      ctx.globalAlpha = a;
      ctx.drawImage(m.warm ? warmGlow : coolGlow, x - m.r / 2, y - m.r / 2, m.r, m.r);
    }
    ctx.restore();

    ctx.drawImage(ground, 0, 0, W, H);
  }

  return { layout, draw, airshipFlying: (t) => airshipPose(t) !== null };
}
