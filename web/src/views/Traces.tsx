// Traces: the session list on the left, the deep dive on the right.
import {For, Match, Show, Switch, createMemo, createResource, createSignal, type JSX} from 'solid-js';
import type {SessionSummary} from '../gen/types.ts';
import {source} from '../lib/api.ts';
import {baby} from '../lib/baby.ts';
import {dur, tok, when} from '../lib/fmt.ts';
import {nav, param} from '../lib/route.ts';
import {showcase} from '../lib/showcase.ts';
import {Failure, Head, Loading, errorOf} from '../ui/kit.tsx';
import {SessionView} from './trace/SessionView.tsx';

export function visible(s: SessionSummary, show: ReadonlySet<string>): boolean {
  return !baby() || (s.skills.length > 0 && s.skills.every((k) => show.has(k)));
}

export function taskOf(s: {task: string; id: string; project: string}): string {
  return baby() ? `Session ${s.id}` : s.task;
}

function Row(p: {s: SessionSummary; active: boolean}): JSX.Element {
  return (
    <button
      type="button"
      class={`block w-full text-left px-3.5 py-2.5 border-b border-ln2 ${p.active ? 'bg-accs' : 'hover:bg-p2'}`}
      onClick={() => {
        nav({s: p.s.id, turn: '', range: '', agent: ''});
      }}
    >
      <div class="text-[13px] text-ink leading-snug line-clamp-2">{taskOf(p.s)}</div>
      <div class="mt-1 flex flex-wrap gap-x-2.5 font-mono text-[11.5px] text-ink3">
        <span>{when(p.s.started)}</span>
        <span>{p.s.id}</span>
        <span title="model calls">{p.s.turns} turns</span>
        <span title="largest context" class={p.s.peak_context > 200_000 ? 'text-warn' : ''}>
          peak {tok(p.s.peak_context)}
        </span>
        <span title="model + tool time">{dur(p.s.active_ms)} active</span>
      </div>
      <Show when={p.s.skills.length > 0}>
        <div class="mt-1 font-mono text-[11.5px] text-c-skills truncate">{p.s.skills.join(' · ')}</div>
      </Show>
    </button>
  );
}

export function Traces(): JSX.Element {
  const [list] = createResource(() => source.sessions());
  const [q, setQ] = createSignal('');
  const shown = createMemo(() => {
    const show = showcase();
    const needle = q().trim().toLowerCase();
    return (list() ?? []).filter(
      (s) =>
        visible(s, show) &&
        (needle === '' ||
          `${baby() ? '' : s.task} ${s.id} ${s.project} ${s.skills.join(' ')}`.toLowerCase().includes(needle))
    );
  });
  return (
    <div class="grid grid-cols-[270px_minmax(0,1fr)] h-full max-[900px]:grid-cols-1">
      <aside class={`border-r border-ln bg-p1 flex flex-col min-h-0 ${param('s') === '' ? '' : 'max-[900px]:hidden'}`}>
        <div class="px-3.5 pt-3 pb-2.5 border-b border-ln">
          <div class="flex items-baseline justify-between mb-2">
            <b class="text-[13px] font-semibold text-ink">Sessions</b>
            <span class="font-mono text-xs text-ink3">
              {shown().length}/{list()?.length ?? 0}
            </span>
          </div>
          <input
            type="search"
            placeholder="Filter sessions, skills, projects"
            aria-label="Filter sessions"
            class="w-full bg-p2 border border-ln rounded-md px-2.5 py-2 text-[13.5px] text-ink placeholder:text-ink3 focus:border-acc outline-none"
            value={q()}
            onInput={(e) => setQ(e.currentTarget.value)}
          />
        </div>
        <div class="overflow-y-auto min-h-0">
          <Switch>
            <Match when={list.error !== undefined}>
              <Failure error={errorOf(list)} />
            </Match>
            <Match when={list.loading}>
              <Loading what="sessions" />
            </Match>
            <Match when={true}>
              <For each={shown()}>{(s) => <Row s={s} active={s.id === param('s')} />}</For>
            </Match>
          </Switch>
        </div>
      </aside>
      <section class={`overflow-y-auto min-h-0 ${param('s') === '' ? 'max-[900px]:hidden' : ''}`}>
        <Show
          when={param('s') !== ''}
          fallback={
            <div class="px-7 pt-[22px] max-[600px]:px-4">
              <Head crumb="deep dive" title="Why the context grew, and where the time went">
                Pick a session. Every turn's context is split by what put it there (skills, file reads, tool output, injected text), each jump of 2k
                tokens or more gets its cause, including router model switches that re-count the context, and time is split into model, tools and
                waiting on you.
              </Head>
            </div>
          }
        >
          <SessionView id={param('s')} agent={param('agent')} />
        </Show>
      </section>
    </div>
  );
}
