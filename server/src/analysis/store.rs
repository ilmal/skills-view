//! The analysis store: plain text in git, under `analysis/` in the skills
//! repo. This module is the only writer. Agents reach it through MCP tools,
//! never through git or the file system, so every rule below holds no matter
//! what an agent sends:
//!
//! - Only paths under `analysis/` are ever written or committed.
//! - Every write needs an open run, and only the subject that opened a run
//!   may write in it.
//! - `meta` (provenance) and evidence stamps come from the server.
//! - Evidence is append-only; body edits and status changes are recorded in
//!   `meta.history` with the value before.
//! - A run's writes become one commit when it closes, authored by the
//!   server, signed when a signing key is configured.
//!
//! Files are Markdown: a JSON front matter that is the record (parsed
//! strictly), then a rendering of it for people reading the repo, which is
//! never parsed.

use std::fmt::Write as _;
use std::fs;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, SystemTime};

use serde::Serialize;
use serde::de::DeserializeOwned;

use super::model::{
    AgentName, Body, BodyPatch, Calibration, Change, CommitSha, Created, Evidence, Finding,
    FindingId, FindingKey, FindingStatus, Meta, Note, Prose, Run, RunId, RunNote, RunState,
    Stamped, Subject, Write,
};
use crate::types::{IsoTimestamp, ModelId, ShortSessionId};

const DIR: &str = "analysis";
const OPEN: &str = "---json\n";
const CLOSE: &str = "\n---\n";
/// A lock older than this is from a crashed writer.
const STALE: Duration = Duration::from_secs(600);
/// Evidence steps per entry.
const MAX_STEPS: usize = 50;
/// Sessions per run.
const MAX_SUBJECT: usize = 50;

/// Why a store operation was refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StoreError {
    /// No such run.
    NoRun(RunId),
    /// The run is closed.
    Closed(RunId),
    /// The run belongs to another subject.
    NotOwner {
        /// The run.
        run: RunId,
        /// Its owner.
        owner: Subject,
    },
    /// No such finding.
    NoFinding(FindingId),
    /// Input broke a rule (too many steps, empty patch, …).
    Invalid(String),
    /// A stored file does not parse.
    Corrupt(PathBuf, String),
    /// File system or git failed.
    Io(String),
}

impl std::fmt::Display for StoreError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NoRun(r) => write!(f, "no run {}", r.as_str()),
            Self::Closed(r) => write!(f, "run {} is closed", r.as_str()),
            Self::NotOwner { run, owner } => write!(
                f,
                "run {} belongs to {}; only it may write there",
                run.as_str(),
                owner.as_str()
            ),
            Self::NoFinding(i) => write!(f, "no finding {}", i.as_str()),
            Self::Invalid(m) => write!(f, "invalid: {m}"),
            Self::Corrupt(p, m) => write!(f, "{} does not parse: {m}", p.display()),
            Self::Io(m) => write!(f, "{m}"),
        }
    }
}

impl std::error::Error for StoreError {}

fn io(e: impl std::fmt::Display) -> StoreError {
    StoreError::Io(e.to_string())
}

/// How the server commits.
#[derive(Debug, Clone)]
pub struct Committer {
    /// Author name.
    pub name: String,
    /// Author email.
    pub email: String,
    /// An SSH private key to sign with (`gpg.format=ssh`), if any.
    pub signing_key: Option<PathBuf>,
}

impl Default for Committer {
    fn default() -> Self {
        Self {
            name: "skills-analysis".to_owned(),
            email: "skills-analysis@localhost".to_owned(),
            signing_key: None,
        }
    }
}

/// The store over one git work tree.
#[derive(Debug, Clone)]
pub struct Store {
    root: PathBuf,
    committer: Committer,
}

/// Something serialisable that renders itself for people.
trait Record: Serialize + DeserializeOwned {
    fn render(&self) -> String;
}

fn write_record<T: Record>(path: &Path, v: &T) -> Result<(), StoreError> {
    let json = serde_json::to_string_pretty(v).map_err(io)?;
    let text = format!("{OPEN}{json}{CLOSE}\n{}", v.render());
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).map_err(io)?;
    }
    // Write beside and rename, so a reader never sees half a file.
    let tmp = path.with_extension("md.tmp");
    let mut f = fs::File::create(&tmp).map_err(io)?;
    f.write_all(text.as_bytes()).map_err(io)?;
    f.sync_all().map_err(io)?;
    fs::rename(&tmp, path).map_err(io)
}

