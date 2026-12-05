// Patterns across sessions: how skills are reached and whether a change to a
// skill moved that, how the routed models compare, and which sessions stand
// out. Everything here is aggregated from the typed session summaries.
import {
  For,
  Match,
  Show,
  Switch,
  createMemo,
  createResource,
  createSignal,
  type JSX,
} from "solid-js";
import type { SessionSummary, Skill } from "../gen/types.ts";
import { source } from "../lib/api.ts";
import { dur, median, n, pct, tok } from "../lib/fmt.ts";
import { short } from "../lib/models.ts";
import { nav } from "../lib/route.ts";
import { showcase } from "../lib/showcase.ts";
import {
  Card,
  Head,
  Empty,
  Failure,
  Fig,
  Loading,
  Seg,
  errorOf,
} from "../ui/kit.tsx";
import { taskOf, visible } from "./Traces.tsx";

interface Side {
  sessions: number;
  firstTurn: number;
  tokens: number;
}

interface SkillRow {
  skill: string;
  sessions: number;
  invoked: number;
  firstTurn: number;
  tokens: number;
  updated: string | null;
  before: Side | null;
  after: Side | null;
}

function side(
  rows: readonly { first_turn: number; tokens: number }[],
): Side | null {
  if (rows.length === 0) return null;
  return {
    sessions: rows.length,
    firstTurn: median(rows.map((r) => r.first_turn)),
    tokens: median(rows.map((r) => r.tokens)),
  };
}

/** Per skill: reach, and the same measures before and after its last `updated:` date. */
function skillRows(
  list: readonly SessionSummary[],
  skills: readonly Skill[],
): SkillRow[] {
  // The last commit that touched SKILL.md; the frontmatter `updated:` when there is no history.
  const updated = new Map(
    skills.map((s) => [String(s.name), s.changed ?? s.updated]),
  );
  const by = new Map<
    string,
    { first_turn: number; tokens: number; invoked: boolean; started: string }[]
  >();
  for (const s of list) {
    for (const t of s.touched) {
      const rows = by.get(t.skill) ?? [];
      rows.push({
        first_turn: t.first_turn,
        tokens: t.tokens,
        invoked: t.invoked,
        started: s.started ?? "",
      });
      by.set(t.skill, rows);
    }
  }
  return [...by].map(([skill, rows]): SkillRow => {
    const u = updated.get(skill) ?? null;
    return {
      skill,
      sessions: rows.length,
      invoked: rows.filter((r) => r.invoked).length,
      firstTurn: median(rows.map((r) => r.first_turn)),
      tokens: median(rows.map((r) => r.tokens)),
      updated: u,
      before:
        u === null
          ? null
          : side(
              rows.filter(
                (r) => r.started !== "" && r.started.slice(0, 10) < u,
              ),
            ),
      after:
        u === null
          ? null
          : side(rows.filter((r) => r.started.slice(0, 10) >= u)),
    };
  });
}

interface ModelRow {
  model: string;
  sessions: number;
  turns: number;
  cold: number;
  msPerTurn: number;
  outPerTurn: number;
  switchesIn: number;
}

function modelRows(list: readonly SessionSummary[]): ModelRow[] {
  const by = new Map<string, ModelRow>();
  for (const s of list) {
    if (!s.router_log) continue;
    for (const m of s.by_model) {
      const r = by.get(m.model) ?? {
        model: m.model,
        sessions: 0,
        turns: 0,
        cold: 0,
        msPerTurn: 0,
        outPerTurn: 0,
        switchesIn: 0,
      };
      r.sessions += 1;
      r.turns += m.turns;
      r.cold += m.cold;
      r.msPerTurn += m.model_ms;
      r.outPerTurn += m.output;
      r.switchesIn += m.switches_in;
      by.set(m.model, r);
    }
  }
  return [...by.values()]
    .map((r) => ({
      ...r,
      msPerTurn: r.turns > 0 ? r.msPerTurn / r.turns : 0,
      outPerTurn: r.turns > 0 ? r.outPerTurn / r.turns : 0,
    }))
    .sort((a, b) => b.turns - a.turns);
}

interface Metric {
  key: string;
  label: string;
  value: (s: SessionSummary) => number | null;
  show: (v: number) => string;
}

