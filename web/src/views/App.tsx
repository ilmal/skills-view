// The workspace shell: tabs, the active view, and a status bar.
import {For, Match, Switch, createResource, type JSX} from 'solid-js';
import {source} from '../lib/api.ts';
import {baby, setBaby} from '../lib/baby.ts';
import {nav, param} from '../lib/route.ts';
import {FindingsView} from './Findings.tsx';
import {Patterns} from './Patterns.tsx';
import {Traces} from './Traces.tsx';

type Tab = 'traces' | 'patterns' | 'findings';

const TABS: readonly {id: Tab; label: string; sub: string}[] = [
  {id: 'traces', label: 'Traces', sub: 'sessions'},
  {id: 'patterns', label: 'Patterns', sub: 'across sessions'},
  {id: 'findings', label: 'Findings', sub: 'from agents'}
];

function tab(): Tab {
  const v = param('view');
  return v === 'patterns' || v === 'findings' ? v : 'traces';
}

export function App(): JSX.Element {
  const [meta] = createResource(() => source.meta());
  const onKey = (e: KeyboardEvent): void => {
    const t = e.target;
    if (t instanceof HTMLInputElement || t instanceof HTMLTextAreaElement) return;
    if (e.key === 'b' || e.key === 'B') setBaby(!baby());
  };
  window.addEventListener('keydown', onKey);
  return (
    <div class="grid grid-rows-[44px_minmax(0,1fr)_24px] h-dvh">
      <nav class="flex items-stretch border-b border-ln bg-p1 overflow-x-auto">
        <a href="?" class="flex shrink-0 items-center gap-2 px-4 max-[600px]:px-3 text-[13.5px] font-semibold text-ink no-underline whitespace-nowrap">
          <span class="text-acc2">●</span> skills<span class="font-normal text-ink3 max-[600px]:hidden">-view</span>
        </a>
        <For each={TABS}>
          {(t) => (
          <button
            type="button"
            class={`shrink-0 whitespace-nowrap px-4 max-[600px]:px-3 text-[13.5px] border-r border-ln ${tab() === t.id ? 'bg-bg text-ink shadow-[inset_0_2px_0_var(--color-acc)]' : 'text-ink3 hover:text-ink'}`}
            onClick={() => {
              nav({view: t.id === 'traces' ? '' : t.id, s: '', turn: ''});
            }}
          >
            {t.label} <span class="font-mono text-[11.5px] text-ink3 max-[900px]:hidden">{t.sub}</span>
          </button>
          )}
        </For>
        <button
          type="button"
          class="ml-auto shrink-0 whitespace-nowrap px-4 max-[600px]:px-3 text-[13px] text-ink3 hover:text-ink border-l border-ln"
          title="Baby mode hides prompts so you can show this to someone (B)"
          onClick={() => {
            setBaby(!baby());
          }}
        >
          <span class="max-[600px]:hidden">Baby mode: </span>
          <span class="min-[601px]:hidden">Baby </span>
          <span class={baby() ? 'text-k-gotcha' : 'text-ink2'}>{baby() ? 'on' : 'off'}</span>
        </button>
      </nav>
      <main class="min-h-0 overflow-hidden">
        <Switch>
          <Match when={tab() === 'findings'}>
            <FindingsView />
          </Match>
          <Match when={tab() === 'patterns'}>
            <Patterns />
          </Match>
          <Match when={tab() === 'traces'}>
            <Traces />
          </Match>
        </Switch>
      </main>
      <footer class="flex items-center gap-4 px-3 text-[11.5px] font-mono text-ink3 border-t border-ln bg-p1">
        <span class={source.live ? 'text-acc2' : 'text-k-gotcha'}>{source.live ? '● live' : '● snapshot'}</span>
        <span>{meta()?.usage_rows ?? 0} usage events</span>
        <span class="ml-auto">{meta()?.generated_at.slice(0, 16).replace('T', ' ') ?? ''} UTC</span>
      </footer>
    </div>
  );
}
