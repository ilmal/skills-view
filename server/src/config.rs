//! Server settings, read once from the environment.

use std::env;
use std::net::SocketAddr;
use std::path::PathBuf;

use crate::types::HostName;

/// Validated settings. Optional inputs that do not exist on disk read as `None`.
#[derive(Debug, Clone)]
pub struct Config {
    /// The skills repo (`SKILLS_REPO`).
    pub repo: PathBuf,
    /// `$SKILLS_DATA/usage.log`.
    pub usage_log: Option<PathBuf>,
    /// `$SKILLS_DATA/showcase.json`.
    pub showcase: Option<PathBuf>,
    /// A Claude Code `~/.claude/projects` (`CC_PROJECTS`).
    pub cc_projects: Option<PathBuf>,
    /// `$CCR_LOG_DIR/request-logs.sqlite`.
    pub gateway_db: Option<PathBuf>,
    /// Label for the transcripts' machine (`TRACE_HOST`, default: hostname).
    pub trace_host: HostName,
    /// The git work tree holding `analysis/` (`ANALYSIS_REPO`, default `SKILLS_REPO`).
    pub analysis_repo: PathBuf,
    /// The built web UI (`WEB_DIR`).
    pub web_dir: PathBuf,
    /// The skill-navigator logs (`SKILLS_NAV_DIR`, default `/data/skill-nav`).
    pub nav_dir: Option<PathBuf>,
    /// Listen address (`BIND`, default `0.0.0.0:8080`).
    pub bind: SocketAddr,
}

fn existing(p: PathBuf) -> Option<PathBuf> {
    p.exists().then_some(p)
}

fn var(name: &str) -> Option<String> {
    env::var(name).ok().filter(|v| !v.is_empty())
}

fn hostname() -> String {
    std::fs::read_to_string("/etc/hostname")
        .map(|s| s.trim().to_owned())
        .ok()
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "localhost".to_owned())
}

impl Config {
    /// Read the environment.
    pub fn from_env() -> Result<Self, String> {
        let repo = PathBuf::from(var("SKILLS_REPO").ok_or("SKILLS_REPO is required")?);
        if !repo.is_dir() {
            return Err(format!("SKILLS_REPO {} is not a directory", repo.display()));
        }
        let data = var("SKILLS_DATA").map(PathBuf::from);
        let analysis_repo = var("ANALYSIS_REPO").map_or_else(|| repo.clone(), PathBuf::from);
        Ok(Self {
            repo,
            usage_log: data.as_ref().and_then(|d| existing(d.join("usage.log"))),
            showcase: data
                .as_ref()
                .and_then(|d| existing(d.join("showcase.json"))),
            cc_projects: var("CC_PROJECTS").map(PathBuf::from).and_then(existing),
            gateway_db: var("CCR_LOG_DIR")
                .and_then(|d| existing(PathBuf::from(d).join("request-logs.sqlite"))),
            trace_host: HostName::parse(var("TRACE_HOST").unwrap_or_else(hostname))
                .map_err(|e| e.to_string())?,
            analysis_repo,
            web_dir: PathBuf::from(var("WEB_DIR").unwrap_or_else(|| "web/dist".to_owned())),
            nav_dir: var("SKILLS_NAV_DIR")
                .map(PathBuf::from)
                .or_else(|| data.as_ref().map(|d| d.join("skill-nav")))
                .and_then(existing),
            bind: var("BIND")
                .unwrap_or_else(|| "0.0.0.0:8080".to_owned())
                .parse()
                .map_err(|e| format!("BIND: {e}"))?,
        })
    }
}