const METRICS: readonly Metric[] = [
  {
    key: "peak",
    label: "peak context",
    value: (s) => s.peak_context,
    show: tok,
  },
  { key: "active", label: "active time", value: (s) => s.active_ms, show: dur },
  {
    key: "first",
    label: "turns before first skill",
    value: (s) => s.turns_before_first_skill,
    show: (v) => n(v),
  },
  {
    key: "spikes",
    label: "jumps per 100 turns",
    value: (s) => (s.turns > 0 ? (s.spikes * 100) / s.turns : null),
    show: (v) => v.toFixed(1),
  },
  {
    key: "cold",
    label: "cold-cache turns",
    value: (s) => s.cold_turns,
    show: (v) => n(v),
  },
  {
    key: "base",
    label: "first-turn context",
    value: (s) => s.first_context,
    show: tok,
  },
];

interface Outlier {
  s: SessionSummary;
  metric: Metric;
  value: number;
  median: number;
}

/** Sessions at three times the median or more, on any metric. */
function outliers(list: readonly SessionSummary[]): Outlier[] {
  const out: Outlier[] = [];
  for (const m of METRICS) {
    const vals = list.flatMap((s) => {
      const v = m.value(s);
      return v === null ? [] : [v];
    });
    const med = median(vals);
    if (med <= 0) continue;
    for (const s of list) {
      const v = m.value(s);
      if (v !== null && v >= med * 3)
        out.push({ s, metric: m, value: v, median: med });
    }
  }
  return out
    .sort((a, b) => b.value / b.median - a.value / a.median)
    .slice(0, 15);
}

/** Too few sessions on one side of the change to colour it as better or worse. */
function weak(r: SkillRow): boolean {
  return (r.before?.sessions ?? 0) < 3 || (r.after?.sessions ?? 0) < 3;
}

function Arrow(p: {
  from: number;
  to: number;
  better: "lower" | "higher";
  weak: boolean;
}): JSX.Element {
  const good = (): boolean =>
    p.better === "lower" ? p.to < p.from : p.to > p.from;
  return (
    <span
      title={
        p.weak
          ? "Fewer than 3 sessions on one side: too few to judge"
          : undefined
      }
      class={`font-mono ${p.to === p.from || p.weak ? "text-ink3" : good() ? "text-c-output" : "text-warn"}`}
    >
      {n(p.from)} → {n(p.to)}
    </span>
  );
}

function Skills(p: {
  list: readonly SessionSummary[];
  skills: readonly Skill[];
}): JSX.Element {
  const [sort, setSort] = createSignal<"sessions" | "first" | "tokens">(
    "sessions",
  );
  const rows = createMemo(() => {
    const r = skillRows(p.list, p.skills);
    const key = sort();
    return r.sort((a, b) =>
      key === "sessions"
        ? b.sessions - a.sessions
        : key === "first"
          ? b.firstTurn - a.firstTurn
          : b.tokens - a.tokens,
    );
  });
  return (
    <Card
      title="How skills are reached"
      aside={
        <Seg
          label="Sort"
          value={sort()}
          options={[
            { value: "sessions", label: "most used" },
            { value: "first", label: "reached latest" },
            { value: "tokens", label: "heaviest" },
          ]}
          onChange={setSort}
        />
      }
    >
      <p class="px-4 pb-2 m-0 text-[12.5px] text-ink3 max-w-[90ch]">
        First turn = the median turn a session first touched the skill. Before →
        after splits the sessions on the last commit that changed the skill's{" "}
        <code>SKILL.md</code>, so a description or body change shows whether it
        was found sooner or cost less. Sessions in progress across the change
        count as before.
      </p>
      <div class="overflow-x-auto">
        <table class="w-full text-[12.5px] mb-2 min-w-[720px]">
          <thead class="text-[12px] text-ink3">
            <tr>
              <th class="pl-4 text-left font-normal">skill</th>
              <th class="text-right font-normal">sessions</th>
              <th class="text-right font-normal">via Skill tool</th>
              <th class="text-right font-normal">first turn</th>
              <th class="text-right font-normal">tokens</th>
              <th class="text-right font-normal pl-3">changed</th>
              <th class="text-right font-normal pl-3">
                first turn before → after
              </th>
              <th class="pr-4 text-right font-normal pl-3">
                tokens before → after
              </th>
            </tr>
          </thead>
          <tbody>
            <For each={rows().slice(0, 40)}>
              {(r) => (
                <tr class="border-t border-ln2">
                  <td class="pl-4 py-1 font-mono text-c-skills">{r.skill}</td>
                  <td class="py-1 font-mono text-right text-ink">
                    {r.sessions}
                  </td>
                  <td class="py-1 font-mono text-right text-ink2">
                    {pct(r.invoked, r.sessions)}
                  </td>
                  <td class="py-1 font-mono text-right text-ink2">
                    {n(r.firstTurn)}
                  </td>
                  <td class="py-1 font-mono text-right text-ink2">
                    {tok(r.tokens)}
                  </td>
                  <td class="py-1 font-mono text-right text-ink3 pl-3">
                    {r.updated ?? "—"}
                  </td>
                  <td class="py-1 text-right pl-3">
                    <Show
                      when={r.before !== null && r.after !== null}
                      fallback={<span class="text-ink3">—</span>}
                    >
                      <Arrow
                        from={r.before?.firstTurn ?? 0}
                        to={r.after?.firstTurn ?? 0}
                        better="lower"
                        weak={weak(r)}
                      />
                      <span class="text-ink3 font-mono text-[11px]">
                        {" "}
                        ({r.before?.sessions}/{r.after?.sessions})
                      </span>
                    </Show>
                  </td>
                  <td class="py-1 pr-4 text-right pl-3">
                    <Show
                      when={r.before !== null && r.after !== null}
                      fallback={<span class="text-ink3">—</span>}
                    >
                      <span class="font-mono">
                        <span
                          class={
                            weak(r)
                              ? "text-ink3"
                              : (r.after?.tokens ?? 0) < (r.before?.tokens ?? 0)
                                ? "text-c-output"
                                : (r.after?.tokens ?? 0) >
                                    (r.before?.tokens ?? 0)
                                  ? "text-warn"
                                  : "text-ink2"
                          }
                        >
                          {tok(r.before?.tokens ?? 0)} →{" "}
                          {tok(r.after?.tokens ?? 0)}
                        </span>
                      </span>
                    </Show>
                  </td>
                </tr>
              )}
            </For>
          </tbody>
        </table>
      </div>
    </Card>
  );
}

