# skills-view

**See what your Claude Code agents actually know.** skills-view maps a
`~/.claude/skills` folder: which entries are tasks and which are knowledge,
what the always-on listing costs in context, and how real sessions walked
through it.

**[Live demo](https://skills-view.ilmal.se/demo)** · [Write-up](https://skills-view.ilmal.se)

![The map view on the demo library: skills as squares, knowledge as circles, cross-links dashed](docs/map.png)

## What you get

| Part | What it does |
|---|---|
| [`server/`](server) | The workspace over your skills folder, a Rust server that renders every page. **Map**: every entry and reference file as a tree, with cross-links. **Traces**: real sessions rebuilt from Claude Code transcripts, replayable step by step. **Context**: what the always-on listing costs against its budget. **Inventory**: a sortable table with lint checks. |
| [`server/src/bin/doctor.rs`](server/src/bin/doctor.rs) | skills-doctor, a linter for a skills repo (frontmatter, kinds, size rules, secret-shaped strings, stale dates) and the generator for `library/INDEX.md`. |
| [`hooks/`](hooks) | A `PreToolUse` hook that logs every skill use, and a shipper that gathers logs from several machines. |
| [`spec/`](spec/SKILL-SPEC.md) | The structure: two tiers, the frontmatter, and six kinds of entry. |
| [`templates/MAIN.md`](templates/MAIN.md) | A contract that tells every session how to use the skills. |
| [`examples/skills/`](examples/skills) | Six made-up skills, one per kind, that lint clean. |

Everything reads your files and transcripts locally. Nothing is sent anywhere.

## The ideas behind it

**Most skills aren't skills.** Only a few entries are tasks you ask Claude to
run. The rest is knowledge the agent reads: how a system is wired, a project's
traps, how to diagnose a known failure. Each entry declares which one it is in
its frontmatter, and nothing is guessed:

| `metadata.kind` | Meaning |
|---|---|
| `skill` | A task Claude runs end to end |
| `runbook` | Diagnose or fix a known problem shape |
| `gotcha` | Project-specific traps |
| `guide` | Practice that applies across projects |
| `map` | How a system, machine or repo is wired |
| `reference` | A domain knowledge base to look things up in |

**Listing costs context in every session.** Claude Code puts every installed
skill's description into each session, within a budget of about 1% of the
context window (~2,000 tokens on 200k). Past it, descriptions get cut and
skills stop being found. So keep only cross-cutting rails always-on, and move
the rest to `library/<domain>/`. A library skill costs nothing until it is read,
and the agent finds it through the generated `library/INDEX.md`.

```
~/.claude/skills/
├── MAIN.md                        how every session uses the skills
├── deploy-checklist/SKILL.md      always-on: listed in every session
└── library/
    ├── INDEX.md                   generated, one line per library skill
    └── web/deploy-runbook/
        ├── SKILL.md               library: read only when needed
        └── references/            deeper detail, opened by a step that needs it
```

The full rules are in [`spec/SKILL-SPEC.md`](spec/SKILL-SPEC.md).

## Quick start

Needs Rust 1.100 or newer and Node 22 (Node only builds the CSS and the small
browser script). Try it on the bundled examples:

```bash
git clone https://github.com/ilmal/skills-view && cd skills-view
npm ci && npm run build                     # web/dist: CSS, script, fonts
cd server
cargo run --release --bin skills-doctor -- --repo ../examples/skills check
SKILLS_REPO=../examples/skills WEB_DIR=../web/dist BIND=127.0.0.1:8080 \
  cargo run --release --bin skills-view-server
# open http://127.0.0.1:8080
```

Then on your own folder:

```bash
# 1. lint, and generate library/INDEX.md
skills-doctor --repo ~/.claude/skills check
skills-doctor --repo ~/.claude/skills index

# 2. log skill usage on each machine (needs jq)
bash hooks/install-usage-hook.sh
bash hooks/install-usage-cron.sh <ssh-host>   # optional: gather logs on one host

# 3. run the workspace
SKILLS_REPO=~/.claude/skills SKILLS_DATA=~/skills-view-data \
CC_PROJECTS=~/.claude/projects WEB_DIR=web/dist skills-view-server
```

Or with Docker. One Dockerfile builds two images:

```bash
docker build --target server -t skills-view-server .   # the workspace; mount your folders
docker build --target demo   -t skills-view-demo   .   # landing page + demo, reads no host data
```

Mounts for the server image are in [`deploy/k8s-example.yaml`](deploy/k8s-example.yaml).
The workspace has no login. Run it on localhost or a private network.

### Settings

| Variable | Purpose |
|---|---|
| `SKILLS_REPO` | The skills folder (read-only). Required. |
| `SKILLS_DATA` | Holds `usage.log` (from the hooks) and `showcase.json` (the baby-mode list). |
| `CC_PROJECTS` | A Claude Code `~/.claude/projects` folder; traces are rebuilt from it. |
| `CCR_LOG_DIR` | Optional: a [claude-code-router](https://github.com/musistudio/claude-code-router) data dir, for real context size per model call. |
| `TRACE_HOST` | Label for the machine the transcripts come from (default: hostname). |
| `WEB_DIR` | The built assets (default `web/dist`). |
| `BIND` | Listen address (default `0.0.0.0:8080`). |

**Baby mode** (press `B`) shows only the skills listed in `showcase.json` and
hides session prompts, so you can show the workspace to someone. It is a
display filter, not access control, and it is kept in a cookie.

## Keeping your skills private

This repo holds only the tooling. A setup that works well:

- Your skills live in a **private** repo, synced between machines with git.
- That repo pins this one as a submodule or a vendored copy. The private repo
  depends on the public one, never the reverse.
- Don't encrypt skills inside a public repo: file names, folder structure and
  history still leak.

## Repository layout

```
server/src/            the Rust crate
  types.rs api.rs      branded primitives and every API shape
  repo.rs catalog.rs   reading the skills folder and the usage log
  transcripts.rs       rebuilding sessions from Claude Code transcripts
  gateway.rs           context size per call from the router's log
  doctor.rs            lint rules (bin/doctor.rs is the CLI)
  view/                the server-rendered workspace and landing page
  bin/server.rs        the private workspace + JSON API on live data
  bin/demo.rs          the public site: landing + demo on embedded data
web/src/app.css        Tailwind theme tokens
web/src/client/        the browser script (strict TypeScript)
web/demo/              the demo snapshot, compiled into the demo binary
hooks/                 usage hook, installers, shipper (shell)
spec/  templates/  examples/  deploy/  docs/
```

## How it is built

The server does the work. Rust reads the files, computes the map layout,
highlights, treemaps, growth charts and trace replays, and renders HTML with
[maud](https://maud.lambda.xyz), which escapes all data. All state lives in
the URL, so every view, selection and trace step is a link. The browser
script (13 KB) only pans and zooms the map, shows tooltips, plays traces and
swaps page regions after a click so navigation feels instant. With it
disabled, every link still works.

- **Branded types end to end.** Skill names, paths, session ids, token
  counts and timestamps are distinct newtypes (`SkillName`, `RelPath`,
  `TokenCount`, …) with private fields. A value gets its brand only by being
  parsed at a boundary: a file, the environment, a URL, a JSON body.
- **Strict lints.** `unsafe` is forbidden; clippy runs pedantic with
  warnings as errors, and denies `unwrap`, `expect`, `panic`, slice indexing
  and `as` casts. The TypeScript runs with every strict flag
  (`exactOptionalPropertyTypes`, `noUncheckedIndexedAccess`, …) and
  `strictTypeChecked` ESLint with no type assertions and no `innerHTML`.
- **No hand-written CSS.** Templates use Tailwind utilities; `app.css` holds
  only the theme tokens and a few SVG rules.
- **The public site cannot read your data.** The demo binary has no code
  path to the environment's skills folder, transcripts or logs; its only
  data is the snapshot compiled into it.
- **The hooks stay shell scripts.** The usage hook runs before every Read
  call, so it has to start in milliseconds.

`cargo fmt --check && cargo clippy --all-targets && cargo test` in `server/`,
and `npm run verify` at the root, are what CI runs.

## License

MIT. Bundled third-party files are listed in [`THIRD_PARTY.md`](THIRD_PARTY.md).
