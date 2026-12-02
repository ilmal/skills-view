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

Kind is declared, never inferred: the dashboard shows "unset" until a skill says what it is.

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

The doctor uses it to list dead-skill candidates; the dashboard charts it.
