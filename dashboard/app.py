#!/usr/bin/env python3
"""skills-view dashboard: read-only views over a skills repo + its usage log.

Inputs (all optional except SKILLS_REPO):
  SKILLS_REPO   the skills repo (read-only)
  SKILLS_DATA   data dir: usage.log (from the usage hook) + showcase.json (baby-mode whitelist)
  CC_PROJECTS   a Claude Code ~/.claude/projects dir, for /api/traces
  CCR_LOG_DIR   a claude-code-router app-data dir (request-logs.sqlite), for live sessions
                and context-growth replay; unset = those views stay empty
  HOST_NAMES    JSON file mapping client IP -> machine name, for the sessions view
  TRACE_HOST    label for the machine the transcripts come from (default: hostname)
"""
import datetime as dt
import json
import os
import re
import sqlite3
from collections import defaultdict
from pathlib import Path

from fastapi import Body, FastAPI, Query
from fastapi.staticfiles import StaticFiles

REPO = Path(os.environ.get("SKILLS_REPO", "/skills-repo"))
DATA = Path(os.environ.get("SKILLS_DATA", "/data"))
USAGE_LOG = DATA / "usage.log"
SHOWCASE = DATA / "showcase.json"
PAPERCUTS = REPO / "papercuts.md"
BUDGET_TOKENS = 2000  # 1% of a 200k window (skillListingBudgetFraction default)


app = FastAPI(title="skills-view", docs_url=None, redoc_url=None)


def _now():
    return dt.datetime.utcnow().isoformat() + "Z"


def _fm(path: Path):
    text = path.read_text(errors="replace")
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


def _iter_skills():
    for d in sorted(REPO.iterdir()):
        if (d.is_dir() and not d.name.startswith((".", "_"))
                and d.name != "library" and (d / "SKILL.md").exists()):
            yield ("always-on", d.name, d)
    lib = REPO / "library"
    if lib.is_dir():
        for dom in sorted(p for p in lib.iterdir() if p.is_dir()):
            for d in sorted(dom.iterdir()):
                if d.is_dir() and (d / "SKILL.md").exists():
                    yield ("library", d.name, d)


def _showcase():
    try:
        return json.loads(SHOWCASE.read_text())
    except Exception:
        return {"prefixes": [], "skills": [], "personal": []}


def _visibility(name, sc):
    if name in sc.get("skills", []) or any(name.startswith(p) for p in sc.get("prefixes", [])):
        return "public"
    if name in sc.get("personal", []):
        return "personal"
    return "unclassified"



def _usage_rows():
    rows = []
    if USAGE_LOG.exists():
        for line in USAGE_LOG.read_text().splitlines():
            parts = line.split("\t")
            if len(parts) == 5:
                rows.append((parts[0], parts[1], parts[3], parts[4], parts[2]))  # ts, host, kind, name, session
            elif len(parts) == 4:
                rows.append((parts[0], parts[1], parts[2], parts[3], ""))  # legacy, no session
    return rows


def _per_skill_usage(rows):
    agg = defaultdict(lambda: {"total": 0, "invocations": 0, "reads": 0,
                               "hosts": defaultdict(int), "last": ""})
    for ts, host, kind, name, _session in rows:
        a = agg[name]
        a["total"] += 1
        if kind == "invoke":
            a["invocations"] += 1
        elif kind == "read-library":
            a["reads"] += 1
        a["hosts"][host] += 1
        if ts > a["last"]:
            a["last"] = ts
    return agg


@app.get("/api/meta")
def meta():
    rows = _usage_rows()
    return {
        "generated_at": _now(),
        "usage_rows": len(rows),
        "usage_first": rows[0][0] if rows else None,
        "usage_last": rows[-1][0] if rows else None,
        "budget_tokens": BUDGET_TOKENS,
    }


