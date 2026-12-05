// The workspace shell: tabs, the active view, and a status bar.
import {For, Match, Show, Switch, createResource, type JSX} from 'solid-js';
import {source} from '../lib/api.ts';
import {baby, setBaby} from '../lib/baby.ts';
import {href, nav, param} from '../lib/route.ts';
import {Logo} from '../ui/kit.tsx';
import {FindingsView} from './Findings.tsx';
import {Patterns} from './Patterns.tsx';
import {Traces} from './Traces.tsx';

type Tab = 'traces' | 'patterns' | 'findings';

const TABS: readonly {id: Tab; label: string; sub: string}[] = [
  {id: 'traces', label: 'Deep dive', sub: 'context, time'},
  {id: 'patterns', label: 'Patterns', sub: 'across sessions'},
  {id: 'findings', label: 'Findings', sub: 'from agents'}
];

/** The server-rendered views, same tab strip (live only: the snapshot has no server). */
const SERVER_TABS: readonly {slug: string; label: string; sub: string}[] = [
  {slug: 'map', label: 'Map', sub: 'tree'},
  {slug: 'traces', label: 'Traces', sub: 'sessions'},
  {slug: 'context', label: 'Context', sub: 'tokens'},
  {slug: 'inventory', label: 'Inventory', sub: 'table'}
];

/** A snapshot page may name the page holding the server-rendered views (`data-workspace`). */
const WORKSPACE = document.getElementById('snapshot')?.dataset['workspace'] ?? '';

/** The title-bar name, bold up to the first `.` or `-`; a snapshot may set it (`data-brand`). */
const BRAND = ((): [string, string] => {
  const b = document.getElementById('snapshot')?.dataset['brand'] ?? 'skills-view';
  const i = b.search(/[.-]/);
  return i < 0 ? [b, ''] : [b.slice(0, i), b.slice(i)];
})();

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
  const tabCls = (on: boolean): string =>
    `relative flex shrink-0 items-center gap-2 px-[18px] max-[600px]:px-3 max-[600px]:min-h-10 no-underline border-r border-ln2 text-[13.5px] font-medium whitespace-nowrap hover:text-ink hover:bg-p2 ${
      on ? 'text-ink bg-bg before:absolute before:inset-x-0 before:top-0 before:h-0.5 before:bg-acc' : 'text-ink3'
    }`;
  return (
    <div class="grid grid-rows-[auto_minmax(0,1fr)_26px] h-dvh font-ui text-[13.5px] leading-normal">
      <div class="flex items-stretch bg-p1 border-b border-ln min-h-[46px] max-[600px]:flex-wrap">
        <a
          href={source.live ? '../' : '?'}
          class="flex items-center gap-2 px-4 w-[270px] flex-none border-r border-ln text-[13px] text-ink2 no-underline whitespace-nowrap max-[820px]:w-auto max-[600px]:flex-1 max-[600px]:min-h-[42px]"
        >
          <Logo />
          <span>
            <b class="text-ink font-semibold">{BRAND[0]}</b>
            {BRAND[1]}
          </span>
          <Show when={!source.live}>
            <span class="bg-acc text-white rounded-full px-2 py-px text-[11px] font-semibold">snapshot</span>
          </Show>
        </a>
        <nav aria-label="Views" class="flex flex-1 overflow-x-auto [scrollbar-width:none] max-[600px]:order-3 max-[600px]:basis-full max-[600px]:border-t max-[600px]:border-ln2">
          <Show when={source.live || WORKSPACE !== ''}>
            <For each={SERVER_TABS}>
              {(t) => (
                <a href={source.live ? `../${t.slug}` : `${WORKSPACE}#${t.slug}`} class={tabCls(false)}>
                  {t.label} <span class="font-mono text-xs text-ink3 max-[1560px]:hidden">{t.sub}</span>
                </a>
              )}
            </For>
          </Show>
          <For each={TABS}>
            {(t) => (
              <a
                href={href({view: t.id === 'traces' ? '' : t.id, s: '', turn: '', agent: '', range: ''})}
                aria-current={tab() === t.id ? 'page' : 'false'}
                class={tabCls(tab() === t.id)}
                onClick={(e) => {
                  if (e.metaKey || e.ctrlKey || e.shiftKey || e.button !== 0) return;
                  e.preventDefault();
                  nav({view: t.id === 'traces' ? '' : t.id, s: '', turn: '', agent: '', range: ''});
                }}
              >
                {t.label} <span class="font-mono text-xs text-ink3 max-[1560px]:hidden">{t.sub}</span>
              </a>
            )}
          </For>
        </nav>
        <button
          type="button"
          class={`flex items-center flex-none border-l border-ln px-3.5 text-[12.5px] font-medium whitespace-nowrap hover:bg-p2 hover:text-ink ${baby() ? 'text-k-gotcha' : 'text-ink2'}`}
          title="Showcase filter (B). Convenience, not security."
          onClick={() => {
            setBaby(!baby());
          }}
        >
          Baby mode: {baby() ? 'on' : 'off'}
        </button>
      </div>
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
      <footer class="flex gap-[18px] items-center bg-p1 pr-3.5 border-t border-ln font-mono text-xs text-ink3 whitespace-nowrap overflow-hidden">
        <span class="bg-acc text-white self-stretch flex items-center px-3 flex-none">
          {source.live ? 'live' : `snapshot ${meta()?.generated_at.slice(0, 10) ?? ''}`} · {meta()?.generated_at.slice(11, 16) ?? ''}Z
          {baby() ? ' · baby mode' : ''}
        </span>
        <span class="flex-none">{meta()?.usage_rows ?? 0} usage events</span>
        <span class="flex-none max-[600px]:hidden">analysis: read-only agents, scoped tokens</span>
      </footer>
    </div>
  );
}
