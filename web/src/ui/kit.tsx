// Small presentational building blocks shared by every view.
import {For, Show, type JSX, type ParentProps} from 'solid-js';

export function Card(p: ParentProps<{class?: string; title?: string; aside?: JSX.Element}>): JSX.Element {
  return (
    <section class={`bg-p1 border border-ln rounded-md ${p.class ?? ''}`}>
      <Show when={p.title !== undefined}>
        <header class="flex items-baseline justify-between gap-3 px-4 pt-3 pb-2">
          <h3 class="m-0 text-[12px] font-semibold uppercase tracking-[.06em] text-ink3">{p.title}</h3>
          <div class="text-[12px] text-ink3">{p.aside}</div>
        </header>
      </Show>
      {p.children}
    </section>
  );
}

export interface FigProps {
  label: string;
  value: string;
  tone?: 'acc' | 'warn' | 'plain';
  hint?: string;
}

export function Fig(p: FigProps): JSX.Element {
  const tone = (): string => (p.tone === 'acc' ? 'text-acc2' : p.tone === 'warn' ? 'text-warn' : 'text-ink');
  return (
    <div class="min-w-[96px]" title={p.hint}>
      <div class={`font-mono text-[20px] leading-tight tabular-nums ${tone()}`}>{p.value}</div>
      <div class="text-[12px] text-ink3 mt-0.5">{p.label}</div>
    </div>
  );
}

export function Chip(p: ParentProps<{color?: string; class?: string; title?: string}>): JSX.Element {
  return (
    <span
      class={`inline-flex items-center gap-1.5 px-2 py-0.5 rounded border border-ln bg-p2 text-[12px] text-ink2 whitespace-nowrap ${p.class ?? ''}`}
      title={p.title}
    >
      <Show when={p.color !== undefined}>
        <i class="inline-block size-2 rounded-sm" style={{background: p.color}} />
      </Show>
      {p.children}
    </span>
  );
}

export interface SegOption<T extends string> {
  value: T;
  label: string;
}

export function Seg<T extends string>(p: {value: T; options: readonly SegOption<T>[]; onChange: (v: T) => void; label: string}): JSX.Element {
  return (
    <div role="radiogroup" aria-label={p.label} class="inline-flex border border-ln rounded overflow-hidden">
      <For each={p.options}>
        {(o) => (
          <button
            type="button"
            role="radio"
            aria-checked={o.value === p.value}
            class={`px-2.5 py-1 text-[12.5px] border-r border-ln last:border-r-0 ${o.value === p.value ? 'bg-accs text-white' : 'bg-p1 text-ink2 hover:bg-p2'}`}
            onClick={() => {
              p.onChange(o.value);
            }}
          >
            {o.label}
          </button>
        )}
      </For>
    </div>
  );
}

/** A resource's error as `unknown` (Solid types it `any`). */
export function errorOf(r: {readonly error: unknown}): unknown {
  return r.error;
}

export function Loading(p: {what: string}): JSX.Element {
  return <div class="p-6 text-ink3 text-[13px]">Loading {p.what}…</div>;
}

export function Failure(p: {error: unknown}): JSX.Element {
  const msg = (): string => (p.error instanceof Error ? p.error.message : String(p.error));
  return (
    <div class="m-4 border border-warn/40 border-l-[3px] border-l-warn bg-p1 rounded px-3.5 py-3 text-[13px] text-ink2">
      <b class="text-ink">Could not load. </b>
      {msg()}
    </div>
  );
}

export function Empty(p: ParentProps): JSX.Element {
  return <div class="p-6 text-ink3 text-[13px]">{p.children}</div>;
}
