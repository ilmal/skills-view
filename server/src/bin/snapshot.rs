//! skills-view-snapshot: the data for a page that runs the app without a
//! server (the Claude Design artifact). Prints JSON for
//! `<script type="application/json" id="snapshot">`.
//!
//! This is a scrub, not a display filter: only skills on the showcase
//! allow-list (`visibility: public`) and sessions whose skills are all on it
//! are included; session tasks and projects are replaced; full sessions,
//! calls, findings and runs are left out; and the whole payload then goes
//! through the same redaction as MCP writes (secrets, emails, home paths,
//! the `SKILLS_MCP_DENY` list). Environment: as for skills-view-server.

use std::collections::HashSet;
use std::process::ExitCode;

use skills_view::analysis::redact;
use skills_view::api::Visibility;
use skills_view::catalog;
use skills_view::config::Config;
use skills_view::library::Library;

/// Sessions in the snapshot, newest first.
const SESSIONS: usize = 120;

fn build(cfg: &Config) -> serde_json::Value {
    let skills = catalog::skills(cfg);
    let public: HashSet<String> = skills
        .skills
        .iter()
        .filter(|s| s.visibility == Visibility::Public)
        .map(|s| s.name.as_str().to_owned())
        .collect();
    let on = |n: &str| public.contains(n);

    let mut skills = skills;
    skills.skills.retain(|s| on(s.name.as_str()));

    let mut context = catalog::context(cfg);
    context.entries.retain(|e| on(e.name.as_str()));
    context.dropped_if_enforced.retain(|n| on(n.as_str()));

    let mut usage = catalog::usage(cfg);
    usage.top.retain(|(n, _)| on(n.as_str()));
    usage.dead.retain(|n| on(n.as_str()));

    let lib = Library::new(
        cfg.cc_projects.clone(),
        cfg.repo.clone(),
        cfg.gateway_db.clone(),
    );
    let sessions: Vec<_> = lib
        .summaries(SESSIONS)
        .into_iter()
        .filter(|s| !s.skills.is_empty() && s.skills.iter().all(|k| on(k.as_str())))
        .map(|mut s| {
            s.task = format!("Session {}", s.id.as_str());
            s.project = String::new();
            s.touched.retain(|t| on(t.skill.as_str()));
            s
        })
        .collect();

    let v = serde_json::json!({
        "meta": catalog::meta(cfg),
        "skills": skills,
        "context": context,
        "usage": usage,
        "sessions": sessions,
        "session": {},
        "calls": {},
        "findings": [],
        "runs": [],
    });
    redact::json(&v)
}

fn main() -> ExitCode {
    let cfg = match Config::from_env() {
        Ok(c) => c,
        Err(e) => {
            eprintln!("skills-view-snapshot: {e}");
            return ExitCode::FAILURE;
        }
    };
    let v = build(&cfg);
    match serde_json::to_string(&v) {
        Ok(s) => {
            println!("{s}");
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("skills-view-snapshot: {e}");
            ExitCode::FAILURE
        }
    }
}
