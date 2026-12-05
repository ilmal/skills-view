//! `skills-view-mcp`: the skills-view MCP server (traces and analysis; not the separate Python skills-mcp Grok connector) and its admin commands.
//!
//! ```text
//! skills-view-mcp serve --stdio                 token from SKILLS_MCP_TOKEN or --token-file
//! skills-view-mcp serve --http 127.0.0.1:8814   token per request (Authorization: Bearer)
//! skills-view-mcp keygen <dir>                  signing.key (0600) + signing.pub
//! skills-view-mcp mint --key <file> --sub agent:time --scopes traces:read,skills:read [--ttl 86400]
//! skills-view-mcp inspect <token>               verify and print the claims
//! skills-view-mcp routed --run <id> --cc-session <uuid>   record the models a run used
//! skills-view-mcp analyze --agent time --sessions c08fee54 --key <file> [--model …] [--server <exe>] [--no-deny] [--dry-run]
//! ```
//!
//! Environment: `SKILLS_REPO` (skills + store), `ANALYSIS_REPO` (store, default
//! `SKILLS_REPO`), `CC_PROJECTS`, `CCR_LOG_DIR`, `SKILLS_DATA`,
//! `SKILLS_MCP_PUBKEY` (hex public key file), `SKILLS_MCP_REVOKED` (one `jti`
//! per line), `ANALYSIS_SIGNING_KEY` (SSH key to sign commits with).

use std::io::{BufRead as _, Write as _};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;

