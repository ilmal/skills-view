#!/usr/bin/env python3
"""skills-doctor — structure/health report + library INDEX generator for the skills repo.

Usage:
  skills-doctor.py [--repo PATH] check [--central]   # full report
  skills-doctor.py [--repo PATH] index               # regenerate library/INDEX.md

--repo defaults to $SKILLS_REPO, then the current directory.
--central also reads the aggregated usage log from $SKILLS_USAGE_HUB over ssh
(the host that usage-ship.sh ships to).

Report-only: it never edits skills (index writes only library/INDEX.md).
"""
import argparse
import datetime as dt
import re
import subprocess
import sys
from pathlib import Path

import os

REPO = LIB = PAPERCUTS = EXEMPTS_FILE = None  # set by set_repo()
STALE_DAYS = 180
BUDGET_TOKENS = 2000  # 1% of a 200k window (skillListingBudgetFraction default 0.01)
DEAD_DAYS_NOTE = "~90 days of zero uses = prune candidate (nudge only, never auto-remove)"

SECRET_PATTERNS = [
    (r"AKIA[0-9A-Z]{16}", "AWS key"),
    (r"ghp_[A-Za-z0-9]{20,}", "GitHub PAT"),
    (r"github_pat_[A-Za-z0-9_]{20,}", "GitHub fine-grained PAT"),
    (r"xox[abp]-[A-Za-z0-9-]{10,}", "Slack token"),
    (r"sk-[A-Za-z0-9_]{20,}", "sk- key"),
    (r"-----BEGIN [A-Z ]*PRIVATE KEY-----", "private key"),
]
LANDMINE = re.compile(r"⚠|CRITICAL|HARD GATE|PROD|READ FIRST|READ BEFORE", re.I)
NUMSTEP = re.compile(r"^\s*(?:\d+\.|[-*]\s\*\*)", re.M)
SCAN_SUFFIXES = {".md", ".sh", ".py", ".json", ".yaml", ".yml", ".txt"}


# metadata.kind: skill = a task Claude runs end to end; runbook = diagnose/fix a known
# ticket shape; gotcha = project traps; guide = cross-project practice; map = how a
# system/machine/repo is wired; reference = a domain knowledge base.
KINDS = {"skill", "runbook", "gotcha", "guide", "map", "reference"}


def iter_skills():
    for d in sorted(REPO.iterdir()):
        if (d.is_dir() and not d.name.startswith((".", "_"))
                and d.name != "library" and (d / "SKILL.md").exists()):
            yield ("always-on", "", d)
    if LIB.is_dir():
        for dom in sorted(p for p in LIB.iterdir() if p.is_dir()):
            for d in sorted(dom.iterdir()):
                if d.is_dir() and (d / "SKILL.md").exists():
                    yield ("library", dom.name, d)


def parse_skill(d):
    text = (d / "SKILL.md").read_text(errors="replace")
    fm, body = {}, text
    m = re.match(r"^---\s*\n(.*?)\n---\s*\n", text, re.S)
    if m:
        lines = m.group(1).splitlines()
        i = 0
        while i < len(lines):
            kv = re.match(r"^([A-Za-z_-]+):\s*(.*)$", lines[i])
            if not kv:
                i += 1
                continue
            key, val = kv.group(1).lower(), kv.group(2).strip()
            i += 1
            if val in (">", ">-", "|", "|-", ">+", "|+"):
                buf = []
                while i < len(lines) and (lines[i].startswith((" ", "\t")) or lines[i].strip() == ""):
                    buf.append(lines[i].strip())
                    i += 1
                val = " ".join(b for b in buf if b)
            elif val == "":
                sub = {}
                while i < len(lines) and lines[i].startswith((" ", "\t")):
                    kv2 = re.match(r"^\s+([A-Za-z_-]+):\s*(.*)$", lines[i])
                    if kv2:
                        sub[kv2.group(1).lower()] = kv2.group(2).strip().strip("'\"")
                    i += 1
                if sub:
                    fm[key] = sub
                    continue
            fm[key] = val.strip("'\"")
        body = text[m.end():]
    return fm, body


def usage_names(central):
    names = set()
    local = Path.home() / ".claude" / "skill-usage.local.log"
    if local.exists():
        names |= {l.split("\t")[-1] for l in local.read_text().splitlines() if "\t" in l}
    hub = os.environ.get("SKILLS_USAGE_HUB")
    if central and not hub:
        print("[note] --central needs SKILLS_USAGE_HUB (ssh host); local-machine view only")
    elif central:
        try:
            out = subprocess.run(
                ["ssh", "-o", "BatchMode=yes", "-o", "ConnectTimeout=8", hub,
                 "cat ~/.claude/skill-usage.log"],
                capture_output=True, text=True, timeout=25)
            names |= {l.split("\t")[-1] for l in out.stdout.splitlines() if "\t" in l}
        except Exception:
            print("[note] --central fetch failed; local-machine view only")
    return names


def papercut_counts():
    counts, cur = {}, None
    if not PAPERCUTS.exists():
        return counts
    for line in PAPERCUTS.read_text().splitlines():
        h = re.match(r"^##\s+(.+)$", line)
        if h:
            cur = h.group(1).strip()
            counts.setdefault(cur, 0)
        elif line.startswith("- [ ]") and cur:
            counts[cur] += 1
    return counts


def scan_exempts():
    # One repo-relative path per line; '# comments' allowed. For files that
    # legitimately QUOTE secret-shaped strings (course notes, regex lessons).
    if not EXEMPTS_FILE.exists():
        return set()
    return {l.strip() for l in EXEMPTS_FILE.read_text().splitlines()
            if l.strip() and not l.strip().startswith("#")}