function Models(p: { list: readonly SessionSummary[] }): JSX.Element {
  const rows = createMemo(() => modelRows(p.list));
  const total = createMemo(() => rows().reduce((a, r) => a + r.turns, 0));
  const routed = createMemo(() => p.list.filter((s) => s.router_log).length);
  return (
    <Card
      title="Models as routed"
      aside={`${String(routed())} of ${String(p.list.length)} sessions in the router log`}
    >
      <Show
        when={rows().length > 0}
        fallback={<Empty>No session here was matched in the router log.</Empty>}
      >
        <div class="overflow-x-auto">
          <table class="w-full text-[12.5px] mb-2 min-w-[640px]">
            <thead class="text-[12px] text-ink3">
              <tr>
                <th class="pl-4 text-left font-normal">model</th>
                <th class="text-left font-normal w-[28%]">share of turns</th>
                <th class="text-right font-normal">sessions</th>
                <th class="text-right font-normal pl-2">cold cache</th>
                <th class="text-right font-normal pl-2">time / turn</th>
                <th class="text-right font-normal pl-2">output / turn</th>
                <th class="pr-4 text-right font-normal pl-2">switched to</th>
              </tr>
            </thead>
            <tbody>
              <For each={rows()}>
                {(r) => (
                  <tr class="border-t border-ln2">
                    <td class="pl-4 py-1.5" title={r.model}>
                      <div class="font-mono text-ink whitespace-nowrap">
                        {short(r.model)}
                      </div>
                      <div class="text-[11px] text-ink3 whitespace-nowrap">
                        {r.model.includes("/")
                          ? r.model.slice(0, r.model.lastIndexOf("/"))
                          : "as requested, not resolved"}
                      </div>
                    </td>
                    <td class="py-1.5 pr-3">
                      <div class="flex items-center gap-2">
                        <div
                          class="h-2 rounded-sm bg-acc"
                          style={{ width: pct(r.turns, total()) }}
                        />
                        <span class="font-mono text-ink3 text-[11.5px] whitespace-nowrap">
                          {pct(r.turns, total())}
                        </span>
                      </div>
                    </td>
                    <td class="py-1.5 font-mono text-right text-ink2">
                      {r.sessions}
                    </td>
                    <td class="py-1.5 font-mono text-right text-ink2 whitespace-nowrap pl-2">
                      {pct(r.cold, r.turns)}
                    </td>
                    <td class="py-1.5 font-mono text-right text-ink2 whitespace-nowrap pl-2">
                      {dur(r.msPerTurn)}
                    </td>
                    <td class="py-1.5 font-mono text-right text-ink2 whitespace-nowrap pl-2">
                      {tok(r.outPerTurn)}
                    </td>
                    <td
                      class={`py-1.5 pr-4 font-mono text-right ${r.switchesIn > 0 ? "text-k-gotcha" : "text-ink3"}`}
                    >
                      {r.switchesIn}
                    </td>
                  </tr>
                )}
              </For>
            </tbody>
          </table>
        </div>
        <p class="px-4 pb-3 m-0 text-[12px] text-ink3">
          Switched to = context jumps of 2k+ caused by the router moving a
          session onto that model; each re-reads the whole context cold.
        </p>
      </Show>
    </Card>
  );
}