use axum::Router;
use axum::extract::{DefaultBodyLimit, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::post;
use ed25519_dalek::{SigningKey, VerifyingKey};
use skills_view::analysis::auth::{self, Claims, Scope};
use skills_view::analysis::mcp::{Ctx, Request, Server, Tool, tools};
use skills_view::analysis::model::{CommitSha, RunId, RunState, Subject};
use skills_view::analysis::store::{Committer, Store};
use skills_view::config::Config;
use skills_view::library::Library;
use skills_view::types::{ModelId, ShortSessionId};

fn now() -> i64 {
    time::OffsetDateTime::now_utc().unix_timestamp()
}

fn arg(args: &[String], name: &str) -> Option<String> {
    args.iter()
        .position(|a| a == name)
        .and_then(|i| args.get(i + 1))
        .cloned()
}

fn read_key(path: &Path) -> Result<[u8; 32], String> {
    let s = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    auth::from_hex(&s).ok_or_else(|| format!("{}: not 64 hex characters", path.display()))
}

fn pubkey() -> Result<VerifyingKey, String> {
    let p = std::env::var("SKILLS_MCP_PUBKEY").map_err(|_| "SKILLS_MCP_PUBKEY is required")?;
    VerifyingKey::from_bytes(&read_key(Path::new(&p))?).map_err(|e| e.to_string())
}

fn revoked() -> Vec<String> {
    std::env::var("SKILLS_MCP_REVOKED")
        .ok()
        .and_then(|p| std::fs::read_to_string(p).ok())
        .map_or_default(|s| {
            s.lines()
                .map(str::trim)
                .filter(|l| !l.is_empty() && !l.starts_with('#'))
                .map(str::to_owned)
                .collect()
        })
}

fn ctx() -> Result<Ctx, String> {
    let cfg = Config::from_env()?;
    let store_root = std::env::var("ANALYSIS_REPO")
        .ok()
        .filter(|s| !s.is_empty())
        .map_or_else(|| cfg.repo.clone(), PathBuf::from);
    let committer = Committer {
        signing_key: std::env::var("ANALYSIS_SIGNING_KEY")
            .ok()
            .filter(|s| !s.is_empty())
            .map(PathBuf::from),
        ..Committer::default()
    };
    let store = Store::open(&store_root, committer).ok();
    let lib = Library::new(
        cfg.cc_projects.clone(),
        cfg.repo.clone(),
        cfg.gateway_db.clone(),
    );
    let repo = cfg.repo.clone();
    Ok(Ctx {
        lib,
        skills: Box::new(move || skills_view::catalog::skills(&cfg).skills),
        repo,
        store,
    })
}

fn serve_stdio(token: &str) -> Result<(), String> {
    let claims = auth::verify(&pubkey()?, token, now(), &revoked()).map_err(|e| e.to_string())?;
    let c = ctx()?;
    if claims.scopes.iter().any(|s| s.writes()) {
        // Refuse up front: an agent that cannot commit would write files that
        // never reach history.
        c.store
            .as_ref()
            .ok_or("this token can write, but there is no analysis store (ANALYSIS_REPO)")?
            .check_writable()
            .map_err(|e| format!("this token can write, but the store cannot commit: {e}"))?;
    }
    let srv = Server::new(Arc::new(c), claims, Arc::new(tools()));
    let stdin = std::io::stdin();
    let mut stdout = std::io::stdout().lock();
    for line in stdin.lock().lines() {
        let line = line.map_err(|e| e.to_string())?;
        if line.trim().is_empty() {
            continue;
        }
        if let Some(resp) = srv.handle_line(&line) {
            let _ = writeln!(stdout, "{resp}");
            let _ = stdout.flush();
        }
    }
    Ok(())
}

struct Http {
    ctx: Arc<Ctx>,
    key: VerifyingKey,
    tools: Arc<Vec<Tool>>,
}

/// Only local browsers may call; a foreign Origin is a DNS-rebinding attempt.
fn origin_ok(h: &HeaderMap) -> bool {
    h.get("origin")
        .and_then(|o| o.to_str().ok())
        .is_none_or(|o| {
            [
                "http://127.0.0.1",
                "http://localhost",
                "https://127.0.0.1",
                "https://localhost",
            ]
            .iter()
            .any(|p| o == *p || o.starts_with(&format!("{p}:")))
        })
}

async fn mcp_post(State(h): State<Arc<Http>>, headers: HeaderMap, body: String) -> Response {
    if !origin_ok(&headers) {
        return (StatusCode::FORBIDDEN, "origin not allowed").into_response();
    }
    let token = headers
        .get("authorization")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .unwrap_or_default()
        .to_owned();
    let claims: Claims = match auth::verify(&h.key, &token, now(), &revoked()) {
        Ok(c) => c,
        Err(e) => return (StatusCode::UNAUTHORIZED, e.to_string()).into_response(),
    };
    let srv = Server::new(Arc::clone(&h.ctx), claims, Arc::clone(&h.tools));
    let out = tokio::task::spawn_blocking(move || match serde_json::from_str::<Request>(&body) {
        Ok(r) => srv.handle(&r),
        Err(_) => srv.handle_line(&body),
    })
    .await
    .ok()
    .flatten();
    match out {
        Some(v) => (
            StatusCode::OK,
            [("content-type", "application/json")],
            v.to_string(),
        )
            .into_response(),
        None => StatusCode::ACCEPTED.into_response(),
    }
}

async fn serve_http(addr: &str) -> Result<(), String> {
    let c = ctx()?;
    match c.store.as_ref().map(Store::check_writable) {
        None => eprintln!("skills-view-mcp: no analysis store; write tools will fail"),
        Some(Err(e)) => {
            eprintln!("skills-view-mcp: the store cannot commit ({e}); write tools will fail");
        }
        Some(Ok(())) => {}
    }
    let state = Arc::new(Http {
        ctx: Arc::new(c),
        key: pubkey()?,
        tools: Arc::new(tools()),
    });
    let app = Router::new()
        .route("/mcp", post(mcp_post))
        .layer(DefaultBodyLimit::max(1 << 20))
        .with_state(state);
    let listener = tokio::net::TcpListener::bind(addr)
        .await
        .map_err(|e| format!("bind {addr}: {e}"))?;
    eprintln!("skills-view-mcp listening on http://{addr}/mcp");
    axum::serve(listener, app).await.map_err(|e| e.to_string())
}

fn keygen(dir: &Path) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let k = auth::keygen();
    let key = dir.join("signing.key");
    if key.exists() {
        return Err(format!("{} exists; refusing to overwrite", key.display()));
    }
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        let mut f = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&key)
            .map_err(|e| e.to_string())?;
        writeln!(f, "{}", auth::to_hex(&k.to_bytes())).map_err(|e| e.to_string())?;
    }
    std::fs::write(
        dir.join("signing.pub"),
        format!("{}\n", auth::to_hex(&k.verifying_key().to_bytes())),
    )
    .map_err(|e| e.to_string())?;
    println!("wrote {} and signing.pub", key.display());
    Ok(())
}