fn read_record<T: Record>(path: &Path) -> Result<T, StoreError> {
    let text = fs::read_to_string(path).map_err(io)?;
    let corrupt = |m: &str| StoreError::Corrupt(path.to_path_buf(), m.to_owned());
    let rest = text
        .strip_prefix(OPEN)
        .ok_or_else(|| corrupt("no front matter"))?;
    let end = rest
        .find(CLOSE)
        .ok_or_else(|| corrupt("front matter not closed"))?;
    let json = rest.get(..end).ok_or_else(|| corrupt("front matter"))?;
    serde_json::from_str(json).map_err(|e| corrupt(&e.to_string()))
}

fn md_escape(s: &str) -> String {
    s.replace('<', "&lt;").replace('>', "&gt;")
}

impl Record for Finding {
    fn render(&self) -> String {
        let b = &self.body;
        let mut out = format!(
            "# {}\n\n`{}` · {:?} · {:?} · {:?}\n\n",
            md_escape(b.claim.as_str()),
            self.meta.id.as_str(),
            b.kind,
            b.severity,
            b.status
        );
        if !b.skills.is_empty() {
            let names: Vec<&str> = b
                .skills
                .iter()
                .map(crate::types::SkillName::as_str)
                .collect();
            let _ = write!(out, "Skills: {}\n\n", names.join(", "));
        }
        let _ = write!(out, "## Why\n\n{}\n\n", md_escape(b.why.as_str()));
        let _ = write!(
            out,
            "## Proposed fix ({:?})\n\n{}\n\n## Evidence\n\n",
            b.proposed_fix.kind,
            md_escape(b.proposed_fix.text.as_str())
        );
        for e in &self.evidence {
            let _ = writeln!(
                out,
                "- `{}` turns {:?}: {} — {} ({}, {})",
                e.trace.as_str(),
                e.steps,
                md_escape(e.metric.as_str()),
                md_escape(e.note.as_str()),
                e.by.as_str(),
                e.run.as_str()
            );
        }
        let _ = write!(
            out,
            "\nCreated {} by {} in {}.\n",
            self.meta.created.at.as_str(),
            self.meta.created.by.as_str(),
            self.meta.created.run.as_str()
        );
        out
    }
}

impl Record for Run {
    fn render(&self) -> String {
        let sessions: Vec<&str> = self.subject.iter().map(ShortSessionId::as_str).collect();
        let mut out = format!(
            "# Run {}\n\n{} ({}) · {:?} · sessions {}\n\n",
            self.id.as_str(),
            self.agent.as_str(),
            self.by.as_str(),
            self.state,
            sessions.join(", ")
        );
        if let Some(s) = &self.summary {
            let _ = write!(out, "## Summary\n\n{}\n\n", md_escape(s.as_str()));
        }
        if !self.notes.is_empty() {
            out.push_str("## Notes\n\n");
            for n in &self.notes {
                let _ = writeln!(out, "- {} {}", n.at.as_str(), md_escape(n.text.as_str()));
            }
            out.push('\n');
        }
        if !self.writes.is_empty() {
            out.push_str("## Writes\n\n");
            for w in &self.writes {
                let _ = writeln!(
                    out,
                    "- {} {} {}",
                    w.at.as_str(),
                    w.op,
                    w.finding.as_ref().map_or("", FindingId::as_str)
                );
            }
        }
        out
    }
}

/// Calibration notes for one agent, oldest first.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct CalibrationFile {
    agent: Option<AgentName>,
    notes: Vec<Calibration>,
}

impl Record for CalibrationFile {
    fn render(&self) -> String {
        let mut out = format!(
            "# Calibration: {}\n\n",
            self.agent.as_ref().map_or("", AgentName::as_str)
        );
        for n in &self.notes {
            let _ = writeln!(
                out,
                "- {} {}{}: {}",
                n.at.as_str(),
                n.by.as_str(),
                n.finding
                    .as_ref()
                    .map_or(String::new(), |f| format!(" on {}", f.as_str())),
                md_escape(n.text.as_str())
            );
        }
        out
    }
}

/// Filter for listing findings.
#[derive(Debug, Clone, Default)]
pub struct FindingFilter {
    /// Only this status.
    pub status: Option<FindingStatus>,
    /// Only findings with evidence from this session.
    pub trace: Option<ShortSessionId>,
    /// Only findings naming this skill.
    pub skill: Option<crate::types::SkillName>,
}

/// An exclusive lock on the store across processes, released on drop.
struct Lock(PathBuf);

impl Lock {
    fn take(root: &Path) -> Result<Self, StoreError> {
        let p = root.join(".git").join("skills-analysis.lock");
        for _ in 0..200 {
            match fs::OpenOptions::new().write(true).create_new(true).open(&p) {
                Ok(_) => return Ok(Self(p)),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                    let stale = fs::metadata(&p)
                        .and_then(|m| m.modified())
                        .ok()
                        .and_then(|t| SystemTime::now().duration_since(t).ok())
                        .is_some_and(|age| age > STALE);
                    if stale {
                        let _ = fs::remove_file(&p);
                    } else {
                        std::thread::sleep(Duration::from_millis(50));
                    }
                }
                Err(e) => return Err(io(e)),
            }
        }
        Err(StoreError::Io("store is busy".to_owned()))
    }
}

