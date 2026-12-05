//! Walks a skills repo: always-on skills at the root, library skills under
//! `library/<domain>/`.

use std::fs;
use std::path::{Path, PathBuf};

use crate::api::Tier;
use crate::frontmatter::{self, Frontmatter, SkillFile};
use crate::types::{DomainName, FileName, RelPath, SkillName};

/// A skill folder found in the repo.
#[derive(Debug, Clone)]
pub struct SkillDir {
    /// Always-on or library.
    pub tier: Tier,
    /// Folder name.
    pub name: SkillName,
    /// `library/<domain>` folder as written, `None` for always-on.
    pub domain_folder: Option<String>,
    /// Display domain.
    pub domain: DomainName,
    /// Absolute folder.
    pub dir: PathBuf,
    /// `SKILL.md` relative to the repo.
    pub path: RelPath,
}

/// A skill folder with its SKILL.md parsed.
#[derive(Debug, Clone)]
pub struct LoadedSkill {
    /// Where it is.
    pub at: SkillDir,
    /// Parsed file.
    pub file: SkillFile,
    /// Validated fields.
    pub fm: Frontmatter,
}

fn is_dir(p: &Path) -> bool {
    p.is_dir()
}

fn subdirs(p: &Path) -> Vec<String> {
    let mut out: Vec<String> = fs::read_dir(p)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|n| !n.starts_with('.') && !n.starts_with('_') && is_dir(&p.join(n)))
        .collect();
    out.sort();
    out
}

fn capitalise(s: &str) -> String {
    let mut c = s.chars();
    c.next()
        .map_or_else(String::new, |f| f.to_uppercase().chain(c).collect())
}

fn skill_dir(
    repo: &Path,
    dir: PathBuf,
    tier: Tier,
    domain_folder: Option<String>,
) -> Option<SkillDir> {
    if !dir.join("SKILL.md").is_file() {
        return None;
    }
    let name = SkillName::parse(dir.file_name()?.to_str()?).ok()?;
    let domain = match &domain_folder {
        None => DomainName::core(),
        Some(d) => DomainName::parse(capitalise(d)).ok()?,
    };
    let path = RelPath::parse(dir.join("SKILL.md").strip_prefix(repo).ok()?.to_str()?).ok()?;
    Some(SkillDir {
        tier,
        name,
        domain_folder,
        domain,
        dir,
        path,
    })
}

/// Every skill in the repo: always-on (sorted), then library by domain and name.
#[must_use]
pub fn list(repo: &Path) -> Vec<SkillDir> {
    let mut out = Vec::new();
    for n in subdirs(repo) {
        if n == "library" {
            continue;
        }
        out.extend(skill_dir(repo, repo.join(&n), Tier::AlwaysOn, None));
    }
    let lib = repo.join("library");
    if is_dir(&lib) {
        for dom in subdirs(&lib) {
            for n in subdirs(&lib.join(&dom)) {
                out.extend(skill_dir(
                    repo,
                    lib.join(&dom).join(&n),
                    Tier::Library,
                    Some(dom.clone()),
                ));
            }
        }
    }
    out
}

/// Read and parse SKILL.md. An unreadable file reads as empty.
#[must_use]
pub fn load(at: SkillDir) -> LoadedSkill {
    let bytes = fs::read(at.dir.join("SKILL.md")).unwrap_or_default();
    let file = frontmatter::parse(&String::from_utf8_lossy(&bytes));
    let fm = file.frontmatter();
    LoadedSkill { at, file, fm }
}

/// Every skill, loaded.
#[must_use]
pub fn load_all(repo: &Path) -> Vec<LoadedSkill> {
    list(repo).into_iter().map(load).collect()
}

/// Names directly under `references/`, sorted.
#[must_use]
pub fn reference_files(s: &SkillDir) -> Vec<FileName> {
    let mut names: Vec<String> = fs::read_dir(s.dir.join("references"))
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| e.file_name().into_string().ok())
        .collect();
    names.sort();
    names
        .into_iter()
        .filter_map(|n| FileName::parse(n).ok())
        .collect()
}

/// Every file under `dir`, recursively.
#[must_use]
pub fn walk_files(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for e in fs::read_dir(dir).into_iter().flatten().flatten() {
        let p = e.path();
        match e.file_type() {
            Ok(t) if t.is_dir() => out.extend(walk_files(&p)),
            Ok(t) if t.is_file() => out.push(p),
            _ => {}
        }
    }
    out
}

/// SKILL.md + references/ size in bytes.
#[must_use]
pub fn skill_bytes(s: &SkillDir) -> u64 {
    let size = |p: &Path| fs::metadata(p).map_or(0, |m| m.len());
    let refs = s.dir.join("references");
    let refs_total: u64 = if is_dir(&refs) {
        walk_files(&refs).iter().map(|p| size(p)).sum()
    } else {
        0
    };
    size(&s.dir.join("SKILL.md")) + refs_total
}

/// Each `SKILL.md`'s last commit date (repo-relative path → date), from one
/// `git log` pass; cached until HEAD moves. Empty without git or history.
#[must_use]
pub fn skill_changes(repo: &Path) -> std::collections::HashMap<String, crate::types::IsoDate> {
    use std::sync::Mutex;
    type Cached = Option<(String, std::collections::HashMap<String, crate::types::IsoDate>)>;
    static CACHE: Mutex<Cached> = Mutex::new(None);
    let git = |args: &[&str]| {
        std::process::Command::new("git")
            .arg("-C")
            .arg(repo)
            .args(args)
            .output()
            .ok()
            .filter(|o| o.status.success())
            .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
    };
    let Some(head) = git(&["rev-parse", "HEAD"]).map(|h| h.trim().to_owned()) else {
        return std::collections::HashMap::new();
    };
    if let Ok(c) = CACHE.lock()
        && let Some((h, m)) = c.as_ref()
        && *h == head
    {
        return m.clone();
    }
    let mut out = std::collections::HashMap::new();
    if let Some(log) = git(&["log", "--format=%x01%cs", "--name-only", "--", ":(glob)**/SKILL.md"]) {
        let mut date = None;
        for line in log.lines() {
            if let Some(d) = line.strip_prefix('\u{1}') {
                date = crate::types::IsoDate::parse(d).ok();
            } else if !line.is_empty()
                && let Some(d) = &date
            {
                // Newest first: the first date seen for a path is its last change.
                out.entry(line.to_owned()).or_insert_with(|| d.clone());
            }
        }
    }
    if let Ok(mut c) = CACHE.lock() {
        *c = Some((head, out.clone()));
    }
    out
}
