// All UI state lives in the query string, so every view, selection and range
// is a link. The page itself is always the same index.html, which keeps
// relative URLs (assets, api/) valid under any base path.
import {createSignal} from 'solid-js';

export type Params = Readonly<Record<string, string>>;

function read(): Params {
  const out: Record<string, string> = {};
  try {
    for (const [k, v] of new URLSearchParams(window.location.search)) out[k] = v;
  } catch {
    // A sandboxed frame may not expose location; start empty.
  }
  return out;
}

const [params, setParams] = createSignal<Params>(read());

window.addEventListener('popstate', () => setParams(read()));

function write(next: Params, replace: boolean): void {
  setParams(next);
  try {
    const q = new URLSearchParams(Object.entries(next).filter(([, v]) => v !== '')).toString();
    const url = `${window.location.pathname}${q === '' ? '' : `?${q}`}`;
    if (replace) window.history.replaceState(null, '', url);
    else window.history.pushState(null, '', url);
  } catch {
    // No history in a sandboxed frame: state stays in memory.
  }
}

/** The current query parameters. */
export {params};

/** One parameter, or '' when absent. */
export function param(k: string): string {
  return params()[k] ?? '';
}

/** Merge a patch into the query; '' removes a key. */
function merge(patch: Params): Params {
  const merged = {...params(), ...patch};
  return Object.fromEntries(Object.entries(merged).filter(([, v]) => v !== ''));
}

export function nav(patch: Params, opts: {replace?: boolean} = {}): void {
  write(merge(patch), opts.replace ?? false);
}

/** A query string for a patch, for real links (middle-click, copy). */
export function href(patch: Params): string {
  const q = new URLSearchParams(merge(patch)).toString();
  return q === '' ? '?' : `?${q}`;
}