impl Drop for Lock {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

impl Store {
    /// A store in the git work tree `root`.
    pub fn open(root: &Path, committer: Committer) -> Result<Self, StoreError> {
        if !root.join(".git").exists() {
            return Err(StoreError::Io(format!(
                "{} is not a git work tree",
                root.display()
            )));
        }
        Ok(Self {
            root: root.to_path_buf(),
            committer,
        })
    }

    fn dir(&self) -> PathBuf {
        self.root.join(DIR)
    }

    fn run_path(&self, id: &RunId) -> PathBuf {
        self.dir()
            .join("runs")
            .join(id.month_dir())
            .join(format!("{}.md", id.as_str()))
    }

    fn finding_path(&self, id: &FindingId) -> PathBuf {
        self.dir()
            .join("findings")
            .join(format!("{}.md", id.as_str()))
    }

    fn calibration_path(&self, agent: &AgentName) -> PathBuf {
        self.dir()
            .join("calibration")
            .join(format!("{}.md", agent.as_str()))
    }

    fn git(&self, args: &[&str]) -> Result<String, StoreError> {
        let out = Command::new("git")
            .arg("-C")
            .arg(&self.root)
            .args(args)
            .output()
            .map_err(io)?;
        if out.status.success() {
            Ok(String::from_utf8_lossy(&out.stdout).trim().to_owned())
        } else {
            Err(StoreError::Io(format!(
                "git {}: {}",
                args.first().unwrap_or(&""),
                String::from_utf8_lossy(&out.stderr).trim()
            )))
        }
    }

    fn head(&self) -> Option<CommitSha> {
        self.git(&["rev-parse", "HEAD"])
            .ok()
            .and_then(|s| CommitSha::parse(s).ok())
    }

    /// Commit exactly `paths` (all under `analysis/`) as the server.
    fn commit(&self, paths: &[PathBuf], message: &str) -> Result<Option<CommitSha>, StoreError> {
        let dir = self.dir();
        let mut rel = Vec::new();
        for p in paths {
            if !p.starts_with(&dir) {
                return Err(StoreError::Invalid(format!(
                    "refusing to commit {} outside {DIR}/",
                    p.display()
                )));
            }
            let r = p
                .strip_prefix(&self.root)
                .map_err(io)?
                .to_string_lossy()
                .into_owned();
            rel.push(r);
        }
        if rel.is_empty() {
            return Ok(None);
        }
        let mut add = vec!["add", "--"];
        add.extend(rel.iter().map(String::as_str));
        self.git(&add)?;
        let name = format!("user.name={}", self.committer.name);
        let email = format!("user.email={}", self.committer.email);
        let mut args: Vec<String> = vec!["-c".into(), name, "-c".into(), email];
        if let Some(k) = &self.committer.signing_key {
            args.extend([
                "-c".into(),
                "gpg.format=ssh".into(),
                "-c".into(),
                format!("user.signingkey={}", k.display()),
                "commit".into(),
                "-S".into(),
            ]);
        } else {
            args.extend(["-c".into(), "commit.gpgsign=false".into(), "commit".into()]);
        }
        args.extend([
            "--no-verify".into(),
            "-q".into(),
            "-m".into(),
            message.to_owned(),
            "--".into(),
        ]);
        args.extend(rel.iter().cloned());
        let refs: Vec<&str> = args.iter().map(String::as_str).collect();
        if let Err(e) = self.git(&refs) {
            // Leave the index as it was; the caller restores the files.
            let mut reset = vec!["reset", "-q", "--"];
            reset.extend(rel.iter().map(String::as_str));
            let _ = self.git(&reset);
            return Err(e);
        }
        Ok(self.head())
    }

    /// Run id → the newest commit naming it in a `Run:` trailer.
    fn run_commits(&self) -> std::collections::HashMap<String, CommitSha> {
        let mut out = std::collections::HashMap::new();
        let log = self
            .git(&[
                "log",
                "--format=%H %(trailers:key=Run,valueonly,separator=%x20)",
                "--",
                DIR,
            ])
            .unwrap_or_else(|e| {
                // Not fatal for reads, but never silent: runs would show no commit.
                eprintln!("analysis store: cannot read run commits: {e}");
                String::new()
            });
        for line in log.lines() {
            let mut parts = line.split_whitespace();
            if let (Some(sha), Some(run)) = (parts.next(), parts.next())
                && let Ok(sha) = CommitSha::parse(sha)
            {
                out.entry(run.to_owned()).or_insert(sha);
            }
        }
        out
    }

