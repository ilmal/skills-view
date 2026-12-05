/** Map camera maths: pure functions over a translate/scale camera. */

export interface Cam {
  readonly x: number;
  readonly y: number;
  readonly k: number;
}

export interface Box {
  readonly x: number;
  readonly y: number;
  readonly w: number;
  readonly h: number;
}

export interface Size {
  readonly w: number;
  readonly h: number;
}

export const MIN_K = 0.12;
export const MAX_K = 4;

const clamp = (v: number, lo: number, hi: number): number => Math.max(lo, Math.min(hi, v));

/** Parse `data-bbox="x y w h"`; null when malformed. */
export function parseBox(s: string | undefined): Box | null {
  const p = (s ?? '').split(' ').map(Number);
  const [x, y, w, h] = p;
  if (p.length !== 4 || x === undefined || y === undefined || w === undefined || h === undefined) return null;
  if (![x, y, w, h].every(Number.isFinite) || w <= 0 || h <= 0) return null;
  return {x, y, w, h};
}

/** Whole box in view, centred, a little below the HUD. */
export function fit(b: Box, view: Size): Cam {
  const k = clamp(Math.min(view.w / b.w, view.h / b.h) * 0.94, MIN_K, 2.2);
  return {x: view.w / 2 - (b.x + b.w / 2) * k, y: view.h / 2 - (b.y + b.h / 2) * k + 20, k};
}

/** First view: fit small maps; show a readable top-left slice of tall trees. */
export function start(b: Box, view: Size, radial: boolean): Cam {
  const kf = Math.min(view.w / b.w, view.h / b.h) * 0.94;
  if (radial || kf >= 0.85 || view.w < 700) return fit(b, view);
  const k = Math.min(1, Math.max(kf, 0.85, (view.w - 60) / b.w));
  return {x: 30 - b.x * k, y: 110 - (b.y + 50) * k, k};
}

/** Zoom by `f` keeping screen point (px, py) fixed. */
export function zoomAt(c: Cam, px: number, py: number, f: number): Cam {
  const k = clamp(c.k * f, MIN_K, MAX_K);
  return {x: px - ((px - c.x) * k) / c.k, y: py - ((py - c.y) * k) / c.k, k};
}

/** Centre world point (wx, wy), at least zoom 1.3, nudged left for the label. */
export function focus(c: Cam, wx: number, wy: number, view: Size): Cam {
  const k = Math.max(c.k, 1.3);
  return {x: view.w / 2 - wx * k - 80, y: view.h / 2 - wy * k, k};
}

/** Smallest pan that brings a node and its label inside the free area. */
export function ensureVisible(c: Cam, wx: number, wy: number, label: number, view: Size, rightInset: number): Cam {
  const right = view.w - rightInset;
  const sx = c.x + wx * c.k;
  const sy = c.y + wy * c.k;
  const lab = (label * 7.6 + 120) * c.k;
  let dx = 0;
  let dy = 0;
  if (sx + lab > right) dx = right - (sx + lab);
  if (sx + dx < 40) dx = 40 - sx;
  if (sy < 120) dy = 120 - sy;
  else if (sy > view.h - 120) dy = view.h - 120 - sy;
  return {x: c.x + dx, y: c.y + dy, k: c.k};
}

/** Ease between two cameras, t in [0, 1] (cubic out). */
export function lerp(a: Cam, b: Cam, t: number): Cam {
  const e = 1 - (1 - clamp(t, 0, 1)) ** 3;
  return {x: a.x + (b.x - a.x) * e, y: a.y + (b.y - a.y) * e, k: a.k + (b.k - a.k) * e};
}

/** Bounding box of world points, padded for labels. */
export function around(points: readonly {x: number; y: number}[]): Box | null {
  if (points.length === 0) return null;
  const xs = points.map(p => p.x);
  const ys = points.map(p => p.y);
  const x0 = Math.min(...xs);
  const y0 = Math.min(...ys);
  return {x: x0 - 60, y: y0 - 60, w: Math.max(...xs) - x0 + 420, h: Math.max(...ys) - y0 + 120};
}
