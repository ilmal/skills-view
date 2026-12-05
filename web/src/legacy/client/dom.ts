/** Typed DOM lookups: every query states the element type it needs. */

export function byId<T extends Element>(id: string, type: abstract new () => T): T | null {
  const el = document.getElementById(id);
  return el instanceof type ? el : null;
}

export function closest<T extends Element>(target: EventTarget | null, selector: string, type: abstract new () => T): T | null {
  if (!(target instanceof Element)) return null;
  const el = target.closest(selector);
  return el instanceof type ? el : null;
}

export function all<T extends Element>(root: ParentNode, selector: string, type: abstract new () => T): T[] {
  return [...root.querySelectorAll(selector)].filter((e): e is T => e instanceof type);
}

export const num = (s: string | undefined): number | null => {
  const v = Number(s);
  return s === undefined || s === '' || !Number.isFinite(v) ? null : v;
};

/** Is the user typing in a field? */
export const typing = (): boolean => {
  const a = document.activeElement;
  return a instanceof HTMLInputElement || a instanceof HTMLTextAreaElement || a instanceof HTMLSelectElement;
};