    /// A run.
    pub fn run(&self, id: &RunId) -> Result<Run, StoreError> {
        let p = self.run_path(id);
        if !p.exists() {
            return Err(StoreError::NoRun(id.clone()));
        }
        let mut r: Run = read_record(&p)?;
        if r.state == RunState::Closed {
            r.commit = self.run_commits().remove(r.id.as_str());
        }
        Ok(r)
    }

    /// Runs, newest first, at most `limit`.
    #[must_use]
    pub fn runs(&self, limit: usize) -> Vec<Run> {
        let mut files = Vec::new();
        collect(&self.dir().join("runs"), &mut files);
        files.sort();
        files.reverse();
        let commits = self.run_commits();
        files
            .into_iter()
            .take(limit)
            .filter_map(|p| read_record::<Run>(&p).ok())
            .map(|mut r| {
                r.commit = commits.get(r.id.as_str()).cloned();
                r
            })
            .collect()
    }

    /// A finding.
    pub fn finding(&self, id: &FindingId) -> Result<Finding, StoreError> {
        let p = self.finding_path(id);
        if !p.exists() {
            return Err(StoreError::NoFinding(id.clone()));
        }
        read_record(&p)
    }

    /// Findings matching `f`, most severe first.
    #[must_use]
    pub fn findings(&self, f: &FindingFilter) -> Vec<Finding> {
        let mut files = Vec::new();
        collect(&self.dir().join("findings"), &mut files);
        let mut out: Vec<Finding> = files
            .into_iter()
            .filter_map(|p| read_record::<Finding>(&p).ok())
            .filter(|x| f.status.is_none_or(|s| x.body.status == s))
            .filter(|x| {
                f.trace
                    .as_ref()
                    .is_none_or(|t| x.evidence.iter().any(|e| &e.trace == t))
            })
            .filter(|x| f.skill.as_ref().is_none_or(|s| x.body.skills.contains(s)))
            .collect();
        out.sort_by(|a, b| {
            b.body
                .severity
                .cmp(&a.body.severity)
                .then(b.evidence.len().cmp(&a.evidence.len()))
        });
        out
    }

    /// The open run `id`, if `by` owns it.
    fn owned(&self, by: &Subject, id: &RunId) -> Result<Run, StoreError> {
        let r = self.run(id)?;
        if &r.by != by {
            return Err(StoreError::NotOwner {
                run: id.clone(),
                owner: r.by,
            });
        }
        if r.state != RunState::Open {
            return Err(StoreError::Closed(id.clone()));
        }
        Ok(r)
    }

    fn record(
        &self,
        run: &mut Run,
        op: &str,
        finding: Option<&FindingId>,
    ) -> Result<(), StoreError> {
        run.writes.push(Write {
            at: IsoTimestamp::now(),
            op: op.to_owned(),
            finding: finding.cloned(),
        });
        write_record(&self.run_path(&run.id), run)
    }

    /// Open a run for `agent` over `subject`, owned by `by`.
    pub fn open_run(
        &self,
        by: &Subject,
        agent: &AgentName,
        subject: Vec<ShortSessionId>,
        model: Option<ModelId>,
    ) -> Result<Run, StoreError> {
        if subject.is_empty() || subject.len() > MAX_SUBJECT {
            return Err(StoreError::Invalid(format!(
                "a run covers 1–{MAX_SUBJECT} sessions"
            )));
        }
        if by.is_agent() && by.as_str() != format!("agent:{}", agent.as_str()) {
            return Err(StoreError::Invalid(format!(
                "{} may only open runs as itself",
                by.as_str()
            )));
        }
        let _lock = Lock::take(&self.root)?;
        let now = time::OffsetDateTime::now_utc();
        let mut bytes = [0u8; 2];
        rand_core::RngCore::fill_bytes(&mut rand_core::OsRng, &mut bytes);
        let id = RunId::mint(agent, now, u16::from_be_bytes(bytes))
            .ok_or_else(|| StoreError::Invalid("cannot mint a run id".to_owned()))?;
        let run = Run {
            id,
            agent: agent.clone(),
            by: by.clone(),
            subject,
            opened: IsoTimestamp::now(),
            closed: None,
            state: RunState::Open,
            model,
            routed: Vec::new(),
            skills_commit: self.head(),
            notes: Vec::new(),
            writes: Vec::new(),
            summary: None,
            commit: None,
        };
        write_record(&self.run_path(&run.id), &run)?;
        Ok(run)
    }

