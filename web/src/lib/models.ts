// The model behind each turn, as the router actually sent it, and plain
// words for why a turn's context jumped.
import type {Session, Turn} from '../gen/types.ts';

/** `Why` with its brands widened, so plain strings fit. */
type WhyLike = {readonly kind: 'content'} | {readonly kind: 'recount'} | {readonly kind: 'switch'; readonly from: string; readonly to: string};

const PALETTE = ['m-1', 'm-2', 'm-3', 'm-4', 'm-5', 'm-6'] as const;

/** The upstream model when the router log named one, else the model the transcript records. */
export function modelOf(t: Turn): string {
  return t.routed ?? t.model;
}

/** Was any turn of this session matched in a router log? */
export function isRouted(s: Session): boolean {
  return s.turns.some((t) => t.routed !== null);
}

/**
 * The model a lane shows for a turn. In a routed session a turn missing from
 * the log is `''` (unknown), not the router-facing name, which is no model.
 */
export function laneModel(t: Turn, routed: boolean): string {
  return routed ? (t.routed ?? '') : t.model;
}

/** `Provider/name` → `name`. */
export function short(m: string): string {
  const i = m.lastIndexOf('/');
  return i < 0 ? m : m.slice(i + 1);
}

/** Models in order of first use, each with a colour. */
export function palette(s: Session): ReadonlyMap<string, string> {
  const out = new Map<string, string>();
  const routed = isRouted(s);
  for (const t of s.turns) {
    const m = laneModel(t, routed);
    if (m !== '' && !out.has(m)) out.set(m, `var(--color-${PALETTE[out.size % PALETTE.length] ?? 'm-1'})`);
  }
  return out;
}

/** Runs of consecutive turns on one model. */
export function runs(s: Session, a: number, b: number): {model: string; from: number; to: number}[] {
  const out: {model: string; from: number; to: number}[] = [];
  const routed = isRouted(s);
  for (const t of s.turns) {
    if (t.idx < a || t.idx > b) continue;
    const m = laneModel(t, routed);
    const last = out.at(-1);
    if (last?.model === m) last.to = t.idx;
    else out.push({model: m, from: t.idx, to: t.idx});
  }
  return out;
}

/** One line on why a turn's context jumped; `null` for new content. */
export function whyText(w: WhyLike | null): string | null {
  if (w === null) return null;
  switch (w.kind) {
    case 'content':
      return null;
    case 'switch':
      return `model switch ${short(w.from)} → ${short(w.to)}: same context re-counted by another tokenizer, cache cold`;
    case 'recount':
      return 'prompt read fresh and mostly not new content: re-counted, likely by another provider';
  }
}