function Outliers(p: { list: readonly SessionSummary[] }): JSX.Element {
  const rows = createMemo(() => outliers(p.list));
  return (
    <Card title="Sessions that stand out" aside="3× the median or more">
      <Show
        when={rows().length > 0}
        fallback={
          <Empty>No session is three times the median on any measure.</Empty>
        }
      >
        <div class="mb-2">
          <For each={rows()}>
            {(o) => (
              <button
                type="button"
                class="w-full text-left grid grid-cols-[76px_minmax(0,1fr)_auto] gap-x-3 items-baseline border-t border-ln2 px-4 py-1.5 text-[12.5px] hover:bg-p2"
                onClick={() => {
                  nav({ view: "", s: o.s.id });
                }}
              >
                <span class="font-mono text-ink3">{o.s.id}</span>
                <span class="min-w-0">
                  <span class="block truncate text-ink2">{taskOf(o.s)}</span>
                  <span class="block text-[11.5px] text-ink3">
                    {o.metric.label}
                  </span>
                </span>
                <span class="font-mono text-right whitespace-nowrap">
                  <span class="text-warn">{o.metric.show(o.value)}</span>
                  <span class="text-ink3"> / {o.metric.show(o.median)}</span>
                </span>
              </button>
            )}
          </For>
        </div>
      </Show>
    </Card>
  );
}

export function Patterns(): JSX.Element {
  const [list] = createResource(() => source.sessions());
  const [skills] = createResource(() => source.skills());
  const shown = createMemo(() =>
    (list() ?? []).filter((s) => visible(s, showcase())),
  );
  const cold = createMemo(() => {
    const turns = shown().reduce((a, s) => a + s.turns, 0);
    return pct(
      shown().reduce((a, s) => a + s.cold_turns, 0),
      turns,
    );
  });
  return (
    <div class="h-full overflow-y-auto px-7 pt-[22px] pb-7 max-[600px]:px-4 max-[600px]:pt-4 grid gap-4 content-start">
      <Switch>
        <Match when={list.error !== undefined}>
          <Failure error={errorOf(list)} />
        </Match>
        <Match when={list.loading}>
          <Loading what="sessions" />
        </Match>
        <Match when={true}>
          <Head
            crumb="patterns"
            title={`Patterns across ${String(shown().length)} sessions`}
            figs={<>
              <Fig
                label="median peak context"
                value={tok(median(shown().map((s) => s.peak_context)))}
              />
              <Fig
                label="median active time"
                value={dur(median(shown().map((s) => s.active_ms)))}
              />
              <Fig
                label="median turns before a skill"
                value={n(
                  median(
                    shown().flatMap((s) =>
                      s.turns_before_first_skill === null
                        ? []
                        : [s.turns_before_first_skill],
                    ),
                  ),
                )}
              />
              <Fig label="turns read with a cold cache" value={cold()} />
              <Fig
                label="sessions with no skill"
                value={String(
                  shown().filter((s) => s.touched.length === 0).length,
                )}
              />
            </>}
          >
            Where skills changed a session's reach, which models the router really used, and the sessions that cost far more than the rest.
          </Head>
          <Skills list={shown()} skills={skills()?.skills ?? []} />
          <div class="grid grid-cols-2 gap-4 items-start max-[1200px]:grid-cols-1">
            <Models list={shown()} />
            <Outliers list={shown()} />
          </div>
        </Match>
      </Switch>
    </div>
  );
}