@app.get("/api/skills")
def skills():
    sc = _showcase()
    collected = {}
    for tier, name, d in _iter_skills():
        fm, body = _fm(d / "SKILL.md")
        collected[name] = (tier, fm, body, d)
    names = set(collected)
    agg = _per_skill_usage(_usage_rows())
    out = []
    for name, (tier, fm, body, d) in collected.items():
        refdir = d / "references"
        refs = sorted(p.name for p in refdir.iterdir()) if refdir.is_dir() else []
        u = agg.get(name, {})
        # xref = the other skill's name backtick-quoted in the body; plain-word
        # matching produced thousands of false edges (short generic skill names match ordinary words).
        xrefs = sorted(o for o in names if o != name and re.search(r"`" + re.escape(o) + r"`", body))
        out.append({
            "name": name,
            "tier": tier,
            "domain": d.parent.name.capitalize() if tier == "library" else "Core",
            "path": str((d / "SKILL.md").relative_to(REPO)),
            "description": fm.get("description", ""),
            "desc_chars": len(fm.get("description", "")),
            "created": fm.get("created"),
            "updated": fm.get("updated"),
            "lines": body.count("\n"),
            "references": refs,
            "xrefs": xrefs,
            "usage": {"total": u.get("total", 0), "invocations": u.get("invocations", 0),
                      "reads": u.get("reads", 0), "hosts": dict(u.get("hosts", {})),
                      "last": u.get("last", "")},
            "visibility": _visibility(name, sc),
            "kind": (fm.get("metadata") or {}).get("kind") if isinstance(fm.get("metadata"), dict) else None,
            "status": ((fm.get("metadata") or {}).get("status") if isinstance(fm.get("metadata"), dict) else None) or "active",
        })
    out.sort(key=lambda s: (-s["usage"]["total"], s["name"]))
    return {"skills": out, "generated_at": _now()}


@app.get("/api/context")
def context():
    sc = _showcase()
    agg = _per_skill_usage(_usage_rows())
    entries = []
    for tier, name, d in _iter_skills():
        if tier != "always-on":
            continue
        fm, _ = _fm(d / "SKILL.md")
        desc = fm.get("description", "")
        entries.append({"name": name, "description": desc, "chars": len(desc),
                        "tokens_est": len(desc) // 4,
                        "visibility": _visibility(name, sc)})
    entries.sort(key=lambda e: -e["chars"])
    total_chars = sum(e["chars"] for e in entries)
    total_tokens = total_chars // 4
    dropped = []
    if total_tokens > BUDGET_TOKENS:
        ranked = sorted(entries, key=lambda e: agg.get(e["name"], {}).get("total", 0),
                        reverse=True)
        kept = 0
        for e in ranked:
            if kept + e["tokens_est"] <= BUDGET_TOKENS:
                kept += e["tokens_est"]
            else:
                dropped.append(e["name"])
    return {"budget_tokens": BUDGET_TOKENS, "entries": entries,
            "count": len(entries), "total_chars": total_chars,
            "total_tokens_est": total_tokens, "overflow": total_tokens > BUDGET_TOKENS,
            "dropped_if_enforced": dropped, "generated_at": _now()}


@app.get("/api/usage")
def usage():
    rows = _usage_rows()
    daily = defaultdict(lambda: defaultdict(int))
    kinds = defaultdict(int)
    per_skill = defaultdict(int)
    for ts, host, kind, name, _session in rows:
        daily[ts[:10]][host] += 1
        kinds[kind] += 1
        per_skill[name] += 1
    all_names = {name for _, name, _ in _iter_skills()}
    dead = sorted(all_names - set(per_skill))
    hosts = sorted({r[1] for r in rows})
    return {"daily": {d: dict(v) for d, v in sorted(daily.items())},
            "kinds": dict(kinds), "top": sorted(per_skill.items(), key=lambda x: -x[1])[:10],
            "dead": dead, "hosts": hosts, "total": len(rows),
            "data_note": None if rows else "no usage logged yet; install hooks/ and charts fill in as sessions run",
            "generated_at": _now()}


@app.get("/api/timeline")
def timeline(days: int = Query(default=7, ge=1, le=30)):
    cutoff = (dt.datetime.utcnow() - dt.timedelta(days=days)).strftime("%Y-%m-%dT")
    buckets = defaultdict(lambda: defaultdict(int))  # (date, hour) -> host -> n
    for ts, host, _kind, _name, _session in _usage_rows():
        if ts >= cutoff:
            buckets[ts[:13]][host] += 1
    out = {k: dict(v) for k, v in sorted(buckets.items())}
    return {"days": days, "buckets": out, "generated_at": _now()}


