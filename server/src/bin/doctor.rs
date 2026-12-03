//! skills-doctor: lint a skills repo and generate library/INDEX.md.
//!
//!   skills-doctor [--repo PATH] check [--central]
//!   skills-doctor [--repo PATH] index [--relative]
//!
//! `--repo` defaults to `$SKILLS_REPO`, then the current directory.
//! `--central` also reads the aggregated usage log from `$SKILLS_USAGE_HUB` over ssh.
//! `--relative` writes repo-relative paths (default absolute, so Read works from any cwd).
//! Exit code 1 when any ERROR is found.

use std::collections::HashSet;
use std::path::PathBuf;
use std::process::{Command, ExitCode};

use skills_view::doctor;
use time::OffsetDateTime;

const USAGE: &str = "usage: skills-doctor [--repo PATH] check [--central] | index [--relative]";

fn used(central: bool) -> HashSet<String> {
    let mut names = HashSet::new();
    if let Some(home) = std::env::var_os("HOME") {
        let local = PathBuf::from(home).join(".claude/skill-usage.local.log");
        if let Ok(t) = std::fs::read_to_string(local) {
            doctor::usage_names(&t, &mut names);
        }
    }
    if !central {
        return names;
    }
    match std::env::var("SKILLS_USAGE_HUB")
        .ok()
        .filter(|h| !h.is_empty())
    {
        None => {
            println!("[note] --central needs SKILLS_USAGE_HUB (ssh host); local-machine view only");
        }
        Some(hub) => {
            let out = Command::new("ssh")
                .args([
                    "-o",
                    "BatchMode=yes",
                    "-o",
                    "ConnectTimeout=8",
                    &hub,
                    "cat ~/.claude/skill-usage.log",
                ])
                .output();
            match out {
                Ok(o) if o.status.success() => {
                    doctor::usage_names(&String::from_utf8_lossy(&o.stdout), &mut names);
                }
                _ => println!("[note] --central fetch failed; local-machine view only"),
            }
        }
    }
    names
}

fn main() -> ExitCode {
    let mut repo = std::env::var("SKILLS_REPO")
        .ok()
        .filter(|r| !r.is_empty())
        .unwrap_or_else(|| ".".to_owned());
    let (mut central, mut relative, mut cmd) = (false, false, None);
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "--repo" => {
                if let Some(r) = args.next() {
                    repo = r;
                } else {
                    eprintln!("{USAGE}");
                    return ExitCode::from(2);
                }
            }
            "--central" => central = true,
            "--relative" => relative = true,
            "check" | "index" if cmd.is_none() => cmd = Some(a),
            _ => {
                eprintln!("{USAGE}");
                return ExitCode::from(2);
            }
        }
    }
    let repo = std::fs::canonicalize(&repo).unwrap_or_else(|_| PathBuf::from(&repo));
    match cmd.as_deref() {
        Some("check") => {
            let (report, failed) = doctor::check(&repo, &used(central), OffsetDateTime::now_utc());
            print!("{report}");
            if failed {
                ExitCode::FAILURE
            } else {
                ExitCode::SUCCESS
            }
        }
        Some("index") => match doctor::index(&repo, relative) {
            Ok(n) => {
                println!("library/INDEX.md written ({n} skills)");
                ExitCode::SUCCESS
            }
            Err(e) => {
                eprintln!("index: {e}");
                ExitCode::FAILURE
            }
        },
        _ => {
            eprintln!("{USAGE}");
            ExitCode::from(2)
        }
    }
}
