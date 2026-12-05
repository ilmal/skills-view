/** Map behaviour: camera (pan, zoom, pinch, minimap), hover neighbourhoods, tooltips. */

import {type Box, type Cam, type Size, around, ensureVisible, fit, focus, lerp, parseBox, start, zoomAt} from './camera.ts';
import {all, byId, closest, num} from './dom.ts';
import {tip} from './tip.ts';

let cam: Cam = {x: 0, y: 0, k: 1};
let camKey = '';
let anim = 0;
let box: Box | null = null;

interface Parts {
  readonly svg: SVGSVGElement;
  readonly vp: SVGGElement;
  readonly holder: HTMLElement;
}

function parts(): Parts | null {
  const svg = byId('msvg', SVGSVGElement);
  const vp = byId('vp', SVGGElement);
  const holder = byId('mapc', HTMLElement);
  return svg && vp && holder ? {svg, vp, holder} : null;
}

const size = (p: Parts): Size => ({w: p.holder.clientWidth, h: p.holder.clientHeight});

function apply(): void {
  const p = parts();
  if (!p) return;
  p.vp.setAttribute('transform', `translate(${String(cam.x)},${String(cam.y)}) scale(${String(cam.k)})`);
  const pct = byId('zpct', HTMLElement);
  if (pct) pct.textContent = `${String(Math.round(cam.k * 100))}%`;
  const r = byId('minirect', SVGRectElement);
  if (r) {
    const s = size(p);
    r.setAttribute('x', String(-cam.x / cam.k));
    r.setAttribute('y', String(-cam.y / cam.k));
    r.setAttribute('width', String(s.w / cam.k));
    r.setAttribute('height', String(s.h / cam.k));
  }
  p.svg.classList.toggle('far', cam.k < 0.55);
}

function to(next: Cam, animate: boolean): void {
  cancelAnimationFrame(anim);
  if (!animate || matchMedia('(prefers-reduced-motion: reduce)').matches) {
    cam = next;
    apply();
    return;
  }
  const from = cam;
  const t0 = performance.now();
  const step = (t: number): void => {
    const u = Math.min(1, (t - t0) / 320);
    cam = lerp(from, next, u);
    apply();
    if (u < 1) anim = requestAnimationFrame(step);
  };
  anim = requestAnimationFrame(step);
}

const insOpen = (): boolean => document.getElementById('ins')?.hasAttribute('data-open') === true;

function nodePos(el: Element): {x: number; y: number} | null {
  if (!(el instanceof SVGElement)) return null;
  const x = num(el.dataset['x']);
  const y = num(el.dataset['y']);
  return x === null || y === null ? null : {x, y};
}

/** Zoom to the nodes the search left bright. */
export function fitMatches(): void {
  const p = parts();
  if (!p) return;
  const pts = all(p.svg, '.nd:not(.dimmed)', SVGElement).flatMap(e => nodePos(e) ?? []);
  const b = around(pts);
  if (b) to(fit(b, size(p)), true);
}

/** Zoom by keyboard or button. */
export function zoom(kind: 'in' | 'out' | 'fit'): void {
  const p = parts();
  if (!p) return;
  const s = size(p);
  if (kind === 'fit') {
    if (box) to(fit(box, s), true);
  } else {
    to(zoomAt(cam, s.w / 2, s.h / 2, kind === 'in' ? 1.25 : 0.8), false);
  }
}

export function pan(dx: number, dy: number): void {
  cam = {...cam, x: cam.x + dx, y: cam.y + dy};
  apply();
}

let hovered: string | null = null;

function hover(svg: SVGSVGElement, node: SVGElement | null): void {
  const n = node?.dataset['n'] ?? null;
  if (n === hovered) return;
  hovered = n;
  for (const e of all(svg, '.nb', Element)) e.classList.remove('nb');
  if (!node) {
    svg.classList.remove('hovering');
    return;
  }
  const keys = new Set((node.dataset['nb'] ?? '').split(' '));
  for (const e of all(svg, '[data-k]', SVGElement)) {
    if ((e.dataset['k'] ?? '').split(' ').every(k => keys.has(k))) e.classList.add('nb');
  }
  svg.classList.add('hovering');
}

/** Wire a freshly swapped-in map. `selChanged` pans the selection into view. */
export function mount(selChanged: boolean): void {
  const p = parts();
  if (!p) return;
  box = parseBox(p.svg.dataset['bbox']);
  const key = p.svg.dataset['camkey'] ?? '';
  if (key !== camKey && box) cam = start(box, size(p), p.svg.hasAttribute('data-radial'));
  camKey = key;
  apply();
  if (selChanged) {
    const sel = p.svg.querySelector('.nd.sel');
    const at = sel ? nodePos(sel) : null;
    if (sel instanceof SVGElement && at) {
      const inset = insOpen() && innerWidth > 820 ? 440 : 40;
      to(ensureVisible(cam, at.x, at.y, (sel.dataset['n'] ?? '').length, size(p), inset), true);
    }
  }
  bind(p);
}

