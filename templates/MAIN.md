# MAIN: the skills knowledge base, and how to use it

<!-- Template. Copy to the root of your skills repo and point CLAUDE.md at it. -->

`~/.claude/skills/` is your primary knowledge base. Each folder is a skill: a
`SKILL.md` with frontmatter plus optional `references/`. See spec/SKILL-SPEC.md.

## 1. Read skills first, before acting

- Scan the listed (always-on) skills for anything matching the task's tools,
  services, repos or machines. Match loosely.
- Nothing listed matches? Read `library/INDEX.md`, pick the skill, Read its
  `SKILL.md` directly. Library skills are used by Read, not the Skill tool.
- Open `references/` files only when the current step needs them.
- Prefer a skill's documented facts over your own memory.
- The working directory sets the session's scope: in a project folder, don't
  pull in skills for unrelated systems because a keyword matched.

## 2. Keep the skills improving

- Learned something a future session would need (a host, a trap, a fix)? Add it
  to the matching skill, or create one in `library/<domain>/`.
- Every new skill declares `metadata.kind` and a `created:` date.
- Only a truly cross-cutting rail goes in the always-on tier; it costs listing
  budget in every session.
- Run `skills-doctor check` after editing; fix errors, read warnings.

## 3. Never store

- Secrets. Reference where a secret lives, never its value.
