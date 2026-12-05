// One turn up close: what its context was made of, and exactly what entered
// since the turn before, largest first. Click an item to read it.
import {For, Show, createMemo, type JSX} from 'solid-js';
import type {Call, Inflow, Session, Turn} from '../../gen/types.ts';
import {baby} from '../../lib/baby.ts';
import {CATEGORY, KIND_COLOR} from '../../lib/category.ts';
import {dtok, dur, pct, tok, when} from '../../lib/fmt.ts';
import {modelOf, short, whyText} from '../../lib/models.ts';
import {nav} from '../../lib/route.ts';
import {Card, Chip} from '../../ui/kit.tsx';

interface Row {
  key: string;
  color: string;
  what: string;
  detail: string;
  tokens: number;
  open: () => void;
  call?: Call;
}

function rows(s: Session, t: Turn): Row[] {
  return t.inflow.map((f: Inflow): Row => {
    switch (f.source) {
      case 'call': {
        const c = s.calls.find((x) => x.id === f.id);
        return {
          key: f.id,
          color: c === undefined ? 'var(--color-c-other)' : KIND_COLOR[c.kind],
          what: c?.tool ?? 'tool',
          detail: c?.target ?? '',
          tokens: f.tokens,
          open: () => {
            nav({call: f.id, inj: ''});
          },
          ...(c === undefined ? {} : {call: c})
        };
      }
      case 'injection': {
        const i = s.injections[f.idx];
        const label = i === undefined ? '' : i.kind === 'prompt' && baby() ? '(prompt hidden in baby mode)' : i.label;
        return {
          key: `i${String(f.idx)}`,
          color: i?.kind === 'prompt' ? CATEGORY.prompt.color : i?.kind === 'summary' ? CATEGORY.summary.color : CATEGORY.injected.color,
          what: i?.kind ?? 'injection',
          detail: label,
          tokens: f.tokens,
          open: () => {
            if (!(i?.kind === 'prompt' && baby())) nav({inj: String(f.idx), call: ''});
          }
        };
      }
      case 'output':
        return {
          key: `o${String(f.turn)}`,
          color: CATEGORY.output.color,
          what: 'model output',
          detail: `text and tool inputs from turn ${String(f.turn)}`,
          tokens: f.tokens,
          open: () => {
            nav({turn: String(f.turn)});
          }
        };
    }
  });
}