fn mint(args: &[String]) -> Result<(), String> {
    let key = SigningKey::from_bytes(&read_key(Path::new(
        &arg(args, "--key").ok_or("--key is required")?,
    ))?);
    let sub = Subject::parse(arg(args, "--sub").ok_or("--sub is required")?)
        .map_err(|e| e.to_string())?;
    let scopes = arg(args, "--scopes")
        .ok_or("--scopes is required")?
        .split(',')
        .map(|s| Scope::from_name(s.trim()).ok_or_else(|| format!("unknown scope {s}")))
        .collect::<Result<Vec<_>, _>>()?;
    let ttl = arg(args, "--ttl")
        .map(|t| t.parse::<i64>().map_err(|e| e.to_string()))
        .transpose()?
        .unwrap_or(86_400);
    let t = auth::mint(&key, sub, &scopes, now(), ttl).map_err(|e| e.to_string())?;
    println!("{t}");
    Ok(())
}

fn inspect(token: &str) -> Result<(), String> {
    let c = auth::verify(&pubkey()?, token, now(), &revoked()).map_err(|e| e.to_string())?;
    let scopes: Vec<String> = c.scopes.iter().map(|s| s.name()).collect();
    println!(
        "sub {}\nscopes {}\nexpires in {}s\njti {}",
        c.sub.as_str(),
        scopes.join(","),
        c.exp - now(),
        c.jti
    );
    Ok(())
}

fn routed(args: &[String]) -> Result<(), String> {
    let run =
        RunId::parse(arg(args, "--run").ok_or("--run is required")?).map_err(|e| e.to_string())?;
    let cc = arg(args, "--cc-session").ok_or("--cc-session is required")?;
    let id = ShortSessionId::parse(cc.get(..8).unwrap_or_default().to_ascii_lowercase())
        .map_err(|e| e.to_string())?;
    let c = ctx()?;
    let store = c.store.as_ref().ok_or("no analysis store")?;
    let r = store.run(&run).map_err(|e| e.to_string())?;
    let cfg = Config::from_env()?;
    let at = |t: &skills_view::types::IsoTimestamp| t.instant();
    let from = at(&r.opened).ok_or("bad run timestamp")?;
    let to = r
        .closed
        .as_ref()
        .and_then(at)
        .unwrap_or_else(time::OffsetDateTime::now_utc);
    let router = arg(args, "--router-model").unwrap_or_default();
    let mut models: Vec<ModelId> =
        skills_view::gateway::legs(cfg.gateway_db.as_deref(), &id, from, to)
            .into_iter()
            .map(|l| l.model)
            .filter(|m| m.as_str() != router)
            .collect();
    models.sort();
    models.dedup();
    let names: Vec<&str> = models.iter().map(ModelId::as_str).collect();
    println!("{}", names.join("\n"));
    store.set_routed(&run, models).map_err(|e| e.to_string())?;
    Ok(())
}

/// Environment for the agent's `claude -p`: nothing inherited but `PATH` and
/// `HOME`, plus the router settings from `~/.claude/settings.json` `env`.
/// The router token goes in as `ANTHROPIC_API_KEY` (what `--bare` reads).
fn claude_env(config_dir: &Path) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = ["PATH", "HOME", "LANG"]
        .iter()
        .filter_map(|k| std::env::var(k).ok().map(|v| ((*k).to_owned(), v)))
        .collect();
    out.push((
        "CLAUDE_CONFIG_DIR".to_owned(),
        config_dir.display().to_string(),
    ));
    let home = std::env::var("HOME").unwrap_or_default();
    let settings: serde_json::Value =
        std::fs::read_to_string(format!("{home}/.claude/settings.json"))
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();
    if let Some(env) = settings.get("env").and_then(serde_json::Value::as_object) {
        for (k, v) in env {
            let keep = k.starts_with("ANTHROPIC_")
                || k.starts_with("API_")
                || k.starts_with("CLAUDE_STREAM_")
                || k.starts_with("CLAUDE_BYTE_")
                || k == "CLAUDE_CODE_MAX_RETRIES";
            if let (true, Some(v)) = (keep, v.as_str()) {
                out.push((k.clone(), v.to_owned()));
                if k == "ANTHROPIC_AUTH_TOKEN" {
                    out.push(("ANTHROPIC_API_KEY".to_owned(), v.to_owned()));
                }
            }
        }
    }
    out
}

/// The variables the MCP server child needs, passed through by name.
const SERVER_ENV: [&str; 9] = [
    "SKILLS_REPO",
    "ANALYSIS_REPO",
    "CC_PROJECTS",
    "CCR_LOG_DIR",
    "SKILLS_DATA",
    "SKILLS_MCP_PUBKEY",
    "SKILLS_MCP_REVOKED",
    "ANALYSIS_SIGNING_KEY",
    "TRACE_HOST",
];

