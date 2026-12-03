/**
 * skills-view client. The server renders every state; this script only makes
 * moving between states smooth: fetch-and-swap navigation, drawers, live
 * filters, the map camera, tooltips, trace playback and keyboard shortcuts.
 */

import {all, byId, closest, typing} from './dom.ts';
import * as map from './map.ts';
import {formUrl, go, internal, swapped} from './nav.ts';
import {tip} from './tip.ts';

const view = (): string => document.body.dataset['view'] ?? '';
const wide = (px: number): boolean => innerWidth > px;

// ---------------------------------------------------------------- drawers

function syncScrim(): void {
  const open = ['ex', 'ins'].some(id => document.getElementById(id)?.hasAttribute('data-open') === true);
  const needed = view() === 'map' ? !wide(820) : !wide(1180);
  document.getElementById('scrim')?.toggleAttribute('data-open', open && needed);
}

function panel(id: 'ex' | 'ins', open?: boolean): void {
  const el = document.getElementById(id);
  if (!el) return;
  const next = open ?? !el.hasAttribute('data-open');
  el.toggleAttribute('data-open', next);
  if (next && id === 'ex' && !wide(820)) document.getElementById('ins')?.removeAttribute('data-open');
  for (const b of all(document, `[data-panel="${id}"]`, HTMLElement)) b.toggleAttribute('data-on', next);
  syncScrim();
}

function closePanels(): boolean {
  const open = ['ex', 'ins'].filter(id => document.getElementById(id)?.hasAttribute('data-open') === true);
  for (const id of open) document.getElementById(id)?.removeAttribute('data-open');
  syncScrim();
  return open.length > 0;
}

// ---------------------------------------------------------------- playback

let timer = 0;

function stop(): void {
  clearInterval(timer);
  timer = 0;
  const b = document.querySelector('[data-play]');
  if (b) b.textContent = 'Play';
}

function stepUrl(step: number): URL | null {
  const r = byId('replay', HTMLElement);
  const tpl = r?.dataset['stepUrl'];
  if (!tpl) return null;
  const url = new URL(tpl, location.href);
  url.searchParams.set('step', String(step));
  return url;
}

function replayState(): {step: number; last: number} | null {
  const r = byId('replay', HTMLElement);
  const step = Number(r?.dataset['step']);
  const last = Number(r?.dataset['last']);
  return r && Number.isInteger(step) && Number.isInteger(last) ? {step, last} : null;
}

function play(): void {
  if (timer) {
    stop();
    return;
  }
  const s = replayState();
  if (!s) return;
  const begin = s.step >= s.last ? stepUrl(0) : null;
  if (begin) void go(begin, 'replace');
  timer = window.setInterval(() => {
    const now = replayState();
    const next = now && now.step < now.last ? stepUrl(now.step + 1) : null;
    if (!next) {
      stop();
      return;
    }
    void go(next, 'replace');
  }, 900);
  const b = document.querySelector('[data-play]');
  if (b) b.textContent = 'Pause';
}

function step(delta: number): void {
  stop();
  const s = replayState();
  const url = s ? stepUrl(Math.max(0, Math.min(s.last, s.step + delta))) : null;
  if (url) void go(url, 'replace');
}

// ---------------------------------------------------------------- after each page

function afterSwap(url: URL, prev: URL): void {
  tip(null);
  const sel = url.searchParams.get('sel');
  const selChanged = sel !== prev.searchParams.get('sel');
  if (view() === 'map') map.mount(selChanged);
  if (sel && selChanged && view() !== 'map' && !wide(1180)) panel('ins', true);
  if (!wide(820)) document.getElementById('ex')?.removeAttribute('data-open');
  if (timer) {
    const b = document.querySelector('[data-play]');
    if (b) b.textContent = 'Pause';
  }
  const cur = document.querySelector('#timeline [data-cur]');
  const list = byId('timeline', HTMLElement);
  if (cur instanceof HTMLElement && list) list.scrollTop = Math.max(0, cur.offsetTop - list.clientHeight / 2);
  syncScrim();
}

// ---------------------------------------------------------------- events

