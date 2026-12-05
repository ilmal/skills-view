// One session, deep: context composition, the turn inspector, the biggest
// spikes, time lanes, knowledge ledger, skill discovery and subagents. The
// chart's range and the selected turn live in the URL.
import {For, Match, Show, Switch, createMemo, createResource, type JSX} from 'solid-js';
import type {Inflow, Session} from '../../gen/types.ts';
import {source} from '../../lib/api.ts';
import {baby} from '../../lib/baby.ts';
import {KIND_COLOR} from '../../lib/category.ts';
import {short, whyText} from '../../lib/models.ts';
import {dtok, dur, tok, when} from '../../lib/fmt.ts';
import {nav, param} from '../../lib/route.ts';
import {Card, Failure, Fig, Loading, errorOf} from '../../ui/kit.tsx';
import {FindingCard} from '../Findings.tsx';
import {ContextChart} from './ContextChart.tsx';
import {Discovery} from './Discovery.tsx';
import {Drawer} from './Drawer.tsx';
import {Knowledge} from './Knowledge.tsx';
import {TimeLanes} from './TimeLanes.tsx';
import {TurnInspector} from './TurnInspector.tsx';

function parseRange(s: Session): readonly [number, number] {
  const last = Math.max(0, s.turns.length - 1);
  const m = /^(\d+)-(\d+)$/.exec(param('range'));
  if (m === null) return [0, last];
  const a = Math.min(last, Number(m[1]));
  const b = Math.min(last, Number(m[2]));
  return a < b ? [a, b] : [0, last];
}

function topCause(s: Session, f: Inflow | undefined): string {
  if (f === undefined) return 'nothing estimated';
  if (f.source === 'call') {
    const c = s.calls.find((x) => x.id === f.id);
    return c === undefined ? 'a tool result' : `${c.tool} ${c.target}`;
  }
  if (f.source === 'output') return `model output of turn ${String(f.turn)}`;
  const i = s.injections[f.idx];
  return i === undefined ? 'injected text' : i.kind === 'prompt' && baby() ? 'your prompt' : `${i.kind}: ${i.label}`;
}

function Spikes(p: {session: Session; range: readonly [number, number]; selected: number | null}): JSX.Element {
  const list = createMemo(() =>
    p.session.metrics.spikes
      .flatMap((i) => {
        const t = p.session.turns[i];
        return t !== undefined && t.idx >= p.range[0] && t.idx <= p.range[1] ? [t] : [];
      })
      .slice(0, 12)
  );
  return (
    <Card title="Biggest context jumps" aside={`${String(p.session.metrics.spikes.length)} turns rose ≥2k`}>
      <Show when={list().length > 0} fallback={<p class="px-4 pb-4 text-[12.5px] text-ink3">No jumps of 2k tokens or more in this range.</p>}>
        <table class="w-full table-fixed text-[12.5px] mb-2">
          <colgroup>
            <col class="w-[64px]" />
            <col class="w-[76px]" />
            <col />
            <col class="w-[150px]" />
          </colgroup>
          <tbody>
            <For each={list()}>
              {(t) => {
                const f = t.inflow[0];
                const c = f?.source === 'call' ? p.session.calls.find((x) => x.id === f.id) : undefined;
                const why = whyText(t.why);
                return (
                  <tr
                    class={`border-t border-ln2 cursor-pointer ${p.selected === t.idx ? 'bg-accs' : 'hover:bg-p2'}`}
                    onClick={() => {
                      nav({turn: String(t.idx)});
                    }}
                  >
                    <td class="pl-4 py-1.5 font-mono text-ink3">#{t.idx}</td>
                    <td class="py-1.5 font-mono text-warn text-right">{dtok(t.delta)}</td>
                    <td class="py-1.5 pl-3 truncate text-ink2" title={why ?? topCause(p.session, f)}>
                      <Show when={why === null} fallback={<span class="text-k-gotcha">{why}</span>}>
                        <Show when={c}>{(k) => <i class="inline-block size-2 rounded-sm mr-1.5" style={{background: KIND_COLOR[k().kind]}} />}</Show>
                        {topCause(p.session, f)}
                      </Show>
                    </td>
                    <td class={`py-1.5 pr-4 font-mono text-right whitespace-nowrap ${why === null && Math.abs(t.unattributed) > t.delta / 2 ? 'text-k-gotcha' : 'text-ink3'}`} title="Estimated tokens of the largest item, or the model the call went to">
                      {t.why?.kind === 'switch' ? short(t.why.to) : Math.abs(t.unattributed) > t.delta / 2 ? 'mostly unexplained' : `${tok(f?.tokens ?? 0)} est.`}
                    </td>
                  </tr>
                );
              }}
            </For>
          </tbody>
        </table>
      </Show>
    </Card>
  );
}

function Subagents(p: {session: Session}): JSX.Element {
  return (
    <Show when={p.session.subagents.length > 0}>
      <Card title="Subagents" aside={`${String(p.session.subagents.length)} started`}>
        <div class="px-4 pb-4 grid gap-1.5">
          <For each={p.session.subagents}>
            {(a) => {
              const c = a.call === null ? undefined : p.session.calls.find((x) => x.id === a.call);
              return (
                <button
                  type="button"
                  class="flex items-center gap-3 text-left px-3 py-2 rounded border border-ln hover:bg-p2"
                  onClick={() => {
                    nav({agent: a.agent, turn: '', range: '', call: '', inj: ''});
                  }}
                >
                  <i class="inline-block size-2.5 rounded-sm bg-c-agent" />
                  <span class="text-[13px] text-ink truncate">{a.description || a.agent_type}</span>
                  <span class="ml-auto font-mono text-[12px] text-ink3 whitespace-nowrap">
                    {a.agent_type}
                    {c === undefined ? '' : ` · turn ${String(c.turn)} · ${dur(c.duration_ms ?? 0)} · returned ${tok(c.result_tokens)}`}
                  </span>
                </button>
              );
            }}
          </For>
        </div>
      </Card>
    </Show>
  );
}

