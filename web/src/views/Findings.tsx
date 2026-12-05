// What the analysis agents found, and the runs that found it. Read-only:
// findings are written by agents through skills-view-mcp, and judged by you.
import {For, Match, Show, Switch, createMemo, createResource, createSignal, untrack, type JSX} from 'solid-js';
import type {Finding, FindingStatus, Run, Severity} from '../gen/types.ts';
import {source} from '../lib/api.ts';
import {baby} from '../lib/baby.ts';
import {when} from '../lib/fmt.ts';
import {short} from '../lib/models.ts';
import {nav} from '../lib/route.ts';
import {Card, Chip, Empty, Failure, Fig, Head, Loading, Seg, errorOf} from '../ui/kit.tsx';

const SEVERITY: Record<Severity, string> = {
  high: 'var(--color-warn)',
  medium: 'var(--color-k-gotcha)',
  low: 'var(--color-ink3)'
};

const STATUS: Record<FindingStatus, string> = {
  open: 'var(--color-acc2)',
  accepted: 'var(--color-c-output)',
  rejected: 'var(--color-ink3)',
  duplicate: 'var(--color-ink3)',
  fixed: 'var(--color-c-read)'
};

/** One finding: claim, reasoning, fix, evidence and provenance. */
export function FindingCard(p: {f: Finding; compact?: boolean}): JSX.Element {
  // Starts folded when compact; the reader toggles it from there.
  const [open, setOpen] = createSignal(untrack(() => p.compact) !== true);
  const b = (): Finding['body'] => p.f.body;
  return (
    <article class="border-t border-ln2 px-4 py-3">
      <button
        type="button"
        class="w-full text-left"
        onClick={() => {
          setOpen(!open());
        }}
      >
        <div class="flex flex-wrap items-center gap-2 text-[12px] font-mono">
          <span style={{color: SEVERITY[b().severity]}}>{b().severity}</span>
          <span class="text-ink3">{b().type}</span>
          <span style={{color: STATUS[b().status]}}>{b().status}</span>
          <span class="text-ink3">{p.f.meta.id}</span>
          <span class="text-ink3 ml-auto">
            {p.f.evidence.length} evidence · {new Set(p.f.evidence.map((e) => e.trace)).size} sessions
          </span>
        </div>
        <div class="mt-1 text-[14px] text-ink leading-snug">{b().claim}</div>
      </button>
      <Show when={open()}>
        <Show when={b().skills.length > 0}>
          <div class="mt-2 flex flex-wrap gap-1.5">
            <For each={b().skills}>{(s) => <Chip color="var(--color-c-skills)">{s}</Chip>}</For>
          </div>
        </Show>
        <p class="mt-2 text-[13px] text-ink2 whitespace-pre-wrap max-w-[80ch]">{b().why}</p>
        <div class="mt-2 border-l-[3px] border-c-output bg-p2 px-3 py-2 text-[13px] text-ink2 max-w-[80ch]">
          <b class="text-ink">Proposed fix</b> <span class="font-mono text-[11.5px] text-ink3">{b().proposed_fix.kind}</span>
          <div class="whitespace-pre-wrap">{b().proposed_fix.text}</div>
        </div>
        <table class="mt-2 w-full table-fixed text-[12.5px]">
          <colgroup>
            <col class="w-[86px]" />
            <col class="w-[120px]" />
            <col />
          </colgroup>
          <tbody>
            <For each={p.f.evidence}>
              {(e) => (
                <tr class="border-t border-ln2 align-top">
                  <td class="py-1 font-mono">
                    <button
                      type="button"
                      class="text-acc2 hover:underline"
                      onClick={() => {
                        nav({view: '', s: e.trace, turn: String(e.steps[0] ?? ''), agent: '', range: ''});
                      }}
                    >
                      {e.trace}
                    </button>
                  </td>
                  <td class="py-1 font-mono text-ink3 truncate" title={e.steps.join(', ')}>
                    turns {e.steps.slice(0, 6).join(', ')}
                    {e.steps.length > 6 ? '…' : ''}
                  </td>
                  <td class="py-1 text-ink2">
                    <span class="font-mono text-ink">{e.metric}</span> · {e.note}
                    <span class="text-ink3 font-mono text-[11.5px]"> · {e.by}</span>
                  </td>
                </tr>
              )}
            </For>
          </tbody>
        </table>
        <div class="mt-2 font-mono text-[11.5px] text-ink3">
          created {when(p.f.meta.created.at)} by {p.f.meta.created.by} in {p.f.meta.created.run}
          {p.f.meta.created.skills_commit === null ? '' : ` at ${p.f.meta.created.skills_commit.slice(0, 8)}`}
          {p.f.meta.history.length > 0 ? ` · ${String(p.f.meta.history.length)} changes` : ''}
        </div>
      </Show>
    </article>
  );
}

