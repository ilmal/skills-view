# Skill spec

A skill is a folder with a `SKILL.md` and, optionally, a `references/` folder.
`skills-doctor` enforces everything below.

## Layout: two tiers

```
<repo>/
├── MAIN.md                      the contract every session follows (see templates/MAIN.md)
├── <skill>/SKILL.md             always-on tier: listed in every session
└── library/
    ├── INDEX.md                 generated: one line per library skill + its path
    └── <domain>/<skill>/SKILL.md   library tier: NOT listed; found via INDEX.md and Read
```

Why two tiers: Claude Code lists every installed skill's description in each
session, and that listing has a budget (about 1% of the context window, ~2,000
tokens on 200k). Past the budget, descriptions get cut and skills stop being
found. Keep only cross-cutting rails always-on; everything domain-specific goes
in `library/<domain>/`, where it costs nothing until it is read.

## Frontmatter

```yaml
---
name: deploy-runbook          # required, matches the folder name
description: >-               # required, <= 1000 chars (hard cap 1536)
  What it covers + when to use it. This text is all the model sees
  before deciding to open the skill.
metadata:
  kind: runbook               # required: one of the six kinds below
  status: active              # optional: active (default) | stale
created: 2026-11-30           # created: or updated: required
updated: 2026-11-30           # warned when older than 180 days
---
```

`kind` and `status` live under `metadata:` because Anthropic's skill validator
rejects unknown top-level keys.

## Kinds

| kind | what it is | example |
|---|---|---|
| `skill` | a task Claude runs end to end | deploy-checklist |
| `runbook` | diagnose or fix a known problem shape | deploy-runbook |
| `gotcha` | project-specific traps | webapp-gotchas |
| `guide` | practice that applies across projects | code-review-guide |
| `map` | how a system, machine or repo is wired | api-gateway-map |
| `reference` | a domain knowledge base to look things up in | http-status-reference |

Kind is declared, never inferred: the workspace shows "unset" until a skill says what it is.

## Body rules (warnings)

- Under 500 lines; long bodies need numbered steps.
- If there is a `references/` folder, the body flags what must be read first
  with a marker (`⚠`, `READ FIRST`, `CRITICAL`, …). References are opened only
  when the current step needs them: everything read stays in context.
- No secret-shaped strings (keys, tokens, private keys) anywhere in the folder.
  Files that legitimately quote one go in `.secrets-scan-exempts`.

## Usage log

`hooks/skill-usage-log.sh` appends one TSV line per Skill tool call and per
Read of a library `SKILL.md`:

```
<utc ts>  <host>  <session id prefix>  <invoke|read-library>  <skill name>
```

The doctor uses it to list dead-skill candidates; the workspace charts it.

## Analysis agents (`kind: agent`)

An agent is a read-only workflow that analyses session traces and records
findings. Agents live in `agents/<name>/SKILL.md`, outside `library/`, so they
are never listed to a working session. Two examples are in
[`examples/agents/`](../examples/agents/).

```yaml
---
name: context
description: Agent workflow. What made the context grow …
metadata:
  kind: agent
  scopes: traces:read, skills:read, analysis:read, runlog:write, findings:write
  model: claude-sonnet-5-5
---
```

Least privilege is the foundation:

- `skills-view-mcp analyze --agent <name>` mints a short-lived ed25519 token
  carrying exactly the agent's declared `scopes`, and starts `claude -p` with
  no built-in tools and only the skills-view MCP server. The agent cannot read
  files, run commands or hold git credentials.
- `tools/list` shows only the tools the token's scopes allow; others answer
  "unknown tool". `traces:read-raw` and `calibration:write` are user-only and
  cannot be minted for an agent.
- Every write is validated against closed schemas (unknown fields rejected),
  passed through secret and personal-data redaction, and needs an open run
  owned by the token's subject. Evidence must point at turns that exist in a
  session the run covers.

| scope | allows |
|---|---|
| `skills:read` | skill metadata and bodies |
| `traces:read` | session overviews, turns, calls (redacted) |
| `traces:read-raw` | unredacted injections (user only) |
| `analysis:read` | findings, runs, calibration |
| `runlog:write` | open, note and close its own run |
| `findings:write` | create findings, edit their body, add evidence |
| `findings:status` | set `open`, `rejected` or `duplicate` (never `accepted`/`fixed`) |
| `calibration:write` | record judgements of an agent's findings (user only) |

The server is the only writer of `analysis/` in the skills repo:

```
analysis/runs/YYYY/MM/<run>.md     one per run: notes, writes, summary
analysis/findings/f-<12 hex>.md    claim, why, proposed fix, evidence, history
analysis/calibration/<agent>.md    the user's verdicts, read by the agent next run
```

Each file is a `---json` front block (the record) followed by a rendered
Markdown view. Provenance (who, which run, when, which skills commit) is
stamped by the server and cannot be written by an agent. A run is committed
once, when it closes, touching only `analysis/`, with `Run:` and `By:`
trailers; if the commit fails the run stays open. Commits can be SSH-signed
(`ANALYSIS_SIGNING_KEY`), and a pre-push hook in the skills repo can
refuse pushes that touch anything else.
