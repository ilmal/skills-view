// Patterns across sessions: outliers and per-skill discovery.
import {For, Show, createMemo, createResource, type JSX} from 'solid-js';
import {source} from '../lib/api.ts';
import {dur, median, tok} from '../lib/fmt.ts';
import {nav} from '../lib/route.ts';
import {showcase} from '../lib/showcase.ts';
import {Card, Loading} from '../ui/kit.tsx';
import {taskOf, visible} from './Traces.tsx';

export function Patterns(): JSX.Element {
  const [list] = createResource(() => source.sessions());
  const shown = createMemo(() => (list() ?? []).filter((s) => visible(s, showcase())));
  const perTurn = createMemo(() => median(shown().map((s) => s.peak_context)));
  const outliers = createMemo(() => [...shown()].sort((a, b) => b.peak_context - a.peak_context).slice(0, 10));
  return (
    <div class="p-5 grid gap-4 overflow-y-auto h-full content-start">
      <Show when={!list.loading} fallback={<Loading what="sessions" />}>
        <Card title="Largest sessions" aside={`median peak ${tok(perTurn())}`}>
          <table class="w-full text-[12.5px] mb-2">
            <tbody>
              <For each={outliers()}>
                {(s) => (
                  <tr
                    class="border-t border-ln2 hover:bg-p2 cursor-pointer"
                    onClick={() => {
                      nav({view: '', s: s.id});
                    }}
                  >
                    <td class="pl-4 py-1.5 font-mono text-ink3">{s.id}</td>
                    <td class="py-1.5 max-w-0 truncate text-ink2">{taskOf(s)}</td>
                    <td class="py-1.5 px-2 font-mono text-right text-warn">{tok(s.peak_context)}</td>
                    <td class="py-1.5 pr-4 font-mono text-right text-ink3">{dur(s.active_ms)}</td>
                  </tr>
                )}
              </For>
            </tbody>
          </table>
        </Card>
      </Show>
    </div>
  );
}