def cmd_check(central):
    today = dt.date.today()
    E = W = 0
    findings = []
    all_skills = list(iter_skills())
    n_ao = sum(1 for t, _, _ in all_skills if t == "always-on")
    n_lib = len(all_skills) - n_ao
    desc_chars = 0
    used = usage_names(central)
    exempts = scan_exempts()
    dead = []
    for tier, _dom, d in all_skills:
        name = d.name
        fm, body = parse_skill(d)
        desc = fm.get("description", "")
        if tier == "always-on":
            desc_chars += len(desc)
        if not fm.get("name") or not desc:
            findings.append(("ERROR", name, "missing/invalid frontmatter (name/description)")); E += 1
        meta = fm.get("metadata") if isinstance(fm.get("metadata"), dict) else {}
        if meta.get("kind") not in KINDS:
            findings.append(("WARN", name, f"metadata.kind missing or not one of {'|'.join(sorted(KINDS))}")); W += 1
        if meta.get("status") not in (None, "active", "stale"):
            findings.append(("WARN", name, "metadata.status must be active or stale")); W += 1
        if len(desc) > 1000:
            findings.append(("WARN", name, f"description {len(desc)} chars (>1000, hard cap 1536)")); W += 1
        nbody = body.count("\n")
        if nbody > 500:
            findings.append(("WARN", name, f"SKILL.md body {nbody} lines (>500)")); W += 1
        if nbody > 100 and not NUMSTEP.search(body):
            findings.append(("WARN", name, "long body but no numbered steps")); W += 1
        upd, cre = fm.get("updated"), fm.get("created")
        if not upd and not cre:
            findings.append(("WARN", name, "no created:/updated: dates in frontmatter")); W += 1
        elif upd:
            try:
                age = (today - dt.date.fromisoformat(upd[:10])).days
                if age > STALE_DAYS:
                    findings.append(("WARN", name, f"stale updated: {upd} ({age}d)")); W += 1
            except ValueError:
                findings.append(("WARN", name, f"unparseable updated: {upd}")); W += 1
        if (d / "references").is_dir() and not LANDMINE.search(body):
            findings.append(("WARN", name, "has references/ but no landmine marker in body")); W += 1
        for f in d.rglob("*"):
            if f.is_file() and f.suffix in SCAN_SUFFIXES:
                if str(f.relative_to(REPO)) in exempts:
                    continue
                try:
                    t = f.read_text(errors="ignore")
                except Exception:
                    continue
                for pat, label in SECRET_PATTERNS:
                    m = re.search(pat, t)
                    if m:
                        findings.append(("ERROR", name, f"{label} in {f.relative_to(d)}: {m.group(0)[:10]}…")); E += 1
        if used and name not in used:
            dead.append(name)
    print(f"== skills-doctor {today.isoformat()} ==")
    print(f"Always-on tier: {n_ao} skills, descriptions ≈{desc_chars} chars ≈{desc_chars // 4} est. tokens "
          f"(session listing budget ≈{BUDGET_TOKENS} tokens)")
    print(f"Library tier: {n_lib} skills under library/")
    for lvl, name, msg in findings:
        print(f"[{lvl}] {name}: {msg}")
    if not used:
        print("Usage: no data yet (install hooks/; the dead-skill list needs a few weeks of logs)")
    elif dead:
        show = ", ".join(sorted(dead)[:15]) + (" …" if len(dead) > 15 else "")
        print(f"Dead-skill candidates (0 logged uses): {len(dead)} → {show}")
        print(f"  ({DEAD_DAYS_NOTE})")
    pc = papercut_counts()
    if pc:
        top = ", ".join(f"{k}:{v}" for k, v in sorted(pc.items(), key=lambda x: -x[1])[:5])
        print(f"Papercuts open: {sum(pc.values())} ({top})")
    print(f"Summary: {E} errors, {W} warnings")
    return 0 if E == 0 else 1


def cmd_index(relative=False):
    LIB.mkdir(exist_ok=True)
    lines = ["# Library — skills not listed in sessions",
             "",
             "Scan this index when no always-on skill matches; Read the SKILL.md path and follow it.",
             ""]
    n = 0
    for tier, _dom, d in iter_skills():
        if tier != "library":
            continue
        fm, _ = parse_skill(d)
        desc = fm.get("description", "").split("\n")[0]
        lines.append(f"- **{d.name}** — {desc}")
        path = (d / 'SKILL.md').relative_to(REPO) if relative else d / 'SKILL.md'
        lines.append(f"  `{path}`")
        n += 1
    if n == 0:
        lines.append("(empty)")
    (LIB / "INDEX.md").write_text("\n".join(lines) + "\n")
    print(f"library/INDEX.md written ({n} skills)")


def set_repo(path):
    global REPO, LIB, PAPERCUTS, EXEMPTS_FILE
    REPO = Path(path).expanduser().resolve()
    LIB = REPO / "library"
    PAPERCUTS = REPO / "papercuts.md"
    EXEMPTS_FILE = REPO / ".secrets-scan-exempts"


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--repo", default=os.environ.get("SKILLS_REPO", "."))
    ap.add_argument("cmd", choices=["check", "index"])
    ap.add_argument("--central", action="store_true")
    ap.add_argument("--relative", action="store_true", help="index: repo-relative paths (default absolute, so Read works from any cwd)")
    a = ap.parse_args()
    set_repo(a.repo)
    sys.exit(cmd_index(a.relative) if a.cmd == "index" else cmd_check(a.central))


if __name__ == "__main__":
    main()
