/**
 * Navigation without reloads: fetch the next page from the server and swap
 * the workspace regions in place. Every link still works without script.
 */

const REGIONS = ['tabs', 'ex', 'ed', 'ins', 'sb'] as const;

type Swapped = (url: URL, prev: URL) => void;
let onSwap: Swapped = () => undefined;
let pending: AbortController | null = null;

export function swapped(f: Swapped): void {
  onSwap = f;
}

/** Same-origin page inside this app (not an asset, not a full-reload link). */
export function internal(a: HTMLAnchorElement): URL | null {
  if (a.target !== '' || a.hasAttribute('download') || a.hasAttribute('data-full')) return null;
  const url = new URL(a.href, location.href);
  const base = document.body.dataset['base'] ?? '';
  if (url.origin !== location.origin || !url.pathname.startsWith(base)) return null;
  if (url.pathname.startsWith(`${base}/assets`)) return null;
  return url;
}

function keepScroll(id: string): () => void {
  const el = document.querySelector(`#${id} .overflow-auto`) ?? document.getElementById(id);
  const top = el?.scrollTop ?? 0;
  return () => {
    const now = document.querySelector(`#${id} .overflow-auto`) ?? document.getElementById(id);
    if (now) now.scrollTop = top;
  };
}

/** Load `url` and swap it in. `push` adds a history entry; otherwise it replaces. */
export async function go(url: URL, push: boolean | 'replace' = true): Promise<void> {
  pending?.abort();
  const ctl = new AbortController();
  pending = ctl;
  const prev = new URL(location.href);
  let html: string;
  try {
    const r = await fetch(url, {signal: ctl.signal, headers: {accept: 'text/html'}});
    if (!r.ok) throw new Error(String(r.status));
    html = await r.text();
  } catch (e) {
    if (ctl.signal.aborted) return;
    location.href = url.href;
    throw e;
  }
  if (ctl.signal.aborted) return;
  const doc = new DOMParser().parseFromString(html, 'text/html');
  const focused = document.activeElement instanceof HTMLInputElement ? document.activeElement : null;
  const caret = focused?.selectionStart ?? null;
  const sameView = doc.body.dataset['view'] === document.body.dataset['view'];
  const restores = sameView ? [keepScroll('ex'), keepScroll('ed')] : [keepScroll('ex')];
  for (const id of REGIONS) {
    const next = doc.getElementById(id);
    const cur = document.getElementById(id);
    if (next && cur) cur.replaceWith(document.importNode(next, true));
  }
  const frame = document.body.firstElementChild;
  const nextFrame = doc.body.firstElementChild;
  if (frame && nextFrame) frame.className = nextFrame.className;
  for (const k of ['view', 'base']) {
    const v = doc.body.dataset[k];
    if (v !== undefined) document.body.dataset[k] = v;
  }
  document.body.toggleAttribute('data-mapmode', doc.body.hasAttribute('data-mapmode'));
  document.title = doc.title;
  for (const r of restores) r();
  if (focused?.id) {
    const again = document.getElementById(focused.id);
    if (again instanceof HTMLInputElement) {
      again.focus();
      if (caret !== null) again.setSelectionRange(caret, caret);
    }
  }
  if (push === true) history.pushState(null, '', url);
  else if (push === 'replace') history.replaceState(null, '', url);
  onSwap(url, prev);
}

/** A form's GET target as a URL (empty fields dropped). */
export function formUrl(f: HTMLFormElement): URL {
  const url = new URL(f.action, location.href);
  url.search = '';
  for (const [k, v] of new FormData(f)) {
    if (typeof v === 'string' && v !== '') url.searchParams.append(k, v);
  }
  return url;
}