CCR_LOG_DIR = Path(os.environ.get("CCR_LOG_DIR", "/nonexistent"))
TRACE_HOST = os.environ.get("TRACE_HOST") or os.uname().nodename


def _host_names():
    try:
        return json.loads(Path(os.environ.get("HOST_NAMES", "")).read_text())
    except Exception:
        return {}


HOST_NAMES = _host_names()


def _parse_ts(s):
    try:
        return dt.datetime.fromisoformat(s.replace("Z", ""))
    except Exception:
        return None


def _session_cwds():
    """short session id -> project cwd, from transcript files (newest 300)."""
    base = Path(os.environ.get("CC_PROJECTS", str(Path.home() / ".claude" / "projects")))
    out = {}
    if not base.is_dir():
        return out
    try:
        files = sorted(base.glob("*/*.jsonl"), key=lambda p: p.stat().st_mtime, reverse=True)[:300]
    except Exception:
        return out
    for f in files:
        sid = f.stem[:8]
        if sid in out:
            continue
        try:
            with open(f, "r", errors="ignore") as fh:
                head = fh.read(65536)
            m = re.search(r'"cwd":"([^"]+)"', head)
            if m:
                out[sid] = m.group(1)
        except Exception:
            pass
    return out


# ---------- traces: real skill paths from Claude Code transcripts ----------
# Only what the transcript proves: Skill tool calls and Read calls on files under
# the skills repo, in order, per session (subagent transcripts fold into their
# parent). No inferred "why", outcome or wrong turns. Only the machine whose
# ~/.claude/projects is mounted at CC_PROJECTS is visible.
_TRACE_CACHE = {}
_TS_RE = re.compile(r'"timestamp":"([^"]+)"')


def _first_user_text(o):
    msg = o.get("message") or {}
    c = msg.get("content")
    if isinstance(c, list):
        c = " ".join(x.get("text", "") for x in c if isinstance(x, dict) and x.get("type") == "text")
    if not isinstance(c, str):
        return ""
    c = c.strip()
    if not c or c.startswith("<") or "tool_result" in c[:40]:
        return ""
    return re.sub(r"\s+", " ", c)[:160]


def _skill_path(fp, names):
    if "/.claude/skills/" not in fp:
        return None
    parts = fp.split("/.claude/skills/", 1)[1].split("/")
    if parts and parts[0] == "library" and len(parts) >= 3:
        parts = parts[2:]
    if not parts or parts[0] not in names:
        return None
    return parts[0], "/".join(parts[1:]) or "SKILL.md"


def _scan_transcript(f, names):
    key = (str(f), f.stat().st_mtime, f.stat().st_size)
    hit = _TRACE_CACHE.get(str(f))
    if hit and hit[0] == key:
        return hit[1]
    evs, task, model, first = [], "", "", None
    with open(f, "r", errors="ignore") as fh:
        for line in fh:
            if first is None:
                m = _TS_RE.search(line)
                if m:
                    first = m.group(1)
            want_task = not task and '"type":"user"' in line
            want_tool = '"tool_use"' in line and ('"Skill"' in line or "/.claude/skills/" in line)
            if not (want_task or want_tool):
                continue
            try:
                o = json.loads(line)
            except Exception:
                continue
            ts = o.get("timestamp")
            if want_task and o.get("type") == "user" and not o.get("isMeta"):
                task = _first_user_text(o)
            if not want_tool or o.get("type") != "assistant":
                continue
            msg = o.get("message") or {}
            model = model or msg.get("model", "")
            for c in msg.get("content") or []:
                if not isinstance(c, dict) or c.get("type") != "tool_use":
                    continue
                inp = c.get("input") or {}
                if c.get("name") == "Skill":
                    n = str(inp.get("skill") or inp.get("command") or "").lstrip("/")
                    if n in names:
                        evs.append({"ts": ts, "type": "invoke", "node": n})
                elif c.get("name") == "Read":
                    sp = _skill_path(str(inp.get("file_path", "")), names)
                    if sp:
                        n, rel = sp
                        if rel == "SKILL.md":
                            evs.append({"ts": ts, "type": "read", "node": n, "file": "SKILL.md"})
                        else:
                            evs.append({"ts": ts, "type": "ref", "node": n,
                                        "file": rel[len("references/"):] if rel.startswith("references/") else rel})
    res = {"events": evs, "task": task, "model": model, "first": first}
    _TRACE_CACHE[str(f)] = (key, res)
    return res