function SessionFindings(p: {session: Session}): JSX.Element {
  const [list] = createResource(
    () => p.session.id,
    (id) => source.findings(id)
  );
  return (
    <Show when={(list() ?? []).length > 0}>
      <Card title="Findings on this session" aside={`${String(list()?.length ?? 0)} from agents`}>
        <For each={list()}>{(f) => <FindingCard f={f} compact />}</For>
      </Card>
    </Show>
  );
}

function Body(p: {session: Session; agent: string}): JSX.Element {
  const range = createMemo(() => parseRange(p.session));
  const selected = createMemo<number | null>(() => {
    const t = Number(param('turn'));
    if (param('turn') !== '' && Number.isInteger(t) && t >= 0 && t < p.session.turns.length) return t;
    return p.session.metrics.spikes[0] ?? null;
  });
  const m = createMemo(() => p.session.metrics);
  return (
    <div class="px-7 pt-[22px] pb-7 grid gap-4 max-[600px]:px-4 max-[600px]:pt-4">
      <header>
        <button
          type="button"
          class="hidden max-[900px]:block mb-2 font-mono text-[12.5px] text-acc2 hover:underline"
          onClick={() => {
            nav({s: '', agent: '', turn: '', range: ''});
          }}
        >
          ← all sessions
        </button>
        <div class="font-mono text-[12.5px] text-ink3 mb-2">
          <Show when={p.agent !== ''}>
            <button
              type="button"
              class="text-acc2 hover:underline mr-2"
              onClick={() => {
                nav({agent: '', turn: '', range: ''});
              }}
            >
              ← main session
            </button>
            subagent {p.agent} ·{' '}
          </Show>
          {p.session.id}{baby() || p.session.project === '' ? '' : ` · ${p.session.project}`} · {when(p.session.started)} → {when(p.session.ended)} · {p.session.models.join(', ')}
        </div>
        <h1 class="font-semibold text-[clamp(22px,2.4vw,30px)] leading-[1.15] tracking-[-0.02em] m-0 max-w-[48ch] [text-wrap:balance] text-ink">
          {baby() ? `Session ${p.session.id}` : p.session.task}
        </h1>
        <div class="mt-3.5 flex flex-wrap gap-x-[22px] gap-y-3">
          <Fig label="peak context" value={tok(m().peak_context)} tone={m().peak_context > 200_000 ? 'warn' : 'plain'} />
          <Fig label="first turn" value={tok(m().first_context)} hint="System prompt, tools, skill listing, CLAUDE.md and the first prompt" />
          <Fig label="model calls" value={String(p.session.turns.length)} />
          <Fig label="tool calls" value={String(p.session.calls.length)} />
          <Fig label="active (model + tools)" value={dur(m().time.model_ms + m().time.tool_ms)} />
          <Fig label="wall clock" value={dur(m().time.wall_ms)} />
          <Fig label="jumps ≥2k" value={String(m().spikes.length)} tone={m().spikes.length > 0 ? 'acc' : 'plain'} />
          <Fig label="resets" value={String(m().resets)} />
          <Fig label="tool output read" value={tok(m().result_tokens)} />
        </div>
      </header>
      <Card
        title="Context per turn, by source"
        aside={
          <span>
            turns {range()[0]}–{range()[1]} · drag to zoom
            <Show when={param('range') !== ''}>
              {' · '}
              <button
                type="button"
                class="text-acc2 hover:underline"
                onClick={() => {
                  nav({range: ''});
                }}
              >
                show all
              </button>
            </Show>
          </span>
        }
      >
        <div class="px-3 pb-3">
          <ContextChart
            session={p.session}
            range={range()}
            selected={selected()}
            onSelect={(t) => {
              nav({turn: String(t)}, {replace: true});
            }}
            onRange={(r) => {
              nav({range: r === null ? '' : `${String(r[0])}-${String(r[1])}`});
            }}
          />
        </div>
      </Card>
      <div class="grid grid-cols-[minmax(0,1.4fr)_minmax(0,1fr)] gap-4 items-start max-[1200px]:grid-cols-1">
        <Show when={selected() !== null}>
          <TurnInspector session={p.session} turn={selected() ?? 0} />
        </Show>
        <Spikes session={p.session} range={range()} selected={selected()} />
      </div>
      <Show when={p.agent === ''}>
        <SessionFindings session={p.session} />
      </Show>
      <TimeLanes session={p.session} range={range()} />
      <div class="grid grid-cols-2 gap-4 items-start max-[1200px]:grid-cols-1">
        <Knowledge session={p.session} range={range()} />
        <div class="grid gap-4">
          <Discovery session={p.session} />
          <Subagents session={p.session} />
        </div>
      </div>
      <Drawer session={p.session} agent={p.agent} />
    </div>
  );
}

export function SessionView(p: {id: string; agent: string}): JSX.Element {
  const [s] = createResource(
    () => ({id: p.id, agent: p.agent}),
    (k) => source.session(k.id, k.agent)
  );
  return (
    <Switch>
      <Match when={s.error !== undefined}>
        <Failure error={errorOf(s)} />
      </Match>
      <Match when={s.loading && s() === undefined}>
        <Loading what="session" />
      </Match>
      <Match when={s()}>{(session) => <Body session={session()} agent={p.agent} />}</Match>
    </Switch>
  );
}