    /// Add a note to the run log.
    pub fn note(&self, by: &Subject, run: &RunId, text: Note) -> Result<(), StoreError> {
        let _lock = Lock::take(&self.root)?;
        let mut r = self.owned(by, run)?;
        r.notes.push(RunNote {
            at: IsoTimestamp::now(),
            text,
        });
        self.record(&mut r, "run_note", None)
    }

    /// Fail early when writes could not be committed: `git` must run here
    /// and the tree must be a work tree. Call before handing out write tools.
    pub fn check_writable(&self) -> Result<(), StoreError> {
        self.git(&["rev-parse", "--is-inside-work-tree"])
            .map(|_| ())
    }

    /// Close the run and commit everything it wrote. If the commit fails the
    /// run file is put back as it was (still open), so a run is never left
    /// marked closed with nothing committed.
    pub fn close_run(&self, by: &Subject, run: &RunId, summary: Prose) -> Result<Run, StoreError> {
        let _lock = Lock::take(&self.root)?;
        let mut r = self.owned(by, run)?;
        let path = self.run_path(&r.id);
        let before = std::fs::read(&path).map_err(io)?;
        r.summary = Some(summary);
        r.closed = Some(IsoTimestamp::now());
        r.state = RunState::Closed;
        self.record(&mut r, "run_close", None)?;
        match self.commit_files(&r) {
            Ok(c) => {
                r.commit = c;
                Ok(r)
            }
            Err(e) => {
                std::fs::write(&path, before).map_err(io)?;
                Err(e)
            }
        }
    }

    /// Commit a closed run that has no commit yet (its close failed to
    /// commit under an older build, or git was missing). Idempotent.
    pub fn commit_run(&self, run: &RunId) -> Result<Run, StoreError> {
        let _lock = Lock::take(&self.root)?;
        let mut r = self.run(run)?;
        if r.state != RunState::Closed {
            return Err(StoreError::Invalid(format!(
                "run {} is still open",
                r.id.as_str()
            )));
        }
        if r.commit.is_none() {
            r.commit = self.commit_files(&r)?;
        }
        Ok(r)
    }

    fn commit_files(&self, r: &Run) -> Result<Option<CommitSha>, StoreError> {
        let mut paths = vec![self.run_path(&r.id)];
        let mut touched: Vec<&FindingId> =
            r.writes.iter().filter_map(|w| w.finding.as_ref()).collect();
        touched.sort();
        touched.dedup();
        paths.extend(touched.iter().map(|f| self.finding_path(f)));
        let message = format!(
            "analysis: run {} ({}), {} findings touched\n\nRun: {}\nBy: {}",
            r.id.as_str(),
            r.agent.as_str(),
            touched.len(),
            r.id.as_str(),
            r.by.as_str()
        );
        // The file never records its own commit (that would leave it dirty);
        // readers find it by the `Run:` trailer.
        self.commit(&paths, &message)
    }

    /// Record the models the router used for a run (harness, after the run).
    pub fn set_routed(&self, run: &RunId, routed: Vec<ModelId>) -> Result<Run, StoreError> {
        let _lock = Lock::take(&self.root)?;
        let mut r = self.run(run)?;
        r.routed = routed;
        let committed = r.commit.take();
        let p = self.run_path(&r.id);
        let before = std::fs::read(&p).map_err(io)?;
        write_record(&p, &r)?;
        match self.commit(
            std::slice::from_ref(&p),
            &format!(
                "analysis: run {} routed models\n\nRun: {}",
                r.id.as_str(),
                r.id.as_str()
            ),
        ) {
            Ok(c) => {
                r.commit = c.or(committed);
                Ok(r)
            }
            Err(e) => {
                std::fs::write(&p, before).map_err(io)?;
                Err(e)
            }
        }
    }

    /// Create a finding, or add the evidence to the one with the same key.
    /// Returns the finding and whether it was new.
    pub fn create_finding(
        &self,
        by: &Subject,
        run: &RunId,
        key: FindingKey,
        mut body: Body,
        evidence: Vec<Evidence>,
    ) -> Result<(Finding, bool), StoreError> {
        check_evidence(&evidence)?;
        let _lock = Lock::take(&self.root)?;
        let mut r = self.owned(by, run)?;
        let id = FindingId::of(&key);
        let p = self.finding_path(&id);
        let now = IsoTimestamp::now();
        let stamp = |e: Evidence| Stamped::new(e, run.clone(), by.clone(), now.clone());
        let (f, new) = if p.exists() {
            let mut f: Finding = read_record(&p)?;
            for e in evidence {
                f.evidence.push(stamp(e));
            }
            f.meta.history.push(Change {
                at: now.clone(),
                by: by.clone(),
                run: run.clone(),
                field: "evidence".to_owned(),
                from: None,
            });
            (f, false)
        } else {
            // A new finding always starts open, whatever the agent sent.
            body.status = FindingStatus::Open;
            let f = Finding {
                meta: Meta {
                    id: id.clone(),
                    key,
                    created: Created {
                        at: now.clone(),
                        by: by.clone(),
                        run: run.clone(),
                        skills_commit: self.head(),
                    },
                    history: Vec::new(),
                    fix_commit: None,
                },
                body,
                evidence: evidence.into_iter().map(stamp).collect(),
            };
            (f, true)
        };
        write_record(&p, &f)?;
        self.record(
            &mut r,
            if new {
                "finding_create"
            } else {
                "finding_merge"
            },
            Some(&id),
        )?;
        Ok((f, new))
    }

