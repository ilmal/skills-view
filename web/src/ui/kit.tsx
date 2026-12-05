// Small presentational building blocks shared by every view.
import {For, Show, type JSX, type ParentProps} from 'solid-js';

export function Card(p: ParentProps<{class?: string; title?: string; aside?: JSX.Element}>): JSX.Element {
  return (
    <section class={`bg-p1 border border-ln rounded-md ${p.class ?? ''}`}>
      <Show when={p.title !== undefined}>
        <header class="flex items-baseline justify-between gap-3 px-4 pt-3 pb-2">
          <h3 class="m-0 text-[13px] font-semibold text-ink">{p.title}</h3>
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
    <div title={p.hint}>
      <div class={`font-mono font-medium text-[22px] leading-[1.1] whitespace-nowrap tabular-nums ${tone()}`}>{p.value}</div>
      <div class="text-[12.5px] text-ink3 mt-1 whitespace-nowrap">{p.label}</div>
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

/** The workspace mark: a root feeding a skill (square) and three kinds of knowledge (dots). */
export function Logo(p: {size?: number}): JSX.Element {
  const z = (): number => p.size ?? 22;
  return (
    <svg viewBox="0 0 32 32" width={z()} height={z()} aria-hidden="true" class="flex-none block">
      <rect width="32" height="32" rx="7" fill="#0f0f0f" stroke="#3c3c3c" />
      <g fill="none" stroke="#6e7681" stroke-width="1.6" stroke-linecap="round">
        <path d="M8 16C14 16 13 7 20 7" />
        <path d="M8 16C14 16 14 13 20 13" />
        <path d="M8 16C14 16 14 19 20 19" />
        <path d="M8 16C14 16 13 25 20 25" />
      </g>
      <circle cx="8" cy="16" r="3.4" fill="#e6e6e6" />
      <rect x="19" y="4.2" width="5.6" height="5.6" rx="1.2" fill="#3794ff" />
      <circle cx="22" cy="13" r="2.9" fill="#3fae96" />
      <circle cx="22" cy="19" r="2.9" fill="#c99a1c" />
      <circle cx="22" cy="25" r="2.9" fill="#b180d7" />
    </svg>
  );
}

/** The editor header shared with the server-rendered views: crumb, headline, lede, figures. */
export function Head(p: ParentProps<{crumb: string; title: string; figs?: JSX.Element}>): JSX.Element {
  return (
    <header class="flex flex-wrap items-end justify-between gap-x-6 gap-y-2.5 pt-1 pb-1">
      <div>
        <div class="font-mono text-[12.5px] text-ink3 mb-2">~/.claude/skills › {p.crumb}</div>
        <h1 class="font-semibold text-[clamp(22px,2.4vw,30px)] leading-[1.15] tracking-[-0.02em] m-0 max-w-[34ch] [text-wrap:balance] text-ink">
          {p.title}
        </h1>
        <Show when={p.children !== undefined}>
          <p class="mt-1.5 mb-0 text-ink2 max-w-[76ch] text-[14.5px]">{p.children}</p>
        </Show>
      </div>
      <Show when={p.figs !== undefined}>
        <div class="flex gap-[22px] flex-wrap max-[600px]:gap-3.5">{p.figs}</div>
      </Show>
    </header>
  );
}