@app.on_event("startup")
def _warm_traces():
    import threading
    threading.Thread(target=lambda: traces(limit=80), daemon=True).start()


@app.get("/api/traces")
def traces(limit: int = Query(default=80, ge=1, le=300)):
    base = Path(os.environ.get("CC_PROJECTS", str(Path.home() / ".claude" / "projects")))
    names = {n for _, n, _ in _iter_skills()}
    if not base.is_dir():
        return {"traces": [], "source": "transcripts (CC_PROJECTS not mounted)", "generated_at": _now()}
    main = sorted(base.glob("*/*.jsonl"), key=lambda p: p.stat().st_mtime, reverse=True)[:600]
    out = []
    for f in main:
        sid = f.stem
        r = _scan_transcript(f, names)
        evs = [dict(e) for e in r["events"]]
        sub = f.parent / sid / "subagents"
        if sub.is_dir():
            for sf in sub.glob("*.jsonl"):
                evs += [dict(e, sub=True) for e in _scan_transcript(sf, names)["events"]]
        if not evs:
            continue
        evs.sort(key=lambda e: e["ts"] or "")
        dedup = []
        for e in evs:
            if dedup and all(dedup[-1].get(k) == e.get(k) for k in ("type", "node", "file")):
                continue
            dedup.append(e)
        t0 = _parse_ts((r["first"] or dedup[0]["ts"] or "").replace("Z", ""))
        for e in dedup:
            te = _parse_ts((e.pop("ts") or "").replace("Z", ""))
            e["dt"] = max(0, int((te - t0).total_seconds())) if te and t0 else 0
            if e.pop("sub", False):
                e["text"] = "by a subagent"
        out.append({"id": sid[:8], "task": r["task"] or "(no prompt text)", "host": TRACE_HOST,
                    "model": r["model"], "started": r["first"], "outcome": "unknown",
                    "project": f.parent.name, "events": dedup})
        if len(out) >= limit:
            break
    return {"traces": out, "source": f"{TRACE_HOST} transcripts", "generated_at": _now()}