    /// Edit a finding's body; each changed field is recorded with its old value.
    pub fn update_body(
        &self,
        by: &Subject,
        run: &RunId,
        id: &FindingId,
        patch: BodyPatch,
    ) -> Result<Finding, StoreError> {
        let _lock = Lock::take(&self.root)?;
        let mut r = self.owned(by, run)?;
        let mut f = self.finding(id)?;
        let now = IsoTimestamp::now();
        let mut changes = Vec::new();
        let mut change = |field: &str, from: serde_json::Value| {
            changes.push(Change {
                at: now.clone(),
                by: by.clone(),
                run: run.clone(),
                field: field.to_owned(),
                from: Some(from),
            });
        };
        let b = &mut f.body;
        if let Some(v) = patch.severity
            && v != b.severity
        {
            change("severity", j(&b.severity));
            b.severity = v;
        }
        if let Some(v) = patch.skills
            && v != b.skills
        {
            change("skills", j(&b.skills));
            b.skills = v;
        }
        if let Some(v) = patch.claim
            && v != b.claim
        {
            change("claim", j(&b.claim));
            b.claim = v;
        }
        if let Some(v) = patch.why
            && v != b.why
        {
            change("why", j(&b.why));
            b.why = v;
        }
        if let Some(v) = patch.proposed_fix
            && v != b.proposed_fix
        {
            change("proposed_fix", j(&b.proposed_fix));
            b.proposed_fix = v;
        }
        if changes.is_empty() {
            return Err(StoreError::Invalid("the patch changes nothing".to_owned()));
        }
        f.meta.history.extend(changes);
        write_record(&self.finding_path(id), &f)?;
        self.record(&mut r, "finding_update", Some(id))?;
        Ok(f)
    }

    /// Append evidence to a finding.
    pub fn add_evidence(
        &self,
        by: &Subject,
        run: &RunId,
        id: &FindingId,
        evidence: Vec<Evidence>,
    ) -> Result<Finding, StoreError> {
        check_evidence(&evidence)?;
        if evidence.is_empty() {
            return Err(StoreError::Invalid("no evidence given".to_owned()));
        }
        let _lock = Lock::take(&self.root)?;
        let mut r = self.owned(by, run)?;
        let mut f = self.finding(id)?;
        let now = IsoTimestamp::now();
        for e in evidence {
            f.evidence
                .push(Stamped::new(e, run.clone(), by.clone(), now.clone()));
        }
        f.meta.history.push(Change {
            at: now,
            by: by.clone(),
            run: run.clone(),
            field: "evidence".to_owned(),
            from: None,
        });
        write_record(&self.finding_path(id), &f)?;
        self.record(&mut r, "finding_evidence", Some(id))?;
        Ok(f)
    }

    /// Change a finding's status.
    pub fn set_status(
        &self,
        by: &Subject,
        run: &RunId,
        id: &FindingId,
        status: FindingStatus,
        fix_commit: Option<CommitSha>,
    ) -> Result<Finding, StoreError> {
        let _lock = Lock::take(&self.root)?;
        let mut r = self.owned(by, run)?;
        let mut f = self.finding(id)?;
        // Accepting and fixing are the user's (and later the executor's)
        // judgement; an agent may only reopen, reject or mark duplicates.
        if by.is_agent() && matches!(status, FindingStatus::Accepted | FindingStatus::Fixed) {
            return Err(StoreError::Invalid(format!(
                "{} may not set {status:?}; that is the user's call",
                by.as_str()
            )));
        }
        if status == FindingStatus::Fixed && fix_commit.is_none() {
            return Err(StoreError::Invalid("fixed needs fix_commit".to_owned()));
        }
        if f.body.status == status && fix_commit.is_none() {
            return Err(StoreError::Invalid(format!("already {status:?}")));
        }
        f.meta.history.push(Change {
            at: IsoTimestamp::now(),
            by: by.clone(),
            run: run.clone(),
            field: "status".to_owned(),
            from: serde_json::to_value(f.body.status).ok(),
        });
        f.body.status = status;
        if fix_commit.is_some() {
            f.meta.fix_commit = fix_commit;
        }
        write_record(&self.finding_path(id), &f)?;
        self.record(&mut r, "finding_status", Some(id))?;
        Ok(f)
    }

