// Where time went: lanes for the model, tools, waiting on you and idle gaps
// over the selected turns, with totals and the slowest tools.
import {For, createMemo, type JSX} from 'solid-js';
import type {Lane, Session, Span} from '../../gen/types.ts';
import {KIND_COLOR, LANE} from '../../lib/category.ts';
import {dur, pct, tok} from '../../lib/fmt.ts';
import {nav} from '../../lib/route.ts';
import {linear, ticks} from '../../lib/scale.ts';
import {useWidth} from '../../lib/width.ts';
import {Card} from '../../ui/kit.tsx';

const LANES: readonly Lane[] = ['model', 'tool', 'user', 'idle'];
const ROW = 22;
const M = {l: 108, r: 12, t: 6, b: 20};

/** Total length of a lane's spans, overlaps counted once. */
function union(spans: readonly Span[]): number {
  const s = [...spans].sort((a, b) => a.start_ms - b.start_ms);
  let total = 0;
  let cur: [number, number] | null = null;
  for (const x of s) {
    if (cur !== null && x.start_ms <= cur[1]) cur[1] = Math.max(cur[1], x.end_ms);
    else {
      if (cur !== null) total += cur[1] - cur[0];
      cur = [x.start_ms, x.end_ms];
    }
  }
  return total + (cur === null ? 0 : cur[1] - cur[0]);
}