function RunRow(p: {r: Run}): JSX.Element {
  const [open, setOpen] = createSignal(false);
  return (
    <div class="border-t border-ln2 px-4 py-2">
      <button
        type="button"
        class="w-full text-left"
        onClick={() => {
          setOpen(!open());
        }}
      >
        <div class="flex items-center gap-2 text-[12.5px]">
          <b class="text-ink">{p.r.agent}</b>
          <span class={`font-mono text-[11.5px] ${p.r.state === 'open' ? 'text-k-gotcha' : 'text-ink3'}`}>{p.r.state}</span>
          <span class="font-mono text-[11.5px] text-ink3">{p.r.writes.length} writes</span>
          <span class="ml-auto font-mono text-[11.5px] text-ink3">{when(p.r.opened)}</span>
        </div>
        <div class="font-mono text-[11.5px] text-ink3 truncate">
          {p.r.subject.join(', ')} · {p.r.routed.length > 0 ? p.r.routed.map(short).join(', ') : (p.r.model ?? 'model not recorded')}
          {p.r.commit === null ? '' : ` · ${p.r.commit.slice(0, 8)}`}
        </div>
      </button>
      <Show when={open()}>
        <Show when={p.r.summary}>{(s) => <p class="mt-1.5 text-[12.5px] text-ink2 whitespace-pre-wrap">{s()}</p>}</Show>
        <For each={p.r.notes}>{(n) => <div class="mt-1 text-[12px] text-ink3">· {n.text}</div>}</For>
      </Show>
    </div>
  );
}

export function FindingsView(): JSX.Element {
  const [list] = createResource(() => source.findings(''));
  const [runs] = createResource(() => source.runs());
  const [status, setStatus] = createSignal<'open' | 'accepted' | 'all'>('open');
  const rank: Record<Severity, number> = {high: 0, medium: 1, low: 2};
  const shown = createMemo(() =>
    (list() ?? [])
      .filter((f) => status() === 'all' || f.body.status === status())
      .sort((x, y) => rank[x.body.severity] - rank[y.body.severity] || y.evidence.length - x.evidence.length)
  );
  return (
    <div class="h-full overflow-y-auto px-7 pt-[22px] pb-7 max-[600px]:px-4 max-[600px]:pt-4 grid grid-cols-[minmax(0,1.6fr)_minmax(0,1fr)] gap-4 items-start content-start max-[1100px]:grid-cols-1">
      <div class="col-span-full">
        <Head
          crumb="analysis"
          title="What the analysis agents found"
          figs={
            <>
              <Fig label="open findings" value={String((list() ?? []).filter((f) => f.body.status === 'open').length)} tone="acc" />
              <Fig label="high severity" value={String((list() ?? []).filter((f) => f.body.severity === 'high').length)} tone="warn" />
              <Fig label="agent runs" value={String(runs()?.length ?? 0)} />
            </>
          }
        >
          Read-only agents read the traces and the skills, and write evidenced claims here. Each claim links to the turns it rests on; you accept or reject it.
        </Head>
      </div>
      <Card
        title="Findings"
        aside={
          <Seg
            value={status()}
            options={[
              {value: 'open', label: 'open'},
              {value: 'accepted', label: 'accepted'},
              {value: 'all', label: 'all'}
            ]}
            onChange={setStatus}
            label="Status"
          />
        }
      >
        <Switch>
          <Match when={list.error !== undefined}>
            <Failure error={errorOf(list)} />
          </Match>
          <Match when={list.loading}>
            <Loading what="findings" />
          </Match>
          <Match when={shown().length === 0}>
            <Empty>
              {source.live
                ? `No findings${status() === 'all' ? '' : ` with status ${status()}`} yet. Run an agent with skills-view-mcp analyze.`
                : 'Findings quote private sessions, so snapshots leave them out. The live workspace shows them here.'}
            </Empty>
          </Match>
          <Match when={true}>
            <For each={shown()}>{(f) => <FindingCard f={f} compact />}</For>
          </Match>
        </Switch>
      </Card>
      <Card title="Agent runs" aside={baby() ? '' : `${String(runs()?.length ?? 0)} runs`}>
        <Show when={(runs() ?? []).length > 0} fallback={<Empty>{source.live ? 'No runs yet.' : 'Agent runs are not in snapshots.'}</Empty>}>
          <For each={runs()}>{(r) => <RunRow r={r} />}</For>
        </Show>
      </Card>
    </div>
  );
}