fn private_dir(base: &Path) -> Result<PathBuf, String> {
    use std::os::unix::fs::DirBuilderExt as _;
    let mut b = [0u8; 4];
    rand_core::RngCore::fill_bytes(&mut rand_core::OsRng, &mut b);
    let d = base.join(format!(
        "skills-view-analyze-{}",
        skills_view::analysis::model::hex(&b)
    ));
    std::fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(&d)
        .map_err(|e| e.to_string())?;
    Ok(d)
}

fn write_private(path: &Path, text: &str) -> Result<(), String> {
    use std::os::unix::fs::OpenOptionsExt as _;
    let mut f = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(path)
        .map_err(|e| format!("{}: {e}", path.display()))?;
    f.write_all(text.as_bytes()).map_err(|e| e.to_string())
}

/// An agent's procedure (its SKILL.md body) and declared scopes.
fn load_agent(
    agent: &skills_view::analysis::model::AgentName,
) -> Result<(String, Vec<Scope>), String> {
    let root = ["AGENTS_REPO", "ANALYSIS_REPO", "SKILLS_REPO"]
        .iter()
        .find_map(|k| std::env::var(k).ok().filter(|v| !v.is_empty()))
        .ok_or("SKILLS_REPO is required")?;
    let file = Path::new(&root)
        .join("agents")
        .join(agent.as_str())
        .join("SKILL.md");
    let text = std::fs::read_to_string(&file).map_err(|e| format!("{}: {e}", file.display()))?;
    let sf = skills_view::frontmatter::parse(&text);
    if sf.meta("kind") != Some("agent") {
        return Err(format!("{} is not `kind: agent`", file.display()));
    }
    let scopes = sf
        .meta("scopes")
        .ok_or("the agent declares no metadata.scopes")?
        .split(',')
        .map(|s| Scope::from_name(s.trim()).ok_or_else(|| format!("unknown scope {s}")))
        .collect::<Result<Vec<_>, _>>()?;
    Ok((sf.body, scopes))
}

/// After an agent run: report its runs and record the routed models.
fn record_runs(
    agent: &skills_view::analysis::model::AgentName,
    started: time::OffsetDateTime,
    cc_session: &str,
    model: &str,
    server: Option<&Path>,
) -> Result<(), String> {
    let c = ctx()?;
    let store = c.store.as_ref().ok_or("no analysis store")?;
    let runs: Vec<_> = store
        .runs(100)
        .into_iter()
        .filter(|r| &r.agent == agent && r.opened.instant().is_some_and(|t| t >= started))
        .collect();
    if runs.is_empty() {
        return Err("the agent opened no run".to_owned());
    }
    let cfg = Config::from_env()?;
    let id = ShortSessionId::parse(cc_session.get(..8).unwrap_or_default().to_owned()).ok();
    for r in runs {
        let mut routed: Vec<ModelId> = id
            .as_ref()
            .map_or_default(|id| {
                skills_view::gateway::legs(
                    cfg.gateway_db.as_deref(),
                    id,
                    started,
                    time::OffsetDateTime::now_utc(),
                )
            })
            .into_iter()
            .map(|l| l.model)
            .filter(|m| m.as_str() != model)
            .collect();
        routed.sort();
        routed.dedup();
        if r.state != RunState::Closed {
            return Err(format!(
                "run {} was left open: the agent did not close it",
                r.id.as_str()
            ));
        }
        // A closed run must be in history; commit it now if its close did not.
        let r = if r.commit.is_none() {
            store.commit_run(&r.id).map_err(|e| {
                format!(
                    "run {} is closed but could not be committed: {e}",
                    r.id.as_str()
                )
            })?
        } else {
            r
        };
        let state = format!("{:?}", r.state);
        let writes = r.writes.len();
        let r = if !routed.is_empty() {
            store.set_routed(&r.id, routed).map_err(|e| e.to_string())?
        } else if let Some(exe) = server {
            // This host cannot read the router log; the wrapper can.
            let out = std::process::Command::new(exe)
                .args(["routed", "--run", r.id.as_str(), "--cc-session", cc_session])
                .args(["--router-model", model])
                .output()
                .map_err(|e| format!("{}: {e}", exe.display()))?;
            if !out.status.success() {
                eprintln!(
                    "routed models not recorded: {}",
                    String::from_utf8_lossy(&out.stderr).trim()
                );
            }
            store.run(&r.id).map_err(|e| e.to_string())?
        } else {
            r
        };
        let models: Vec<&str> = r.routed.iter().map(ModelId::as_str).collect();
        println!(
            "run {} · {state} · {writes} writes · commit {} · routed {}",
            r.id.as_str(),
            r.commit
                .as_ref()
                .map_or("-", skills_view::analysis::model::CommitSha::as_str),
            if models.is_empty() {
                "-".to_owned()
            } else {
                models.join(", ")
            }
        );
    }
    Ok(())
}

