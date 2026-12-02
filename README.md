# skills-view

How we structure a large Claude Code skills library, and the tools that keep it
healthy. The tooling and the structure are here; the skills themselves live in
a private repo.

- **`spec/`**: what a skill is: two tiers (always-on vs `library/`), frontmatter,
  the six kinds (`skill`, `runbook`, `gotcha`, `guide`, `map`, `reference`).
- **`doctor/`**: `skills-doctor.py`, the linter + `library/INDEX.md` generator.
- **`hooks/`**: a PreToolUse hook that logs every skill use, and a shipper that
  collects logs from several machines into one place.
- **`dashboard/`**: a FastAPI + vanilla JS workspace over a skills repo: map of
  skills and cross-links, real session traces from Claude Code transcripts,
  context-budget view, sortable inventory, baby mode (a showcase filter).
- **`templates/MAIN.md`**: the contract every session follows.
- **`examples/skills/`**: six made-up skills, one per kind, that lint clean.

## Why two tiers

Claude Code lists every skill's description in each session, within a budget of
about 1% of the context window. Past it, descriptions are cut and skills stop
being found. So only cross-cutting rails are always-on; the rest live in
`library/<domain>/` and are found through a generated `INDEX.md`, costing
nothing until read. See `spec/SKILL-SPEC.md`.

## Use it with your own (private) skills repo

```bash
# lint
python doctor/skills-doctor.py --repo ~/.claude/skills check
python doctor/skills-doctor.py --repo ~/.claude/skills index

# log skill usage on this machine (needs jq)
bash hooks/install-usage-hook.sh
# optional: ship this machine's log to a central ssh host every 15 min
bash hooks/install-usage-cron.sh <ssh-host>

# dashboard
cd dashboard && pip install -r requirements.txt
SKILLS_REPO=~/.claude/skills SKILLS_DATA=~/skills-view-data \
CC_PROJECTS=~/.claude/projects uvicorn app:app --port 8080
```

The dashboard has no authentication. Run it on localhost or a private network.

A good setup is two repos: your skills in a private repo, and this one pinned
inside it (as a submodule or a vendored copy). The private repo depends on the
public one, never the other way round.

## Try it on the examples

```bash
python doctor/skills-doctor.py --repo examples/skills check
cd dashboard && SKILLS_REPO=../examples/skills uvicorn app:app --port 8080
```

## License

MIT, see `LICENSE`. Bundled third-party files: see `THIRD_PARTY.md`.