document.addEventListener('click', e => {
  if (e.defaultPrevented || e.button !== 0 || e.metaKey || e.ctrlKey || e.shiftKey || e.altKey) return;
  const p = closest(e.target, '[data-panel]', HTMLElement);
  if (p) {
    const id = p.dataset['panel'];
    if (id === 'ex' || id === 'ins') panel(id);
    return;
  }
  if (closest(e.target, '[data-close]', HTMLElement)) {
    const aside = closest(e.target, 'aside', HTMLElement);
    if (aside?.id === 'ex' || aside?.id === 'ins') panel(aside.id, false);
    return;
  }
  if (closest(e.target, '#scrim', HTMLElement)) {
    closePanels();
    return;
  }
  if (closest(e.target, '[data-play]', HTMLElement)) {
    play();
    return;
  }
  const z = closest(e.target, '[data-zoom]', HTMLElement)?.dataset['zoom'];
  if (z === 'in' || z === 'out' || z === 'fit') {
    map.zoom(z);
    return;
  }
  const a = closest(e.target, 'a[href]', HTMLAnchorElement) ?? closest(e.target, 'a[href]', SVGAElement);
  const href = a instanceof SVGAElement ? a.href.baseVal : a?.href;
  if (a && href) {
    const anchor = document.createElement('a');
    anchor.href = href;
    if (a.hasAttribute('data-full')) return;
    const url = internal(anchor);
    if (!url) return;
    e.preventDefault();
    if (!closest(e.target, '#replay', HTMLElement)) stop();
    void go(url, closest(e.target, '#replay', HTMLElement) ? 'replace' : true);
    return;
  }
  const row = closest(e.target, 'tr[data-href]', HTMLElement);
  const rowHref = row?.dataset['href'];
  if (rowHref) void go(new URL(rowHref, location.href));
});

let typingTimer = 0;
document.addEventListener('input', e => {
  const t = e.target;
  if (t instanceof HTMLInputElement && t.id === 'scrub') {
    stop();
    const url = stepUrl(Number(t.value));
    if (url) void go(url, 'replace');
    return;
  }
  const f = closest(t, 'form[data-live]', HTMLFormElement);
  if (!f) return;
  clearTimeout(typingTimer);
  typingTimer = window.setTimeout(() => void go(formUrl(f), 'replace'), 180);
});

document.addEventListener('submit', e => {
  const f = closest(e.target, 'form[data-live]', HTMLFormElement);
  if (!f) return;
  e.preventDefault();
  clearTimeout(typingTimer);
  void go(formUrl(f), 'replace').then(() => {
    if (f.dataset['live'] === 'q') map.fitMatches();
  });
});

document.addEventListener('pointermove', e => {
  if (view() === 'map') return;
  const el = closest(e.target, '[data-tip]', SVGElement);
  tip(el?.dataset['tip'] ?? null, e.clientX, e.clientY);
});

function withoutSel(): URL {
  const url = new URL(location.href);
  url.searchParams.delete('sel');
  return url;
}

document.addEventListener('keydown', e => {
  if (e.key === 'Escape') {
    if (closePanels()) return;
    if (new URL(location.href).searchParams.has('sel')) void go(withoutSel());
    return;
  }
  if (typing() || e.metaKey || e.ctrlKey || e.altKey) return;
  if (e.key === 'b' || e.key === 'B') {
    byId('baby', HTMLAnchorElement)?.click();
    return;
  }
  if (view() === 'map') {
    const pans: Record<string, [number, number]> = {ArrowLeft: [80, 0], ArrowRight: [-80, 0], ArrowUp: [0, 80], ArrowDown: [0, -80]};
    const p = pans[e.key];
    if (e.key === '+' || e.key === '=') map.zoom('in');
    else if (e.key === '-' || e.key === '_') map.zoom('out');
    else if (e.key === '0' || e.key === 'f') map.zoom('fit');
    else if (e.key === '/') {
      e.preventDefault();
      byId('mapq', HTMLInputElement)?.focus();
    } else if (p && !closest(document.activeElement, 'svg', SVGSVGElement)) {
      e.preventDefault();
      map.pan(p[0], p[1]);
    }
  }
  if (view() === 'traces') {
    if (e.key === 'ArrowRight' || e.key === 'ArrowLeft') {
      e.preventDefault();
      step(e.key === 'ArrowRight' ? 1 : -1);
    } else if (e.key === ' ') {
      e.preventDefault();
      play();
    }
  }
});

addEventListener('popstate', () => {
  stop();
  void go(new URL(location.href), false);
});
addEventListener('resize', syncScrim);

swapped(afterSwap);
afterSwap(new URL(location.href), new URL('about:blank'));
