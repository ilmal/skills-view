// The detail drawer: a call's full input and result, or an injection's text,
// read from the transcript on demand.
import {Match, Show, Switch, createResource, onCleanup, type JSX} from 'solid-js';
import type {Session} from '../../gen/types.ts';
import {source} from '../../lib/api.ts';
import {KIND_COLOR} from '../../lib/category.ts';
import {dur, tok, when} from '../../lib/fmt.ts';
import {nav, param} from '../../lib/route.ts';
import {Failure, Loading, errorOf} from '../../ui/kit.tsx';

function close(): void {
  nav({call: '', inj: ''});
}

export function Drawer(p: {session: Session; agent: string}): JSX.Element {
  const callId = (): string => param('call');
  const injIdx = (): string => param('inj');
  const call = (): Session['calls'][number] | undefined => p.session.calls.find((c) => c.id === callId());
  const [detail] = createResource(
    () => (callId() === '' ? null : callId()),
    (id) => source.call(p.session.id, id, p.agent)
  );
  const [text] = createResource(
    () => (injIdx() === '' ? null : Number(injIdx())),
    (idx) => source.injection(p.session.id, idx)
  );
  const onKey = (e: KeyboardEvent): void => {
    if (e.key === 'Escape') close();
  };
  window.addEventListener('keydown', onKey);
  onCleanup(() => {
    window.removeEventListener('keydown', onKey);
  });
  return (
    <Show when={callId() !== '' || injIdx() !== ''}>
      <aside class="fixed top-[44px] bottom-[24px] right-0 z-30 w-[min(720px,100vw)] bg-p1 border-l border-ln shadow-2xl flex flex-col">
        <header class="flex items-center gap-3 px-4 py-2.5 border-b border-ln">
          <Show when={call()} fallback={<b class="text-[13px] text-ink">Injected context #{injIdx()}</b>}>
            {(c) => (
              <div class="min-w-0">
                <div class="flex items-center gap-2 text-[13px] text-ink">
                  <i class="inline-block size-2.5 rounded-sm" style={{background: KIND_COLOR[c().kind]}} />
                  <b>{c().tool}</b>
                  <span class="font-mono text-ink3">turn {c().turn}</span>
                  <Show when={c().error}>
                    <span class="text-warn">error</span>
                  </Show>
                </div>
                <div class="font-mono text-[11.5px] text-ink3">
                  {when(c().started)} · {c().duration_ms === null ? 'no result' : dur(c().duration_ms ?? 0)} · in {tok(c().input_tokens)} · out {tok(c().result_tokens)}
                </div>
              </div>
            )}
          </Show>
          <button type="button" class="ml-auto px-2.5 py-1 rounded border border-ln text-[12.5px] text-ink2 hover:bg-p2" onClick={close}>
            Close
          </button>
        </header>
        <div class="overflow-y-auto min-h-0 p-4 text-[12.5px]">
          <Switch>
            <Match when={callId() !== '' && detail.error !== undefined}>
              <Failure error={errorOf(detail)} />
            </Match>
            <Match when={callId() !== '' && detail.loading}>
              <Loading what="call" />
            </Match>
            <Match when={callId() !== '' && detail() === null}>
              <p class="text-ink3">Call contents are not part of this snapshot.</p>
            </Match>
            <Match when={callId() !== '' ? detail() : undefined}>
              {(d) => (
                <>
                  <div class="text-[12px] text-ink3 mb-1">Input</div>
                  <pre class="font-mono text-[12px] text-ink2 bg-bg border border-ln rounded p-3 whitespace-pre-wrap break-words">{JSON.stringify(d().input, null, 2)}</pre>
                  <div class="text-[12px] text-ink3 mt-4 mb-1">
                    Result{d().truncated ? ' (cut at 400k characters)' : ''}
                  </div>
                  <pre class="font-mono text-[12px] text-ink2 bg-bg border border-ln rounded p-3 whitespace-pre-wrap break-words">{d().result}</pre>
                </>
              )}
            </Match>
            <Match when={injIdx() !== '' && text.loading}>
              <Loading what="text" />
            </Match>
            <Match when={injIdx() !== ''}>
              <pre class="font-mono text-[12px] text-ink2 bg-bg border border-ln rounded p-3 whitespace-pre-wrap break-words">
                {text() ?? 'Not part of this snapshot.'}
              </pre>
            </Match>
          </Switch>
        </div>
      </aside>
    </Show>
  );
}