/// Commit a closed run whose close never reached history.
fn commit_run(args: &[String]) -> Result<(), String> {
    let id =
        RunId::parse(arg(args, "--run").ok_or("--run is required")?).map_err(|e| e.to_string())?;
    let c = ctx()?;
    let store = c.store.as_ref().ok_or("no analysis store")?;
    let r = store.commit_run(&id).map_err(|e| e.to_string())?;
    println!(
        "run {} · commit {}",
        r.id.as_str(),
        r.commit.as_ref().map_or("-", CommitSha::as_str)
    );
    Ok(())
}

/// Run one agent over sessions: mint its token from its declared scopes,
/// start `claude -p` with only the skills-view MCP server, then record the
/// models the router used.
#[allow(clippy::too_many_lines)] // one linear procedure; splitting it hides the order
fn analyze(args: &[String]) -> Result<(), String> {
    use skills_view::analysis::model::AgentName;
    let agent = AgentName::parse(arg(args, "--agent").ok_or("--agent is required")?)
        .map_err(|e| e.to_string())?;
    let sessions = arg(args, "--sessions")
        .ok_or("--sessions is required (comma-separated 8-hex ids)")?
        .split(',')
        .map(|s| ShortSessionId::parse(s.trim()).map_err(|e| e.to_string()))
        .collect::<Result<Vec<_>, _>>()?;
    let model = arg(args, "--model").unwrap_or_else(|| "Auto Discount/auto".to_owned());
    let key = SigningKey::from_bytes(&read_key(Path::new(
        &arg(args, "--key").ok_or("--key is required (the token signing key)")?,
    ))?);
    let (body, scopes) = load_agent(&agent)?;
    let sub = Subject::parse(format!("agent:{}", agent.as_str())).map_err(|e| e.to_string())?;
    let token = auth::mint(&key, sub, &scopes, now(), 6 * 3600).map_err(|e| e.to_string())?;
    let names: Vec<String> = scopes.iter().map(|s| s.name()).collect();
    let ids: Vec<&str> = sessions.iter().map(ShortSessionId::as_str).collect();
    eprintln!(
        "agent {} · scopes {} · sessions {}",
        agent.as_str(),
        names.join(","),
        ids.join(",")
    );

    let base = arg(args, "--work-dir").map_or_else(std::env::temp_dir, PathBuf::from);
    let dir = private_dir(&base)?;
    let (config, work) = (dir.join("config"), dir.join("work"));
    std::fs::create_dir_all(&config).map_err(|e| e.to_string())?;
    std::fs::create_dir_all(&work).map_err(|e| e.to_string())?;
    let token_file = dir.join("token");
    write_private(&token_file, &token)?;
    // `--server` runs the MCP server through a wrapper (e.g. a container
    // that can read the router log); by default, this binary.
    let exe = match arg(args, "--server") {
        Some(p) => PathBuf::from(p),
        None => std::env::current_exe().map_err(|e| e.to_string())?,
    };
    let mut env: serde_json::Map<String, serde_json::Value> = SERVER_ENV
        .iter()
        .filter_map(|k| std::env::var(k).ok().map(|v| ((*k).to_owned(), v.into())))
        .collect();
    // Patterns cannot recognise a bare password; the deny list can. An agent
    // reads trace text that may quote one, so never run it without the list.
    match skills_view::analysis::redact::deny_path().filter(|p| p.is_file()) {
        Some(p) => {
            env.insert("SKILLS_MCP_DENY".to_owned(), p.display().to_string().into());
        }
        None if args.iter().any(|a| a == "--no-deny") => {
            eprintln!("warning: running without a deny list (--no-deny)");
        }
        None => {
            return Err("no deny list: create ~/.config/skills-view-mcp/deny (values never to \
                        show, one per line, mode 0600) or set SKILLS_MCP_DENY; --no-deny to run \
                        anyway"
                .to_owned());
        }
    }
    let mcp = serde_json::json!({"mcpServers": {"skills": {
        "type": "stdio",
        "command": exe.display().to_string(),
        "args": ["serve", "--stdio", "--token-file", token_file.display().to_string()],
        "env": env,
    }}});
    let mcp_file = dir.join("mcp.json");
    write_private(&mcp_file, &mcp.to_string())?;
    let prompt_file = dir.join("agent.md");
    write_private(&prompt_file, &body)?;
    let prompt = format!(
        "You are the `{}` agent. Analyse these sessions: {}. The model you run on was requested as `{model}`; pass it to run_open. Follow your procedure exactly, from calibration_get through run_close. Use only the skills MCP tools.",
        agent.as_str(),
        ids.join(", ")
    );
    let mut cmd = std::process::Command::new("claude");
    cmd.current_dir(&work)
        .env_clear()
        .envs(claude_env(&config))
        .args([
            "-p",
            &prompt,
            "--bare",
            "--tools",
            "",
            "--strict-mcp-config",
        ])
        .arg("--mcp-config")
        .arg(&mcp_file)
        .arg("--append-system-prompt-file")
        .arg(&prompt_file)
        .args([
            "--allowedTools",
            "mcp__skills",
            "--model",
            &model,
            "--output-format",
            "json",
        ]);
    if args.iter().any(|a| a == "--dry-run") {
        // Never print `cmd` with Debug: it includes the environment, and
        // the router token is in it.
        let shown: Vec<String> = cmd
            .get_args()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        eprintln!(
            "dry run; would run in {}: claude {}",
            work.display(),
            shown.join(" ")
        );
        return Ok(());
    }
    let started = time::OffsetDateTime::now_utc();
    let out = cmd.output().map_err(|e| format!("claude: {e}"))?;
    let _ = std::fs::remove_file(&token_file);
    let stdout = String::from_utf8_lossy(&out.stdout);
    let result: serde_json::Value = serde_json::from_str(stdout.trim()).unwrap_or_default();
    let cc_session = result
        .get("session_id")
        .and_then(serde_json::Value::as_str)
        .unwrap_or_default()
        .to_owned();
    eprintln!(
        "claude exited {} · turns {} · session {} · transcript under {}",
        out.status,
        result
            .get("num_turns")
            .map_or_else(String::new, ToString::to_string),
        cc_session,
        config.display()
    );
    if !out.status.success() || result.get("is_error") == Some(&serde_json::Value::Bool(true)) {
        eprintln!("{}", String::from_utf8_lossy(&out.stderr));
        eprintln!(
            "{}",
            result
                .get("result")
                .and_then(serde_json::Value::as_str)
                .unwrap_or(&stdout)
        );
    }
    record_runs(
        &agent,
        started,
        &cc_session,
        &model,
        arg(args, "--server").as_deref().map(Path::new),
    )
}

