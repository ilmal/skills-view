// Display names and colours for context categories, tool kinds and origins.
import type {Category, Lane, Origin, ToolKind} from '../gen/types.ts';

export const CATEGORY: Readonly<Record<Category, {label: string; color: string}>> = {
  prompt: {label: 'Your prompts', color: 'var(--color-c-prompt)'},
  injected: {label: 'Injected (reminders, hooks)', color: 'var(--color-c-injected)'},
  output: {label: 'Model output', color: 'var(--color-c-output)'},
  summary: {label: 'Compaction summary', color: 'var(--color-c-summary)'},
  skills: {label: 'Skills', color: 'var(--color-c-skills)'},
  memory: {label: 'Memory files', color: 'var(--color-c-memory)'},
  read: {label: 'File reads', color: 'var(--color-c-read)'},
  search: {label: 'Search results', color: 'var(--color-c-search)'},
  shell: {label: 'Shell output', color: 'var(--color-c-shell)'},
  edit: {label: 'Edits', color: 'var(--color-c-edit)'},
  web: {label: 'Web', color: 'var(--color-c-web)'},
  mcp: {label: 'MCP tools', color: 'var(--color-c-mcp)'},
  agent: {label: 'Subagent reports', color: 'var(--color-c-agent)'},
  plan: {label: 'Plans & todos', color: 'var(--color-c-plan)'},
  other: {label: 'Other tools', color: 'var(--color-c-other)'}
};

/** Stacking order, bottom to top: what stays longest at the bottom. */
export const STACK: readonly Category[] = [
  'summary', 'prompt', 'injected', 'skills', 'memory', 'read', 'search', 'shell', 'web', 'mcp', 'agent', 'edit', 'plan', 'other', 'output'
];

export const KIND_COLOR: Readonly<Record<ToolKind, string>> = {
  read: 'var(--color-c-read)',
  search: 'var(--color-c-search)',
  shell: 'var(--color-c-shell)',
  edit: 'var(--color-c-edit)',
  web: 'var(--color-c-web)',
  skill: 'var(--color-c-skills)',
  agent: 'var(--color-c-agent)',
  mcp: 'var(--color-c-mcp)',
  plan: 'var(--color-c-plan)',
  other: 'var(--color-c-other)'
};

export const ORIGIN: Readonly<Record<Origin, {label: string; color: string}>> = {
  skills_repo: {label: 'Skills repo', color: 'var(--color-c-skills)'},
  memory: {label: 'Memory', color: 'var(--color-c-memory)'},
  project: {label: 'Project files', color: 'var(--color-c-read)'},
  web: {label: 'Web', color: 'var(--color-c-web)'},
  mcp: {label: 'MCP', color: 'var(--color-c-mcp)'},
  shell: {label: 'Shell', color: 'var(--color-c-shell)'},
  subagent: {label: 'Subagent', color: 'var(--color-c-agent)'}
};

export const LANE: Readonly<Record<Lane, {label: string; color: string}>> = {
  model: {label: 'Model', color: 'var(--color-c-output)'},
  tool: {label: 'Tools', color: 'var(--color-c-shell)'},
  user: {label: 'Waiting on you', color: 'var(--color-c-prompt)'},
  idle: {label: 'Idle (>30 min)', color: 'var(--color-c-other)'}
};
