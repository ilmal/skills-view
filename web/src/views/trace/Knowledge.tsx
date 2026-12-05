// The knowledge ledger: every call that gathered something (files, searches,
// commands, web, MCP, skills, subagents), where it came from and its cost.
import {For, Show, createMemo, createSignal, type JSX} from 'solid-js';
import type {Origin, Session} from '../../gen/types.ts';
import {ORIGIN} from '../../lib/category.ts';
import {dur, pct, tok} from '../../lib/fmt.ts';
import {nav} from '../../lib/route.ts';
import {Card} from '../../ui/kit.tsx';

type Sort = 'turn' | 'tokens' | 'time';

export function Knowledge(p: {session: Session; range: readonly [number, number]}): JSX.Element {
  const [origin, setOrigin] = createSignal<Origin | null>(null);
  const [sort, setSort] = createSignal<Sort>('tokens');
  const calls = createMemo(() => p.session.calls.filter((c) => c.knowledge !== null && c.turn >= p.range[0] && c.turn <= p.range[1]));
  const byOrigin = createMemo(() => {
    const m = new Map<Origin, {n: number; tokens: number}>();
    for (const c of calls()) {
      if (c.knowledge === null) continue;
      const e = m.get(c.knowledge.origin) ?? {n: 0, tokens: 0};
      e.n += 1;
      e.tokens += c.result_tokens;
      m.set(c.knowledge.origin, e);
    }
    return [...m.entries()].sort((a, b) => b[1].tokens - a[1].tokens);
  });
  const total = createMemo(() => calls().reduce((s, c) => s + c.result_tokens, 0));
  const rows = createMemo(() => {
    const o = origin();
    const list = calls().filter((c) => o === null || c.knowledge?.origin === o);
    const key = sort();
    return [...list].sort((a, b) =>
      key === 'turn' ? a.turn - b.turn : key === 'time' ? (b.duration_ms ?? 0) - (a.duration_ms ?? 0) : b.result_tokens - a.result_tokens
    );
  });
  const head = (k: Sort, label: string): JSX.Element => (
    <button type="button" class={sort() === k ? 'text-ink' : 'text-ink3 hover:text-ink2'} onClick={() => setSort(k)}>
      {label}
      {sort() === k ? ' ↓' : ''}
    </button>
  );
  return (
    <Card title="Knowledge gathered" aside={`${String(calls().length)} calls · ${tok(total())} tokens in`}>
      <div class="px-4 pb-2 flex flex-wrap gap-1.5">
        <button
          type="button"
          class={`px-2 py-0.5 rounded border text-[12px] ${origin() === null ? 'border-acc text-ink' : 'border-ln text-ink3'}`}
          onClick={() => setOrigin(null)}
        >
          All
        </button>
        <For each={byOrigin()}>
          {([o, e]) => (
            <button
              type="button"
              class={`inline-flex items-center gap-1.5 px-2 py-0.5 rounded border text-[12px] ${origin() === o ? 'border-acc text-ink' : 'border-ln text-ink2'}`}
              onClick={() => setOrigin(origin() === o ? null : o)}
            >
              <i class="inline-block size-2 rounded-sm" style={{background: ORIGIN[o].color}} />
              {ORIGIN[o].label}
              <span class="font-mono text-ink3">
                {e.n} · {tok(e.tokens)} · {pct(e.tokens, total())}
              </span>
            </button>
          )}
        </For>
      </div>
      <div class="max-h-[420px] overflow-y-auto">
        <table class="w-full text-[12.5px] border-collapse">
          <thead class="sticky top-0 bg-p1 text-[12px]">
            <tr>
              <th class="pl-4 py-1.5 text-left font-normal w-[56px]">{head('turn', 'turn')}</th>
              <th class="py-1.5 text-left font-normal text-ink3 w-[120px]">origin</th>
              <th class="py-1.5 text-left font-normal text-ink3">source</th>
              <th class="py-1.5 px-2 text-right font-normal w-[70px]">{head('time', 'time')}</th>
              <th class="py-1.5 pr-4 text-right font-normal w-[80px]">{head('tokens', 'tokens')}</th>
            </tr>
          </thead>
          <tbody>
            <For each={rows()}>
              {(c) => (
                <tr
                  class="border-t border-ln2 hover:bg-p2 cursor-pointer"
                  onClick={() => {
                    nav({call: c.id, inj: '', turn: String(c.turn)});
                  }}
                >
                  <td class="pl-4 py-1 font-mono text-ink3">{c.turn}</td>
                  <td class="py-1 whitespace-nowrap">
                    <Show when={c.knowledge}>
                      {(k) => (
                        <span class="inline-flex items-center gap-1.5 text-ink2">
                          <i class="inline-block size-2 rounded-sm" style={{background: ORIGIN[k().origin].color}} />
                          {c.tool}
                        </span>
                      )}
                    </Show>
                  </td>
                  <td class="py-1 font-mono text-[12px] text-ink2 max-w-0 truncate" title={c.knowledge?.source ?? ''}>
                    {c.knowledge?.source}
                    <Show when={c.error}>
                      <span class="ml-2 text-warn">error</span>
                    </Show>
                  </td>
                  <td class="py-1 px-2 font-mono text-right text-ink3 whitespace-nowrap">{c.duration_ms === null ? '' : dur(c.duration_ms)}</td>
                  <td class={`py-1 pr-4 font-mono text-right whitespace-nowrap ${c.result_tokens > 5000 ? 'text-warn' : 'text-ink'}`}>{tok(c.result_tokens)}</td>
                </tr>
              )}
            </For>
          </tbody>
        </table>
      </div>
    </Card>
  );
}