export function TurnInspector(p: {session: Session; turn: number}): JSX.Element {
  const t = createMemo(() => p.session.turns[p.turn]);
  const comp = createMemo(() => p.session.composition[p.turn]);
  const list = createMemo(() => {
    const turn = t();
    return turn === undefined ? [] : rows(p.session, turn);
  });
  const calls = createMemo(() => p.session.calls.filter((c) => c.turn === p.turn));
  return (
    <Show when={t()}>
      {(turn) => (
        <Card
          title={`Turn ${String(turn().idx)}`}
          aside={
            <span class="font-mono">
              {when(turn().ts)} · <span title={modelOf(turn())}>{short(modelOf(turn()))}</span> · stop {turn().stop ?? '—'}
            </span>
          }
        >
          <div class="px-4 pb-3 grid grid-cols-[repeat(auto-fit,minmax(130px,1fr))] gap-3">
            <div>
              <div class="font-mono text-[20px] text-ink">{tok(turn().context)}</div>
              <div class="text-[12px] text-ink3">context the model saw</div>
            </div>
            <div>
              <div class={`font-mono text-[20px] ${turn().delta >= 2000 ? 'text-warn' : 'text-ink'}`}>{dtok(turn().delta)}</div>
              <div class="text-[12px] text-ink3">change since turn {Math.max(0, turn().idx - 1)}</div>
            </div>
            <div>
              <div class="font-mono text-[20px] text-ink">{tok(turn().usage.cache_read)}</div>
              <div class="text-[12px] text-ink3">from cache ({pct(turn().usage.cache_read, turn().context)})</div>
            </div>
            <div>
              <div class="font-mono text-[20px] text-ink">{tok(turn().usage.output)}</div>
              <div class="text-[12px] text-ink3">output tokens</div>
            </div>
          </div>
          <Show when={whyText(turn().why)}>
            {(w) => (
              <div class="mx-4 mb-3 border-l-[3px] border-k-gotcha bg-p2 px-3 py-2 text-[12.5px] text-ink2">
                <b class="text-ink">Why it jumped:</b> {w()}. The {dtok(turn().unattributed)} below as unattributed is that re-count, not
                new content.
              </div>
            )}
          </Show>
          <Show when={turn().cold && turn().why === null}>
            <div class="mx-4 mb-3 border-l-[3px] border-ln bg-p2 px-3 py-2 text-[12.5px] text-ink2">
              Cache cold: {tok(turn().usage.input)} of the prompt was read fresh rather than from cache.
            </div>
          </Show>
          <Show when={turn().reset}>
            <div class="mx-4 mb-3 border-l-[3px] border-warn bg-p2 px-3 py-2 text-[12.5px] text-ink2">
              Context dropped by more than 20% here: a compaction or clearing. What came before is gone except for the summary.
            </div>
          </Show>
          <Show when={comp()}>
            {(c) => (
              <div class="px-4 pb-3">
                <div class="text-[12px] text-ink3 mb-1">What the context was made of (estimated)</div>
                <div class="flex h-4 rounded overflow-hidden border border-ln">
                  <div class="bg-c-base" style={{width: pct(c().base, c().context)}} title={`base ${tok(c().base)}`} />
                  <For each={c().bands}>
                    {(b) => <div style={{width: pct(b.tokens, c().context), background: CATEGORY[b.cat].color}} title={`${CATEGORY[b.cat].label} ${tok(b.tokens)}`} />}
                  </For>
                </div>
                <div class="mt-1.5 flex flex-wrap gap-1.5">
                  <Chip color="var(--color-c-base)">base {tok(c().base)}</Chip>
                  <For each={c().bands.slice(0, 7)}>
                    {(b) => (
                      <Chip color={CATEGORY[b.cat].color}>
                        {CATEGORY[b.cat].label} {tok(b.tokens)}
                      </Chip>
                    )}
                  </For>
                </div>
              </div>
            )}
          </Show>
          <div class="px-4 pb-1 text-[12px] text-ink3">Entered since the previous turn</div>
          <table class="w-full text-[12.5px] border-collapse">
            <tbody>
              <For each={list()}>
                {(r) => (
                  <tr class="border-t border-ln2 hover:bg-p2 cursor-pointer" onClick={() => {
                    r.open();
                  }}>
                    <td class="pl-4 py-1.5 w-[120px] whitespace-nowrap">
                      <span class="inline-flex items-center gap-1.5 text-ink2">
                        <i class="inline-block size-2 rounded-sm" style={{background: r.color}} />
                        {r.what}
                      </span>
                    </td>
                    <td class="py-1.5 font-mono text-[12px] text-ink2 max-w-0 truncate" title={r.detail}>
                      {r.detail}
                      <Show when={r.call?.error === true}>
                        <span class="ml-2 text-warn">error</span>
                      </Show>
                    </td>
                    <td class="py-1.5 px-2 font-mono text-right whitespace-nowrap text-ink3">
                      {r.call?.duration_ms === null || r.call === undefined ? '' : dur(r.call.duration_ms)}
                    </td>
                    <td class="py-1.5 px-2 font-mono text-right whitespace-nowrap text-ink">{tok(r.tokens)}</td>
                    <td class="py-1.5 pr-4 font-mono text-right whitespace-nowrap text-ink3 w-[52px]">
                      {turn().delta > 0 ? pct(r.tokens, turn().delta) : ''}
                    </td>
                  </tr>
                )}
              </For>
              <Show when={turn().idx > 0}>
                <tr class="border-t border-ln2">
                  <td class="pl-4 py-1.5 text-ink3">unattributed</td>
                  <td class="py-1.5 text-[12px] text-ink3">
                    The change the estimates do not explain: tokenizer differences, images, or content a provider counts differently.
                  </td>
                  <td />
                  <td class={`py-1.5 px-2 font-mono text-right ${Math.abs(turn().unattributed) > 10_000 ? 'text-warn' : 'text-ink3'}`}>
                    {dtok(turn().unattributed)}
                  </td>
                  <td />
                </tr>
              </Show>
            </tbody>
          </table>
          <Show when={calls().length > 0}>
            <div class="px-4 pt-3 pb-1 text-[12px] text-ink3">Calls this turn made</div>
            <div class="px-4 pb-4 flex flex-wrap gap-1.5">
              <For each={calls()}>
                {(c) => (
                  <button
                    type="button"
                    onClick={() => {
                      nav({call: c.id, inj: ''});
                    }}
                  >
                    <Chip color={KIND_COLOR[c.kind]} title={c.target}>
                      {c.tool} <span class="text-ink3 max-w-[260px] truncate">{c.target}</span>
                      <span class="text-ink3">{tok(c.result_tokens)}</span>
                    </Chip>
                  </button>
                )}
              </For>
            </div>
          </Show>
        </Card>
      )}
    </Show>
  );
}