#[tokio::main]
async fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let r = match args.first().map(String::as_str) {
        Some("serve") if args.iter().any(|a| a == "--stdio") => {
            let token = arg(&args, "--token-file")
                .map(|p| std::fs::read_to_string(p).map_err(|e| e.to_string()))
                .transpose()
                .and_then(|t| {
                    t.or_else(|| std::env::var("SKILLS_MCP_TOKEN").ok())
                        .ok_or_else(|| "SKILLS_MCP_TOKEN or --token-file is required".to_owned())
                });
            match token {
                Ok(t) => tokio::task::spawn_blocking(move || serve_stdio(t.trim()))
                    .await
                    .map_err(|e| e.to_string())
                    .and_then(|r| r),
                Err(e) => Err(e),
            }
        }
        Some("serve") => match arg(&args, "--http") {
            Some(addr) => serve_http(&addr).await,
            None => Err("serve needs --stdio or --http <addr>".to_owned()),
        },
        Some("keygen") => args
            .get(1)
            .ok_or_else(|| "keygen <dir>".to_owned())
            .and_then(|d| keygen(Path::new(d))),
        Some("mint") => mint(&args),
        Some("inspect") => args
            .get(1)
            .ok_or_else(|| "inspect <token>".to_owned())
            .and_then(|t| inspect(t)),
        Some("routed") => routed(&args),
        Some("commit-run") => commit_run(&args),
        Some("analyze") => analyze(&args),
        _ => Err("usage: skills-view-mcp serve --stdio | serve --http <addr> | keygen <dir> | mint … | inspect <token> | routed … | commit-run --run <id> | analyze …".to_owned()),
    };
    match r {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("skills-view-mcp: {e}");
            ExitCode::FAILURE
        }
    }
}