    /// The calibration notes for `agent`.
    #[must_use]
    pub fn calibration(&self, agent: &AgentName) -> Vec<Calibration> {
        read_record::<CalibrationFile>(&self.calibration_path(agent)).map_or_default(|c| c.notes)
    }

    /// Append a calibration note and commit it (user only; checked by scope).
    pub fn calibrate(
        &self,
        by: &Subject,
        agent: &AgentName,
        finding: Option<FindingId>,
        text: Note,
    ) -> Result<(), StoreError> {
        let _lock = Lock::take(&self.root)?;
        let p = self.calibration_path(agent);
        let mut c = read_record::<CalibrationFile>(&p).unwrap_or_default();
        c.agent = Some(agent.clone());
        c.notes.push(Calibration {
            at: IsoTimestamp::now(),
            by: by.clone(),
            finding,
            text,
        });
        write_record(&p, &c)?;
        self.commit(
            &[p],
            &format!(
                "analysis: calibrate {}\n\nBy: {}",
                agent.as_str(),
                by.as_str()
            ),
        )?;
        Ok(())
    }
}

/// A field's value as JSON, for `Change::from`.
fn j<T: Serialize>(v: &T) -> serde_json::Value {
    serde_json::to_value(v).unwrap_or(serde_json::Value::Null)
}

fn check_evidence(ev: &[Evidence]) -> Result<(), StoreError> {
    if ev.len() > 20 {
        return Err(StoreError::Invalid(
            "at most 20 evidence entries per call".to_owned(),
        ));
    }
    if ev.iter().any(|e| e.steps.len() > MAX_STEPS) {
        return Err(StoreError::Invalid(format!(
            "at most {MAX_STEPS} steps per evidence entry"
        )));
    }
    Ok(())
}

fn collect(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(rd) = fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let p = e.path();
        if p.is_dir() {
            collect(&p, out);
        } else if p.extension().is_some_and(|x| x == "md") {
            out.push(p);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::model::{Claim, FindingType, FixKind, Metric, ProposedFix, Severity};
    use super::*;

    fn repo() -> Option<(PathBuf, Store)> {
        static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let root = std::env::temp_dir().join(format!("sv-store-{}-{n}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).ok()?;
        let ok = Command::new("git")
            .args(["init", "-q"])
            .current_dir(&root)
            .status()
            .ok()?
            .success();
        if !ok {
            return None;
        }
        fs::write(root.join("README.md"), "skills\n").ok()?;
        let _ = Command::new("git")
            .args([
                "-c",
                "user.name=t",
                "-c",
                "user.email=t@t",
                "-c",
                "commit.gpgsign=false",
            ])
            .args(["commit", "-qm", "init", "--allow-empty"])
            .current_dir(&root)
            .status();
        let s = Store::open(&root, Committer::default()).ok()?;
        Some((root, s))
    }

    fn body() -> Option<Body> {
        Some(Body {
            kind: FindingType::Infrastructure,
            severity: Severity::High,
            skills: Vec::new(),
            claim: Claim::parse("Router switches re-count the whole context").ok()?,
            why: Prose::parse("Turn 639 read 729k fresh after a provider change.").ok()?,
            proposed_fix: ProposedFix {
                kind: FixKind::Infrastructure,
                text: Prose::parse("Pin long sessions to one provider.").ok()?,
            },
            status: FindingStatus::Accepted,
        })
    }

    fn ev() -> Option<Evidence> {
        Some(Evidence {
            trace: ShortSessionId::parse("c08fee54").ok()?,
            steps: vec![639],
            metric: Metric::parse("+111.5k at turn 639").ok()?,
            note: Note::parse("cache_read 64 after deepseek -> glm").ok()?,
        })
    }

    /// The whole lifecycle; `None` only when a fixture fails to build.
    fn lifecycle(root: &Path, s: &Store) -> Option<()> {
        let agent = AgentName::parse("context").ok()?;
        let me = Subject::parse("agent:context").ok()?;
        let other = Subject::parse("agent:time").ok()?;
        let (b, e) = (body()?, ev()?);
        let sess = vec![e.trace.clone()];
        // An agent may only open runs as itself.
        assert!(s.open_run(&other, &agent, sess.clone(), None).is_err());
        let run = s.open_run(&me, &agent, sess, None).ok()?;
        let key = FindingKey::parse("infra:router-switch-recount").ok()?;
        let (f, new) = s
            .create_finding(&me, &run.id, key.clone(), b.clone(), vec![e.clone()])
            .ok()?;
        assert!(new);
        // FindingStatus forced to open; provenance set by the server.
        assert_eq!(f.body.status, FindingStatus::Open);
        assert_eq!(f.meta.created.by, me);
        assert_eq!(f.evidence.first().map(|x| &x.by), Some(&me));
        // Another subject cannot write in this run.
        assert!(matches!(
            s.add_evidence(&other, &run.id, &f.meta.id, vec![e.clone()]),
            Err(StoreError::NotOwner { .. })
        ));
        // Same key again merges.
        let again = s.create_finding(&me, &run.id, key, b, vec![e]);
        assert!(again.is_ok_and(|(f, new)| !new && f.evidence.len() == 2));
        // A body edit records the old value.
        let patch = BodyPatch {
            severity: Some(Severity::Medium),
            ..BodyPatch::default()
        };
        let upd = s.update_body(&me, &run.id, &f.meta.id, patch).ok()?;
        assert!(
            upd.meta
                .history
                .iter()
                .any(|c| c.field == "severity" && c.from == Some(serde_json::json!("high")))
        );
        let closed = s
            .close_run(&me, &run.id, Prose::parse("one finding").ok()?)
            .ok()?;
        assert!(closed.commit.is_some());
        // Closed runs refuse writes.
        assert!(matches!(
            s.note(&me, &run.id, Note::parse("late").ok()?),
            Err(StoreError::Closed(_))
        ));
        // The commit touched only analysis/, authored by the server.
        let files = s.git(&["show", "--name-only", "--format=", "HEAD"]).ok()?;
        assert_ne!(files, "");
        assert!(files.lines().all(|l| l.starts_with("analysis/")), "{files}");
        assert_eq!(
            s.git(&["log", "-1", "--format=%an"]).ok()?,
            "skills-analysis"
        );
        assert!(root.join("analysis/findings").exists());
        Some(())
    }

    #[test]
    fn run_lifecycle_provenance_and_ownership() {
        let Some((root, s)) = repo() else {
            return;
        };
        let done = lifecycle(&root, &s);
        let _ = fs::remove_dir_all(&root);
        assert!(done.is_some());
    }

    /// A close whose commit fails leaves the run open, its file as before
    /// and the index clean; a later close commits it.
    fn failed_close(root: &Path, s: &Store) -> Option<()> {
        let agent = AgentName::parse("time").ok()?;
        let me = Subject::parse("agent:time").ok()?;
        let run = s
            .open_run(
                &me,
                &agent,
                vec![ShortSessionId::parse("c08fee54").ok()?],
                None,
            )
            .ok()?;
        s.create_finding(
            &me,
            &run.id,
            FindingKey::parse("other:x/y").ok()?,
            body()?,
            vec![ev()?],
        )
        .ok()?;
        let broken = Store::open(
            root,
            Committer {
                signing_key: Some(root.join("no-such-key")),
                ..Committer::default()
            },
        )
        .ok()?;
        let before = fs::read(s.run_path(&run.id)).ok()?;
        assert!(
            broken
                .close_run(&me, &run.id, Prose::parse("x").ok()?)
                .is_err()
        );
        assert_eq!(fs::read(s.run_path(&run.id)).ok()?, before);
        assert_eq!(s.run(&run.id).ok()?.state, RunState::Open);
        assert_eq!(s.git(&["diff", "--cached", "--name-only"]).ok()?, "");
        assert!(matches!(s.commit_run(&run.id), Err(StoreError::Invalid(_))));
        let closed = s.close_run(&me, &run.id, Prose::parse("x").ok()?).ok()?;
        assert!(closed.commit.is_some());
        assert_eq!(s.commit_run(&run.id).ok()?.commit, closed.commit);
        Some(())
    }

    #[test]
    fn failed_commit_leaves_the_run_open() {
        let Some((root, s)) = repo() else {
            return;
        };
        let done = failed_close(&root, &s);
        let _ = fs::remove_dir_all(&root);
        assert!(done.is_some());
    }

    #[test]
    fn corrupt_files_are_reported_not_half_read() {
        let Some((root, s)) = repo() else {
            return;
        };
        let p = root.join("analysis/findings/f-000000000000.md");
        let _ = fs::create_dir_all(p.parent().unwrap_or(&root));
        let _ = fs::write(&p, "---json\n{\"meta\":1}\n---\n");
        let id = FindingId::parse("f-000000000000").ok();
        let Some(id) = id else { return };
        assert!(matches!(s.finding(&id), Err(StoreError::Corrupt(..))));
        let _ = fs::remove_dir_all(&root);
    }
}