@app.get("/api/trace-detail")
def trace_detail(id: str = Query(min_length=6, max_length=64)):
    """One session's full trace: transcript events + real context growth from the
    claude-code-router gateway (input tokens per model call) + per-skill size estimates for the
    composition treemap."""
    base = Path(os.environ.get("CC_PROJECTS", str(Path.home() / ".claude" / "projects")))
    matches = sorted(base.glob(f"*/*{id}*.jsonl"), key=lambda p: p.stat().st_mtime, reverse=True) if base.is_dir() else []
    if not matches:
        return {"error": "no transcript for that session id", "id": id, "generated_at": _now()}
    f = matches[0]
    sid = f.stem
    names = {n for _, n, _ in _iter_skills()}
    r = _scan_transcript(f, names)
    evs = [dict(e) for e in r["events"]]
    sub = f.parent / sid / "subagents"
    if sub.is_dir():
        for sf in sub.glob("*.jsonl"):
            evs += [dict(e, sub=True) for e in _scan_transcript(sf, names)["events"]]
    evs.sort(key=lambda e: e["ts"] or "")
    dedup = []
    for e in evs:
        if dedup and all(dedup[-1].get(k) == e.get(k) for k in ("type", "node", "file")):
            continue
        dedup.append(e)
    t0s = (r["first"] or (dedup[0]["ts"] if dedup else "") or "").replace("Z", "")
    t0 = _parse_ts(t0s)
    out_events = []
    for e in dedup:
        te = _parse_ts((e.pop("ts") or "").replace("Z", ""))
        e["dt"] = max(0, int((te - t0).total_seconds())) if te and t0 else 0
        out_events.append(e)

    # real context growth from the gateway: rows for this session in a sane window
    growth = []
    log = CCR_LOG_DIR / "request-logs.sqlite"
    if t0 and log.exists():
        end = (t0 + dt.timedelta(hours=48)).strftime("%Y-%m-%dT%H:%M:%S")
        start = (t0 - dt.timedelta(seconds=15)).strftime("%Y-%m-%dT%H:%M:%S")
        db = None
        try:
            db = sqlite3.connect(f"file:{log}?mode=ro", uri=True)
            for created, headers, model, itok, otok, ttok in db.execute(
                    "SELECT created_at, request_headers, model, input_tokens, output_tokens, total_tokens "
                    "FROM request_logs WHERE created_at >= ? AND created_at <= ? ORDER BY created_at",
                    (start, end)):
                try:
                    h = {k.lower(): v for k, v in (json.loads(headers) if headers else {}).items()}
                except Exception:
                    continue
                if not (h.get("x-claude-code-session-id") or "").startswith(id):
                    continue
                te = _parse_ts(created)
                growth.append({"dt": max(0, int((te - t0).total_seconds())) if te else 0,
                               "input": itok or 0, "output": otok or 0, "total": ttok or 0,
                               "model": model})
        finally:
            if db:
                db.close()

    # per-skill estimated weight (SKILL.md + references, chars/4) for the treemap
    def skill_est(name):
        d = REPO / name
        if not d.is_dir():
            for cand in (REPO / "library").glob(f"*/{name}"):
                d = cand
                break
        if not (d / "SKILL.md").is_dir() and not (d / "SKILL.md").exists():
            return None
        total = 0
        try:
            total += (d / "SKILL.md").stat().st_size
            rd = d / "references"
            if rd.is_dir():
                total += sum(p.stat().st_size for p in rd.rglob("*") if p.is_file())
        except Exception:
            return None
        return {"est": total // 4, "path": str((d / "SKILL.md").relative_to(REPO))}

    nodes = sorted({e["node"] for e in out_events if e.get("node") and e["node"] in names})
    skills = {n: skill_est(n) for n in nodes}
    skills = {k: v for k, v in skills.items() if v}

    # base context = the always-on LISTING (descriptions in every prompt), not the files
    base_chars = 0
    for tier, name, d in _iter_skills():
        if tier != "always-on":
            continue
        try:
            fm, _body = _fm(d / "SKILL.md")
            base_chars += len(fm.get("description", ""))
        except Exception:
            pass
    return {"id": sid[:8], "sid_full": sid, "task": r["task"] or "(no prompt text)",
            "host": TRACE_HOST, "model": r["model"], "started": r["first"],
            "events": out_events, "growth": growth, "skills": skills,
            "base_tokens": base_chars // 4, "generated_at": _now()}


@app.get("/api/sessions")
def sessions(minutes: int = Query(default=15, ge=1, le=240)):
    cutoff = (dt.datetime.utcnow() - dt.timedelta(minutes=minutes)).strftime("%Y-%m-%dT%H:%M")
    log = CCR_LOG_DIR / "request-logs.sqlite"
    rows = []
    db = None
    if log.exists():
        try:
            db = sqlite3.connect(f"file:{log}?mode=ro", uri=True)
            rows = db.execute(
                "SELECT created_at, request_headers, model, requested_model, "
                "total_tokens, cost_usd, status_code FROM request_logs "
                "WHERE created_at >= ? ORDER BY created_at", (cutoff,)).fetchall()
        except Exception:
            rows = []
        finally:
            if db:
                db.close()
    sessions = {}
    leg_cost = 0.0
    legs = 0
    for created, headers, model, rmodel, tok, cost, status in rows:
        try:
            h = {k.lower(): v for k, v in (json.loads(headers) if headers else {}).items()}
        except Exception:
            h = {}
        raw_sid = h.get("x-claude-code-session-id") or ""
        if not raw_sid:
            # No client session header: an upstream router leg (e.g. Auto Discount
            # -> Z.AI) or a non-Claude client. Legs carry the real cost_usd.
            leg_cost += cost or 0.0
            legs += 1
            continue
        sid = raw_sid[:8]
        ua = h.get("user-agent", "")
        xff = (h.get("x-forwarded-for") or "").split(",")[0].strip()
        machine = HOST_NAMES.get(xff, xff or "unknown")
        s = sessions.setdefault(sid, {
            "id": sid, "machine": machine, "requests": 0, "tokens": 0, "cost_usd": 0.0,
            "models": set(), "first": created, "last": created, "errors": 0,
            "kind": "cron" if "cron" in ua else ("cli" if "claude-cli" in ua else "other")})
        s["requests"] += 1
        s["tokens"] += tok or 0
        s["cost_usd"] += cost or 0.0
        if status and status >= 400:
            s["errors"] += 1
        s["models"].add(rmodel or model)
        if created > s["last"]:
            s["last"] = created
        if created < s["first"]:
            s["first"] = created
    skill_by_session = defaultdict(set)
    for ts, _host, _kind, name, session in _usage_rows():
        if session and ts[:16] >= cutoff:
            skill_by_session[session].add(name)
    cwds = _session_cwds()
    now = dt.datetime.utcnow()
    out = []
    for sid, s in sessions.items():
        last_dt = _parse_ts(s["last"])
        s["age_min"] = round((now - last_dt).total_seconds() / 60, 1) if last_dt else 999
        s["models"] = sorted(s["models"])
        s["skills"] = sorted(skill_by_session.get(sid, set()))
        s["cwd"] = cwds.get(sid, "")
        s["cost_usd"] = round(s["cost_usd"], 4)
        out.append(s)
    out.sort(key=lambda s: s["last"], reverse=True)
    active = [s for s in out if s["age_min"] <= 3]
    return {
        "window_min": minutes, "requests": len(rows) - legs, "sessions": out,
        "active": len(active),
        "tokens": sum(s["tokens"] for s in out),
        "cost_usd": round(leg_cost, 4),
        "cost_available": leg_cost > 0,
        "legs_excluded": legs,
        "generated_at": _now(),
    }


@app.get("/api/papercuts")
def papercuts():
    cur, entries = None, []
    if PAPERCUTS.exists():
        for line in PAPERCUTS.read_text().splitlines():
            h = re.match(r"^##\s+(.+)$", line)
            if h:
                cur = h.group(1).strip()
                continue
            m = re.match(r"^-\s*\[( |x)\]\s*(\d{4}-\d{2}-\d{2})\s*`?([^:`]+)`?:?\s*(.*)$", line)
            if m:
                skill = (m.group(3).strip() or cur or "unknown").strip()
                entries.append({"open": m.group(1) == " ", "date": m.group(2),
                                "skill": skill, "text": m.group(4).strip()})
    sc = _showcase()
    for e in entries:
        e["visibility"] = _visibility(e["skill"], sc)
    week = defaultdict(lambda: {"open": 0, "fixed": 0})
    for e in entries:
        try:
            d = dt.date.fromisoformat(e["date"])
            monday = d - dt.timedelta(days=d.weekday())
            w = monday.isoformat()
        except Exception:
            w = e["date"]
        week[w]["fixed" if not e["open"] else "open"] += 1
    entries.sort(key=lambda e: (not e["open"], e["date"]), reverse=False)
    entries.sort(key=lambda e: not e["open"])
    return {"entries": entries, "weekly": dict(week), "generated_at": _now()}


@app.get("/api/config")
def get_config():
    return _showcase()


@app.post("/api/config")
def set_config(cfg: dict = Body(...)):
    cur = _showcase()
    for key in ("skills", "prefixes", "personal"):
        if key in cfg and isinstance(cfg[key], list):
            cur[key] = sorted(set(v for v in cfg[key] if isinstance(v, str) and v))
    cur["updated"] = dt.date.today().isoformat()
    tmp = SHOWCASE.with_suffix(".tmp")
    tmp.write_text(json.dumps(cur, indent=2, ensure_ascii=False) + "\n")
    tmp.replace(SHOWCASE)
    return cur


_static = Path(os.environ.get("STATIC_DIR", str(Path(__file__).parent / "static")))
app.mount("/", StaticFiles(directory=str(_static), html=True), name="static")
