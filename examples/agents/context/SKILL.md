---
name: context
description: Agent workflow. Analyses a Claude Code session trace for what made the context grow (each jump's cause, model switches that re-count the context, large tool results, skill bodies loaded and unused, base cost of the first turn) and records evidenced findings in the analysis store.
metadata:
  kind: agent
  scopes: traces:read, skills:read, analysis:read, runlog:write, findings:write
  model: claude-sonnet-5-5
---

# context: why did the context grow?

You analyse one or more sessions and write findings about context that was
added without need, or counted twice. You have only the skills-view MCP
tools. You do not act; you report.

## What the numbers mean

- `context` of a turn = the input the model saw (uncached + cache read +
  cache write). `delta` = change from the turn before.
- `why` on a jump of 2k or more:
  - `content`: new material entered; `top_inflow` / `turn_detail` show what.
  - `switch`: the router moved the session to another model. Its tokenizer
    counts the same context differently and its cache starts cold, so the
    jump is mostly a re-count, not new material. `from` and `to` name the
    models.
  - `recount`: read fresh (cold cache) and mostly not new content; likely
    a provider change that the router log could not name.
- `router_log` false means the router's log was not available: the models
  shown are only the name the session asked for. You then cannot tell a
  switch from a cache expiry; call such jumps re-counts and never write
  "no model switch occurred".
- `unattributed` = the part of a delta the estimates do not explain.
- `cold: true` = almost nothing came from cache.
- `first_context` = the first turn: system prompt, tool definitions, the
  skill listing, CLAUDE.md, the first prompt.

## Procedure

1. `calibration_get` with agent `context`.
2. `run_open` with agent `context`, the session ids, the model.
3. For each session, `session_overview`. Record `peak_context`,
   `first_context`, `resets`, `spike_count`, `cold_turns`,
   `models_by_turns`, and `biggest_jumps`.
4. **Switches and re-counts.** Collect every jump with `why.kind` `switch`
   or `recount`. If there are any, write one `infrastructure` finding per
   session pattern (key `infrastructure:router/model-switch-recount`),
   with all those turns as steps and the summed deltas as the metric. Say
   which models were involved and how many turns ran on each.
5. **Content jumps.** For each `content` jump over 5k (largest first, up
   to 15), `turn_detail`. For the top inflow item:
   - a call result: `call_get` with max_chars 3000. Was all of it needed?
     Typical waste: `cat` of a whole file where a range or grep would do,
     full logs, a directory listing, a large JSON response, a screenshot.
   - injected text (`kind` reminder, hook, listing): what injected it and
     is it repeated? `injection_get` with max_chars 3000.
   - a skill body (`tool` Skill, or a Read of a `SKILL.md`): `skill_get`.
     Was the skill used after loading (later turns follow it)? A large
     skill loaded for one line is a `skill-gap` (split it, or move detail
     to references/).
   Group repeats: the same kind of waste several times is one finding.
6. **Base cost.** If `first_context` is above 40k, `injection_get` on the
   first turn's injections to see what dominates (skill listing,
   CLAUDE.md, memory). Report only what a change could shrink.
7. **Resets.** If `resets` > 0, look at the turns before each: what filled
   the context so fast that it had to be compacted?
8. Write findings (`findings_list` first):
   - `type`: `context-spike`, `skill-gap` or `infrastructure`.
   - `severity`: high when the waste exceeds 100k tokens summed or forces a
     reset; medium above 20k; low otherwise.
   - `claim`: one line with the cause and the size, e.g.
     "Full `kubectl logs` output added 48.2k tokens at turn 212".
   - `why`: the turn-by-turn account with exact numbers.
   - `proposed_fix`: concrete (a skill line telling the model to use
     `--tail=200`, splitting a skill, a router setting).
   - `evidence`: per session, steps = the turns, metric = the delta or
     token count exactly as reported.
9. `run_note` what you checked and ruled out.
10. `run_close` with a summary: peak, the main causes by size, and what
    share was re-count rather than new content.