function bind(p: Parts): void {
  const {svg, holder} = p;
  const pts = new Map<number, {x: number; y: number}>();
  let drag: {x: number; y: number; cam: Cam} | null = null;
  let moved = 0;
  let pinch: {d: number; k: number} | null = null;
  const local = (cx: number, cy: number): {x: number; y: number} => {
    const r = holder.getBoundingClientRect();
    return {x: cx - r.left, y: cy - r.top};
  };
  svg.addEventListener('pointerdown', e => {
    pts.set(e.pointerId, {x: e.clientX, y: e.clientY});
    if (pts.size === 1) {
      drag = {x: e.clientX, y: e.clientY, cam};
      moved = 0;
    } else if (pts.size === 2) {
      const [a, b] = [...pts.values()];
      if (a && b) pinch = {d: Math.hypot(a.x - b.x, a.y - b.y), k: cam.k};
      drag = null;
    }
  });
  svg.addEventListener('pointermove', e => {
    if (pts.has(e.pointerId)) pts.set(e.pointerId, {x: e.clientX, y: e.clientY});
    const [a, b] = [...pts.values()];
    if (pinch && a && b) {
      const m = local((a.x + b.x) / 2, (a.y + b.y) / 2);
      cam = zoomAt(cam, m.x, m.y, (pinch.k * Math.hypot(a.x - b.x, a.y - b.y)) / pinch.d / cam.k);
      apply();
      return;
    }
    if (drag) {
      moved = Math.max(moved, Math.hypot(e.clientX - drag.x, e.clientY - drag.y));
      if (moved > 3) {
        if (!svg.hasPointerCapture(e.pointerId)) svg.setPointerCapture(e.pointerId);
        svg.classList.add('grabbing');
        cam = {...drag.cam, x: drag.cam.x + e.clientX - drag.x, y: drag.cam.y + e.clientY - drag.y};
        apply();
        tip(null);
      }
      return;
    }
    const node = closest(e.target, '.nd', SVGElement);
    hover(svg, node);
    tip(node?.dataset['tip'] ?? null, e.clientX, e.clientY);
  });
  const up = (e: PointerEvent): void => {
    pts.delete(e.pointerId);
    if (pts.size < 2) pinch = null;
    svg.classList.remove('grabbing');
    drag = null;
  };
  svg.addEventListener('pointerup', up);
  svg.addEventListener('pointercancel', up);
  svg.addEventListener('pointerleave', () => {
    hover(svg, null);
    tip(null);
  });
  // A drag must not count as a click on a node link.
  svg.addEventListener(
    'click',
    e => {
      if (moved > 3) {
        e.preventDefault();
        e.stopPropagation();
      }
    },
    true,
  );
  svg.addEventListener('dblclick', e => {
    const node = closest(e.target, '.nd', SVGElement);
    const at = node ? nodePos(node) : null;
    if (at) to(focus(cam, at.x, at.y, size(p)), true);
    else {
      const m = local(e.clientX, e.clientY);
      cam = zoomAt(cam, m.x, m.y, 1.6);
      apply();
    }
  });
  svg.addEventListener(
    'wheel',
    e => {
      e.preventDefault();
      const m = local(e.clientX, e.clientY);
      cam = zoomAt(cam, m.x, m.y, Math.exp(-e.deltaY * (e.ctrlKey ? 0.01 : 0.0018)));
      apply();
    },
    {passive: false},
  );
  const mini = byId('mini', SVGSVGElement);
  if (mini && box) {
    const b = box;
    let down = false;
    const go = (e: PointerEvent): void => {
      const r = mini.getBoundingClientRect();
      const s = Math.max(b.w / r.width, b.h / r.height);
      const x = b.x + (e.clientX - r.left - (r.width - b.w / s) / 2) * s;
      const y = b.y + (e.clientY - r.top - (r.height - b.h / s) / 2) * s;
      cam = {...cam, x: holder.clientWidth / 2 - x * cam.k, y: holder.clientHeight / 2 - y * cam.k};
      apply();
    };
    mini.addEventListener('pointerdown', e => {
      down = true;
      mini.setPointerCapture(e.pointerId);
      go(e);
    });
    mini.addEventListener('pointermove', e => {
      if (down) go(e);
    });
    mini.addEventListener('pointerup', () => {
      down = false;
    });
  }
  new ResizeObserver(() => {
    apply();
  }).observe(holder);
}
