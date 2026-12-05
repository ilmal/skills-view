// Where data comes from: the server's JSON API (live and the public demo), or
// a snapshot bundled into the page (the Claude Design artifact). Every
// response is validated against the contract generated from the Rust types
// before the UI sees it.
import {
  parseCallDetail,
  parseContext,
  parseFindings,
  parseMeta,
  parseRuns,
  parseSession,
  parseSessionList,
  parseSkills,
  parseText,
  parseUsage
} from '../gen/guards.ts';
import type {CallDetail, Context, Findings, Meta, Runs, Session, SessionList, Skills, Usage} from '../gen/types.ts';

export interface Source {
  /** Reads live data (vs. a fixed snapshot). */
  readonly live: boolean;
  meta(): Promise<Meta>;
  skills(): Promise<Skills>;
  context(): Promise<Context>;
  usage(): Promise<Usage>;
  sessions(): Promise<SessionList>;
  session(id: string, agent: string): Promise<Session>;
  /** Null when the detail is not available (snapshot without it). */
  call(id: string, call: string, agent: string): Promise<CallDetail | null>;
  injection(id: string, idx: number): Promise<string | null>;
  /** Findings from the analysis store, optionally only those citing one session. */
  findings(trace: string): Promise<Findings>;
  /** Agent runs, newest first. */
  runs(): Promise<Runs>;
}

async function get(path: string, q: Readonly<Record<string, string>> = {}): Promise<unknown> {
  const qs = new URLSearchParams(Object.entries(q).filter(([, v]) => v !== '')).toString();
  const res = await fetch(`api/${path}${qs === '' ? '' : `?${qs}`}`, {headers: {accept: 'application/json'}});
  if (!res.ok) throw new Error(`${path}: ${String(res.status)} ${await res.text()}`);
  const body: unknown = await res.json();
  return body;
}

const http: Source = {
  live: true,
  meta: async () => parseMeta(await get('meta')),
  skills: async () => parseSkills(await get('skills')),
  context: async () => parseContext(await get('context')),
  usage: async () => parseUsage(await get('usage')),
  sessions: async () => parseSessionList(await get('v2/sessions', {limit: '120'})),
  session: async (id, agent) => parseSession(await get('v2/session', {id, agent})),
  call: async (id, call, agent) => parseCallDetail(await get('v2/call', {id, call, agent})),
  injection: async (id, idx) => parseText(await get('v2/injection', {id, idx: String(idx)})),
  findings: async (trace) => parseFindings(await get('v2/findings', {trace})),
  runs: async () => parseRuns(await get('v2/runs', {limit: '100'}))
};

function field(o: unknown, k: string): unknown {
  return typeof o === 'object' && o !== null && !Array.isArray(o) ? (Object.entries(o).find(([key]) => key === k)?.[1]) : undefined;
}

/** A snapshot bundled into the page: `<script type="application/json" id="snapshot">`. */
function snapshot(raw: unknown): Source {
  const sessions = parseSessionList(field(raw, 'sessions'));
  const full = field(raw, 'session');
  const calls = field(raw, 'calls');
  return {
    live: false,
    meta: () => Promise.resolve(parseMeta(field(raw, 'meta'))),
    skills: () => Promise.resolve(parseSkills(field(raw, 'skills'))),
    context: () => Promise.resolve(parseContext(field(raw, 'context'))),
    usage: () => Promise.resolve(parseUsage(field(raw, 'usage'))),
    sessions: () => Promise.resolve(sessions),
    session: (id, agent) => {
      const s = field(full, agent === '' ? id : `${id}/${agent}`);
      return s === undefined ? Promise.reject(new Error('This session is not in the snapshot.')) : Promise.resolve(parseSession(s));
    },
    call: (id, call, agent) => {
      const c = field(calls, `${id}/${agent}/${call}`);
      return Promise.resolve(c === undefined ? null : parseCallDetail(c));
    },
    injection: () => Promise.resolve(null),
    findings: (trace) => {
      const all = parseFindings(field(raw, 'findings') ?? []);
      return Promise.resolve(trace === '' ? all : all.filter((f) => f.evidence.some((e) => e.trace === trace)));
    },
    runs: () => Promise.resolve(parseRuns(field(raw, 'runs') ?? []))
  };
}

function pick(): Source {
  const el = document.getElementById('snapshot');
  if (el?.textContent) {
    const raw: unknown = JSON.parse(el.textContent);
    return snapshot(raw);
  }
  return http;
}

/** The data source for this page. */
export const source: Source = pick();
