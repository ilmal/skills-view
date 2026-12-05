// Context composition over turns: estimated bands stacked under the real
// context line, with spikes and resets marked. Drag to zoom into a range,
// click to inspect a turn.
import {For, Show, createMemo, createSignal, type JSX} from 'solid-js';
import type {Category, Session} from '../../gen/types.ts';
import {CATEGORY, STACK} from '../../lib/category.ts';
import {dtok, tok} from '../../lib/fmt.ts';
import {modelOf, palette, runs, short} from '../../lib/models.ts';
import {linear, ticks} from '../../lib/scale.ts';
import {useWidth} from '../../lib/width.ts';

const H = 280;
const M = {l: 56, r: 14, t: 12, b: 40};
/** The model lane sits between the plot and the turn labels. */
const LANE = {y: H - M.b + 9, h: 9};

interface Point {
  turn: number;
  ctx: number;
  base: number;
  bands: Partial<Record<Category, number>>;
  unattributed: number;
}

export interface ContextChartProps {
  session: Session;
  range: readonly [number, number];
  selected: number | null;
  onSelect: (turn: number) => void;
  onRange: (r: readonly [number, number] | null) => void;
}

export function ContextChart(p: ContextChartProps): JSX.Element {
  const [width, ref] = useWidth();
  const [hover, setHover] = createSignal<number | null>(null);
  const [drag, setDrag] = createSignal<readonly [number, number] | null>(null);
  const [hidden, setHidden] = createSignal<ReadonlySet<Category>>(new Set());

  const points = createMemo<Point[]>(() => {
    const [a, b] = p.range;
    const all = p.session.composition.filter((c) => c.turn >= a && c.turn <= b);
    // More turns than pixels: keep the largest context per pixel column.
    const cols = Math.max(50, Math.floor((width() - M.l - M.r) / 1.5));
    const step = Math.ceil(all.length / cols);
    const picked = step <= 1 ? all : all.filter((_, i) => i % step === 0 || all[i + 1]?.context === undefined);
    return picked.map((c) => {
      const bands: Partial<Record<Category, number>> = {};
      for (const band of c.bands) bands[band.cat] = band.tokens;
      return {turn: c.turn, ctx: c.context, base: c.base, bands, unattributed: Math.max(0, c.unattributed)};
    });
  });

  const x = createMemo(() => linear([p.range[0], Math.max(p.range[1], p.range[0] + 1)], [M.l, width() - M.r]));
  const yMax = createMemo(() => Math.max(1, ...points().map((q) => Math.max(q.ctx, q.base + Object.values(q.bands).reduce((s, v) => s + v, 0)))) * 1.06);
  const y = createMemo(() => linear([0, yMax()], [H - M.b, M.t]));

  const layers = createMemo(() => {
    const pts = points();
    const sx = x();
    const sy = y();
    const off = hidden();
    const cats: (Category | 'base' | 'unattributed')[] = ['base', ...STACK.filter((c) => !off.has(c)), 'unattributed'];
    const lower = pts.map(() => 0);
    return cats.map((cat) => {
      const top = pts.map((q, i) => {
        const v = cat === 'base' ? q.base : cat === 'unattributed' ? q.unattributed : (q.bands[cat] ?? 0);
        return (lower[i] ?? 0) + v;
      });
      const up = pts.map((q, i) => `${sx(q.turn).toFixed(1)},${sy(top[i] ?? 0).toFixed(1)}`);
      const down = pts.map((q, i) => `${sx(q.turn).toFixed(1)},${sy(lower[i] ?? 0).toFixed(1)}`).reverse();
      top.forEach((v, i) => {
        lower[i] = v;
      });
      const color = cat === 'base' ? 'var(--color-c-base)' : cat === 'unattributed' ? 'url(#hatch)' : CATEGORY[cat].color;
      return {cat, d: pts.length === 0 ? '' : `M${up.join('L')}L${down.join('L')}Z`, color};
    });
  });

  const line = createMemo(() => points().map((q) => `${x()(q.turn).toFixed(1)},${y()(q.ctx).toFixed(1)}`).join('L'));
  const resets = createMemo(() => p.session.turns.filter((t) => t.reset && t.idx >= p.range[0] && t.idx <= p.range[1]));
  const spikes = createMemo(() =>
    p.session.metrics.spikes
      .flatMap((i) => {
        const t = p.session.turns[i];
        return t !== undefined && t.idx >= p.range[0] && t.idx <= p.range[1] ? [t] : [];
      })
      .slice(0, 40)
  );
  const models = createMemo(() => palette(p.session));
  const lane = createMemo(() => runs(p.session, p.range[0], p.range[1]));
  const cold = createMemo(() => p.session.turns.filter((t) => t.cold && t.idx >= p.range[0] && t.idx <= p.range[1]));
  const yt = createMemo(() => ticks(0, yMax(), 4));
  const xt = createMemo(() => ticks(p.range[0], p.range[1], Math.max(2, Math.floor(width() / 120))).filter((v) => Number.isInteger(v)));

  const turnAt = (clientX: number, svg: SVGSVGElement): number => {
    const r = svg.getBoundingClientRect();
    const t = Math.round(x().invert(clientX - r.left));
    return Math.min(p.range[1], Math.max(p.range[0], t));
  };

  const modelAt = (i: number): string => {
    const t = p.session.turns[i];
    return t === undefined ? '' : short(modelOf(t));
  };

  const hovered = createMemo(() => {
    const h = hover();
    return h === null ? undefined : p.session.composition[h];
  });

  return (
    <div ref={ref} class="relative select-none">
      <svg
        class="chart block w-full"
        width={width()}
        height={H}
        role="img"
        aria-label="Context per turn by source"
        onPointerDown={(e) => {
          const t = turnAt(e.clientX, e.currentTarget);
          setDrag([t, t]);
          e.currentTarget.setPointerCapture(e.pointerId);
        }}
        onPointerMove={(e) => {
          const t = turnAt(e.clientX, e.currentTarget);
          setHover(t);
          const d = drag();
          if (d !== null) setDrag([d[0], t]);
        }}
        onPointerLeave={() => setHover(null)}
        onPointerUp={(e) => {
          const d = drag();
          setDrag(null);
          if (d === null) return;
          const [a, b] = [Math.min(...d), Math.max(...d)];
          if (b - a >= 3) p.onRange([a, b]);
          else p.onSelect(turnAt(e.clientX, e.currentTarget));
        }}
      >
        <defs>
          <pattern id="hatch" width="6" height="6" patternUnits="userSpaceOnUse" patternTransform="rotate(45)">
            <rect width="6" height="6" fill="var(--color-p2)" />
            <line x1="0" y1="0" x2="0" y2="6" stroke="var(--color-ink3)" stroke-width="1.2" />
          </pattern>
        </defs>
        <For each={yt()}>
          {(v) => (
            <g>
              <line x1={M.l} x2={width() - M.r} y1={y()(v)} y2={y()(v)} stroke="var(--color-ln)" />
              <text x={M.l - 6} y={y()(v) + 3.5} text-anchor="end">
                {tok(v)}
              </text>
            </g>
          )}
        </For>
        <For each={xt()}>
          {(v) => (
            <text x={x()(v)} y={H - 6} text-anchor="middle">
              {v}
            </text>
          )}
        </For>
        <text x={M.l - 6} y={LANE.y + LANE.h - 1} text-anchor="end" class="lbl">
          model
        </text>
        <For each={lane()}>
          {(r) => (
            <rect
              x={x()(r.from - 0.5)}
              width={Math.max(1, x()(r.to + 0.5) - x()(r.from - 0.5))}
              y={LANE.y}
              height={LANE.h}
              fill={models().get(r.model) ?? 'url(#hatch)'}
            >
              <title>
                {r.model === '' ? 'not in the router log' : short(r.model)}: turns {r.from}–{r.to}
              </title>
            </rect>
          )}
        </For>
        <For each={cold()}>
          {(t) => (
            <path d={`M${x()(t.idx).toFixed(1)},${String(LANE.y - 1)}l-3,-5h6z`} fill="var(--color-ink)">
              <title>Turn {t.idx}: cache cold, {tok(t.usage.input)} read fresh</title>
            </path>
          )}
        </For>
        <For each={layers()}>{(l) => <path d={l.d} fill={l.color} opacity={l.cat === 'unattributed' ? 0.55 : 0.88} />}</For>
        <path d={`M${line()}`} fill="none" stroke="var(--color-ink)" stroke-width="1.4" />
        <For each={resets()}>
          {(t) => (
            <g>
              <line x1={x()(t.idx)} x2={x()(t.idx)} y1={M.t} y2={H - M.b} stroke="var(--color-warn)" stroke-dasharray="3 3" />
              <text x={x()(t.idx) + 3} y={M.t + 9} class="lbl" fill="var(--color-warn)">
                reset
              </text>
            </g>
          )}
        </For>
        <For each={spikes()}>
          {(t) => (
            <path
              d={`M${x()(t.idx).toFixed(1)},${(y()(t.context) - 4).toFixed(1)}l-4,-7h8z`}
              fill="var(--color-warn)"
              class="cursor-pointer"
            >
              <title>
                Turn {t.idx}: {dtok(t.delta)}
              </title>
            </path>
          )}
        </For>
        <Show when={p.selected !== null}>
          <line x1={x()(p.selected ?? 0)} x2={x()(p.selected ?? 0)} y1={M.t} y2={H - M.b} stroke="var(--color-acc2)" stroke-width="1.5" />
        </Show>
        <Show when={hover() !== null && drag() === null}>
          <line x1={x()(hover() ?? 0)} x2={x()(hover() ?? 0)} y1={M.t} y2={H - M.b} stroke="var(--color-ink3)" stroke-dasharray="2 3" />
        </Show>
        <Show when={drag()}>
          {(d) => (
            <rect
              x={Math.min(x()(d()[0]), x()(d()[1]))}
              width={Math.abs(x()(d()[1]) - x()(d()[0]))}
              y={M.t}
              height={H - M.t - M.b}
              fill="var(--color-acc)"
              opacity="0.18"
            />
          )}
        </Show>
      </svg>
      <Show when={hovered()}>
        {(c) => (
          <div
            class="pointer-events-none absolute top-2 z-10 bg-p2 border border-ln rounded px-2.5 py-2 text-[12px] shadow-lg w-[230px]"
            style={{left: `${String(Math.min(width() - 240, Math.max(0, x()(c().turn) + 12)))}px`}}
          >
            <div class="font-mono text-ink">
              turn {c().turn} · {tok(c().context)}
            </div>
            <div class="font-mono text-ink3 truncate">
              {modelAt(c().turn)}
              {p.session.turns[c().turn]?.cold === true ? ' · cache cold' : ''}
            </div>
            <div class="font-mono text-ink3">base {tok(c().base)}</div>
            <For each={c().bands.slice(0, 6)}>
              {(b) => (
                <div class="flex items-center gap-1.5 font-mono text-ink2">
                  <i class="inline-block size-2 rounded-sm" style={{background: CATEGORY[b.cat].color}} />
                  <span class="truncate">{CATEGORY[b.cat].label}</span>
                  <span class="ml-auto">{tok(b.tokens)}</span>
                </div>
              )}
            </For>
            <Show when={c().unattributed !== 0}>
              <div class="font-mono text-ink3">unattributed {dtok(c().unattributed)}</div>
            </Show>
          </div>
        )}
      </Show>
      <div class="flex flex-wrap gap-x-3 gap-y-1 px-1 pt-2 text-[12px] text-ink2">
        <span class="inline-flex items-center gap-1.5">
          <i class="inline-block w-3 h-0.5 bg-ink" /> real context (usage)
        </span>
        <span class="inline-flex items-center gap-1.5">
          <i class="inline-block size-2.5 rounded-sm bg-c-base" /> base: system, tools, listing
        </span>
        <For each={STACK.filter((c) => p.session.composition.some((x) => x.bands.some((b) => b.cat === c)))}>
          {(c) => (
            <button
              type="button"
              class={`inline-flex items-center gap-1.5 ${hidden().has(c) ? 'opacity-40 line-through' : ''}`}
              title="Show or hide this band"
              onClick={() => {
                const next = new Set(hidden());
                if (next.has(c)) next.delete(c);
                else next.add(c);
                setHidden(next);
              }}
            >
              <i class="inline-block size-2.5 rounded-sm" style={{background: CATEGORY[c].color}} />
              {CATEGORY[c].label}
            </button>
          )}
        </For>
        <For each={[...models()]}>
          {([m, color]) => (
            <span class="inline-flex items-center gap-1.5" title={m}>
              <i class="inline-block w-3 h-1.5 rounded-sm" style={{background: color}} />
              {short(m)}
            </span>
          )}
        </For>
        <span class="inline-flex items-center gap-1.5">
          <svg width="10" height="8" aria-hidden="true">
            <path d="M5,8l-4,-7h8z" fill="var(--color-ink)" />
          </svg>
          cache cold
        </span>
        <span class="inline-flex items-center gap-1.5">
          <svg width="12" height="10" aria-hidden="true">
            <rect width="12" height="10" fill="url(#hatch)" />
          </svg>
          unattributed
        </span>
      </div>
    </div>
  );
}