export function TimeLanes(p: {session: Session; range: readonly [number, number]}): JSX.Element {
  const [width, ref] = useWidth();
  const spans = createMemo(() => p.session.spans.filter((s) => s.turn !== null && s.turn >= p.range[0] && s.turn <= p.range[1]));
  const extent = createMemo<readonly [number, number]>(() => {
    const s = spans();
    if (s.length === 0) return [0, 1];
    return [Math.min(...s.map((x) => x.start_ms)), Math.max(...s.map((x) => x.end_ms))];
  });
  // Idle gaps squeeze the axis to nothing; cap their drawn width.
  const x = createMemo(() => linear(extent(), [M.l, width() - M.r]));
  const totals = createMemo(() => {
    const out: Partial<Record<Lane, number>> = {};
    for (const l of LANES) out[l] = union(spans().filter((s) => s.lane === l));
    return out;
  });
  const wall = createMemo(() => extent()[1] - extent()[0]);
  const kindOf = (s: Span): string => {
    const c = s.call === null ? undefined : p.session.calls.find((k) => k.id === s.call);
    return c === undefined ? LANE.tool.color : KIND_COLOR[c.kind];
  };
  const byTool = createMemo(() => {
    const m = new Map<string, {tool: string; ms: number; calls: number; errors: number; tokens: number}>();
    for (const c of p.session.calls) {
      if (c.turn < p.range[0] || c.turn > p.range[1]) continue;
      const e = m.get(c.tool) ?? {tool: c.tool, ms: 0, calls: 0, errors: 0, tokens: 0};
      e.ms += c.duration_ms ?? 0;
      e.calls += 1;
      e.errors += c.error ? 1 : 0;
      e.tokens += c.result_tokens;
      m.set(c.tool, e);
    }
    return [...m.values()].sort((a, b) => b.ms - a.ms).slice(0, 8);
  });
  const slowest = createMemo(() =>
    p.session.calls
      .filter((c) => c.turn >= p.range[0] && c.turn <= p.range[1] && c.duration_ms !== null)
      .sort((a, b) => (b.duration_ms ?? 0) - (a.duration_ms ?? 0))
      .slice(0, 6)
  );
  const H = M.t + ROW * LANES.length + M.b;
  return (
    <Card title="Where time went" aside={`${dur(wall())} wall clock`}>
      <div class="px-4 pb-2 flex flex-wrap gap-x-5 gap-y-1 text-[12.5px]">
        <For each={LANES}>
          {(l) => (
            <span class="inline-flex items-center gap-1.5 text-ink2">
              <i class="inline-block size-2.5 rounded-sm" style={{background: LANE[l].color}} />
              {LANE[l].label} <b class="font-mono font-medium text-ink">{dur(totals()[l] ?? 0)}</b>
              <span class="font-mono text-ink3">{pct(totals()[l] ?? 0, wall())}</span>
            </span>
          )}
        </For>
      </div>
      <div ref={ref} class="px-2">
        <svg class="chart block w-full" width={width()} height={H} role="img" aria-label="Time lanes">
          <For each={LANES}>
            {(l, i) => (
              <g>
                <text x={M.l - 8} y={M.t + i() * ROW + 15} text-anchor="end" class="lbl">
                  {LANE[l].label}
                </text>
                <line x1={M.l} x2={width() - M.r} y1={M.t + i() * ROW + ROW} y2={M.t + i() * ROW + ROW} stroke="var(--color-ln2)" />
              </g>
            )}
          </For>
          <For each={spans()}>
            {(s) => {
              const row = LANES.indexOf(s.lane);
              return (
                <rect
                  x={x()(s.start_ms)}
                  width={Math.max(1, x()(s.end_ms) - x()(s.start_ms))}
                  y={M.t + row * ROW + 4}
                  height={ROW - 8}
                  rx="1.5"
                  fill={s.lane === 'tool' ? kindOf(s) : LANE[s.lane].color}
                  class={s.call !== null ? 'cursor-pointer' : ''}
                  onClick={() => {
                    if (s.call !== null) nav({call: s.call, inj: ''});
                    else if (s.turn !== null) nav({turn: String(s.turn)});
                  }}
                >
                  <title>
                    {LANE[s.lane].label} {dur(s.end_ms - s.start_ms)}
                    {s.turn === null ? '' : ` · turn ${String(s.turn)}`}
                  </title>
                </rect>
              );
            }}
          </For>
          <For each={ticks(0, wall(), Math.max(2, Math.floor(width() / 140)))}>
            {(v) => (
              <text x={x()(extent()[0] + v)} y={H - 5} text-anchor="middle">
                {dur(v)}
              </text>
            )}
          </For>
        </svg>
      </div>
      <div class="grid grid-cols-2 gap-4 px-4 pb-4 pt-2 max-[1100px]:grid-cols-1">
        <div>
          <div class="text-[12px] text-ink3 mb-1">Time per tool</div>
          <table class="w-full text-[12.5px]">
            <tbody>
              <For each={byTool()}>
                {(t) => (
                  <tr class="border-t border-ln2">
                    <td class="py-1 text-ink2">{t.tool}</td>
                    <td class="py-1 font-mono text-right text-ink3">{t.calls}×</td>
                    <td class="py-1 font-mono text-right text-ink">{dur(t.ms)}</td>
                    <td class="py-1 font-mono text-right text-ink3">{tok(t.tokens)}</td>
                    <td class={`py-1 font-mono text-right ${t.errors > 0 ? 'text-warn' : 'text-ink3'}`}>{t.errors > 0 ? `${String(t.errors)} err` : ''}</td>
                  </tr>
                )}
              </For>
            </tbody>
          </table>
        </div>
        <div>
          <div class="text-[12px] text-ink3 mb-1">Slowest calls</div>
          <table class="w-full text-[12.5px]">
            <tbody>
              <For each={slowest()}>
                {(c) => (
                  <tr
                    class="border-t border-ln2 hover:bg-p2 cursor-pointer"
                    onClick={() => {
                      nav({call: c.id, inj: ''});
                    }}
                  >
                    <td class="py-1 text-ink2 whitespace-nowrap">{c.tool}</td>
                    <td class="py-1 px-2 font-mono text-[12px] text-ink3 max-w-0 truncate" title={c.target}>
                      {c.target}
                    </td>
                    <td class="py-1 font-mono text-right text-ink whitespace-nowrap">{dur(c.duration_ms ?? 0)}</td>
                  </tr>
                )}
              </For>
            </tbody>
          </table>
        </div>
      </div>
    </Card>
  );
}
