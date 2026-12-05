// How the session reached skills: how long it looked around before the first
// skill, and every skill it touched, on the turn axis.
import {For, Show, createMemo, type JSX} from 'solid-js';
import type {Session} from '../../gen/types.ts';
import {dur, tok} from '../../lib/fmt.ts';
import {nav} from '../../lib/route.ts';
import {linear} from '../../lib/scale.ts';
import {useWidth} from '../../lib/width.ts';
import {Card} from '../../ui/kit.tsx';

const ROW = 20;
const M = {l: 170, r: 12};

export function Discovery(p: {session: Session}): JSX.Element {
  const [width, ref] = useWidth();
  const d = createMemo(() => p.session.metrics.discovery);
  const last = createMemo(() => Math.max(1, p.session.turns.length - 1));
  const x = createMemo(() => linear([0, last()], [M.l, width() - M.r]));
  const looks = createMemo(() => {
    const first = d().turns_before_first_skill ?? last();
    return p.session.calls.filter((c) => c.turn <= first && (c.kind === 'search' || c.kind === 'shell'));
  });
  return (
    <Card
      title="Skill discovery"
      aside={
        <Show when={d().turns_before_first_skill !== null} fallback="no skill was touched">
          first skill at turn {d().turns_before_first_skill}
        </Show>
      }
    >
      <div class="px-4 pb-3 grid grid-cols-[repeat(auto-fit,minmax(150px,1fr))] gap-3">
        <div>
          <div class="font-mono text-[20px] text-ink">{d().turns_before_first_skill ?? '—'}</div>
          <div class="text-[12px] text-ink3">turns before the first skill</div>
        </div>
        <div>
          <div class="font-mono text-[20px] text-ink">{d().calls_before_first_skill}</div>
          <div class="text-[12px] text-ink3">tool calls before it</div>
        </div>
        <div>
          <div class={`font-mono text-[20px] ${d().searches_before_first_skill > 3 ? 'text-warn' : 'text-ink'}`}>{d().searches_before_first_skill}</div>
          <div class="text-[12px] text-ink3">of them searches or shell</div>
        </div>
        <div>
          <div class="font-mono text-[20px] text-ink">{d().ms_before_first_skill === null ? '—' : dur(d().ms_before_first_skill ?? 0)}</div>
          <div class="text-[12px] text-ink3">from first prompt</div>
        </div>
      </div>
      <Show when={d().touched.length > 0}>
        <div ref={ref} class="px-2 pb-3">
          <svg class="chart block w-full" width={width()} height={ROW * (d().touched.length + 1) + 8} role="img" aria-label="Skills touched per turn">
            <text x={M.l - 8} y={14} text-anchor="end" class="lbl">
              looking around
            </text>
            <For each={looks()}>{(c) => <rect x={x()(c.turn) - 1} y={5} width={2} height={11} fill="var(--color-c-search)" opacity="0.8" />}</For>
            <For each={d().touched}>
              {(t, i) => {
                const touches = createMemo(() => p.session.calls.filter((c) => c.skill === t.skill));
                const yy = (): number => ROW * (i() + 1) + 4;
                return (
                  <g>
                    <text x={M.l - 8} y={yy() + 10} text-anchor="end" class="lbl">
                      {t.skill}
                    </text>
                    <line x1={M.l} x2={width() - M.r} y1={yy() + 6} y2={yy() + 6} stroke="var(--color-ln2)" />
                    <For each={touches()}>
                      {(c) => (
                        <circle
                          cx={x()(c.turn)}
                          cy={yy() + 6}
                          r={c.kind === 'skill' ? 5 : 3.5}
                          fill={c.kind === 'skill' ? 'var(--color-c-skills)' : 'var(--color-bg)'}
                          stroke="var(--color-c-skills)"
                          stroke-width="1.5"
                          class="cursor-pointer"
                          onClick={() => {
                            nav({call: c.id, inj: '', turn: String(c.turn)});
                          }}
                        >
                          <title>
                            turn {c.turn}: {c.tool} {c.target} ({tok(c.result_tokens)})
                          </title>
                        </circle>
                      )}
                    </For>
                  </g>
                );
              }}
            </For>
          </svg>
        </div>
        <table class="w-full text-[12.5px] mb-3">
          <thead class="text-[12px] text-ink3">
            <tr>
              <th class="pl-4 text-left font-normal">skill</th>
              <th class="text-right font-normal">first turn</th>
              <th class="text-left font-normal pl-3">how</th>
              <th class="text-left font-normal">files read</th>
              <th class="pr-4 text-right font-normal">tokens</th>
            </tr>
          </thead>
          <tbody>
            <For each={d().touched}>
              {(t) => (
                <tr class="border-t border-ln2">
                  <td class="pl-4 py-1 font-mono text-c-skills">{t.skill}</td>
                  <td class="py-1 font-mono text-right text-ink2">{t.first_turn}</td>
                  <td class="py-1 pl-3 text-ink2">{t.invoked ? 'Skill tool' : 'read directly'}</td>
                  <td class="py-1 font-mono text-[12px] text-ink3 max-w-0 truncate" title={t.files.join(', ')}>
                    {t.files.join(', ')}
                  </td>
                  <td class="py-1 pr-4 font-mono text-right text-ink">{tok(t.tokens)}</td>
                </tr>
              )}
            </For>
          </tbody>
        </table>
      </Show>
    </Card>
  );
}
