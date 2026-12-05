//! Redaction of trace text before an agent (or a public snapshot) sees it.
//! Transcripts hold whatever passed through a session: home paths, emails,
//! API keys printed by a command, git author names. Agents need the shape of
//! what happened, not those values, so every text field a non-raw tool
//! returns goes through [`text`].
//!
//! The rules replace a value with a marker that says what was there
//! (`<email>`, `<secret>`), so the analysis still reads naturally.

use std::sync::LazyLock;

use regex::Regex;

struct Rule {
    re: Option<Regex>,
    with: &'static str,
}

fn rule(re: &str, with: &'static str) -> Rule {
    Rule {
        re: Regex::new(re).ok(),
        with,
    }
}

static RULES: LazyLock<Vec<Rule>> = LazyLock::new(|| {
    vec![
        // Private key blocks, whole.
        rule(
            r"-----BEGIN [A-Z ]*PRIVATE KEY-----[\s\S]*?-----END [A-Z ]*PRIVATE KEY-----",
            "<private-key>",
        ),
        // Well-known token shapes.
        rule(r"\bsk-[A-Za-z0-9_\-]{16,}", "<secret>"),
        rule(r"\bsk-ant-[A-Za-z0-9_\-]{16,}", "<secret>"),
        rule(r"\b(?:ghp|gho|ghu|ghs|ghr)_[A-Za-z0-9]{20,}", "<secret>"),
        rule(r"\bgithub_pat_[A-Za-z0-9_]{20,}", "<secret>"),
        rule(r"\bxox[abprs]-[A-Za-z0-9\-]{10,}", "<secret>"),
        rule(r"\bAKIA[0-9A-Z]{16}\b", "<secret>"),
        rule(r"\bAIza[0-9A-Za-z_\-]{30,}", "<secret>"),
        rule(
            r"\beyJ[A-Za-z0-9_\-]{10,}\.[A-Za-z0-9_\-]{10,}\.[A-Za-z0-9_\-]{10,}",
            "<jwt>",
        ),
        rule(
            r"(?i)\bbearer\s+[A-Za-z0-9._~+/\-]{16,}=*",
            "Bearer <secret>",
        ),
        rule(r"\bsmcp1\.[A-Za-z0-9_\-]+\.[A-Za-z0-9_\-]+", "<token>"),
        // key=value / key: value secrets.
        rule(
            r#"(?i)\b([A-Za-z0-9_]*(?:api[_-]?key|token|secret|password|passwd|pwd)[A-Za-z0-9_]*)(\s*[:=]\s*)["']?[^\s"',;]{6,}["']?"#,
            "$1$2<secret>",
        ),
        // Passwords in prose: `sudo pw X`, `sudo password: X`, or a quoted value.
        rule(
            r#"(?i)\b(sudo\s+(?:pw|pass(?:word)?))\b[\s:=]*[`'"]?[^\s`'",;)]{3,}[`'"]?"#,
            "$1 <secret>",
        ),
        rule(
            r#"(?i)\b(pass(?:word)?|passwd|pw)\b(\s*(?:is\s+)?)[`'"][^`'"\s]{3,}[`'"]"#,
            "$1$2<secret>",
        ),
        // Credentials in URLs.
        rule(
            r"(?i)\b([a-z][a-z0-9+.\-]*://)[^/\s:@]+:[^/\s@]+@",
            "$1<credentials>@",
        ),
        // Emails.
        rule(
            r"\b[A-Za-z0-9._%+\-]+@[A-Za-z0-9.\-]+\.[A-Za-z]{2,}\b",
            "<email>",
        ),
        // Git author names passed on the command line.
        rule(r#"(user\.name=)("[^"]*"|'[^']*'|\S+)"#, "$1<name>"),
        // Home directories.
        rule(r"/home/[A-Za-z0-9._\-]+", "~"),
        rule(r"/Users/[A-Za-z0-9._\-]+", "~"),
        rule(r"(?i)C:\\Users\\[A-Za-z0-9._\-]+", "~"),
    ]
});

/// Where the deny list is read from: `SKILLS_MCP_DENY`, else
/// `~/.config/skills-view-mcp/deny` when it exists.
#[must_use]
pub fn deny_path() -> Option<std::path::PathBuf> {
    std::env::var("SKILLS_MCP_DENY")
        .ok()
        .filter(|p| !p.is_empty())
        .map(std::path::PathBuf::from)
        .or_else(|| {
            std::env::var("HOME")
                .ok()
                .map(|h| std::path::Path::new(&h).join(".config/skills-view-mcp/deny"))
                .filter(|p| p.exists())
        })
}

/// How many of lower, upper, digit, other a string uses.
fn classes(s: &str) -> usize {
    let has = |f: fn(char) -> bool| usize::from(s.chars().any(f));
    has(|c| c.is_ascii_lowercase())
        + has(|c| c.is_ascii_uppercase())
        + has(|c| c.is_ascii_digit())
        + has(|c| !c.is_ascii_alphanumeric())
}

/// The deny values plus their long prefixes: a password stem typed into a
/// grep pattern (`grep -E 'sudo|<first 10 chars>'`) is as revealing as the
/// whole value. Values under 6 characters are ignored (they hit ordinary
/// words); a prefix must keep at least 60% of the value and 6 characters.
fn expand(values: impl Iterator<Item = String>) -> Vec<String> {
    let mut v: Vec<String> = Vec::new();
    for val in values {
        let chars: Vec<char> = val.chars().collect();
        let n = chars.len();
        if n < 6 {
            continue;
        }
        v.push(val.clone());
        // Only secret-shaped values (two or more character classes) yield
        // prefixes, and only secret-shaped prefixes: a plain word like
        // `session` must survive a deny value like `session_key`.
        if classes(&val) < 2 {
            continue;
        }
        let min = (n * 3).div_ceil(5).max(6);
        for k in min..n {
            let p: String = chars.iter().take(k).collect();
            if classes(&p) >= 2 {
                v.push(p);
            }
        }
    }
    // Longest first, so a value containing another is replaced whole.
    v.sort_by_key(|x| std::cmp::Reverse(x.len()));
    v.dedup();
    v
}

/// Exact values never to show, one per line in the deny file (`#` comments).
/// For secrets no pattern can recognise, like a bare password.
static DENY: LazyLock<Vec<String>> = LazyLock::new(|| {
    deny_path()
        .and_then(|p| std::fs::read_to_string(p).ok())
        .map_or_default(|s| {
            expand(
                s.lines()
                    .map(str::trim)
                    .filter(|l| !l.is_empty() && !l.starts_with('#'))
                    .map(str::to_owned),
            )
        })
});

/// `s` with secrets, emails, names and home paths replaced.
#[must_use]
pub fn text(s: &str) -> String {
    let mut out = s.to_owned();
    for d in DENY.iter() {
        if out.contains(d.as_str()) {
            out = out.replace(d.as_str(), "<secret>");
        }
    }
    for r in RULES.iter() {
        if let Some(re) = &r.re {
            out = re.replace_all(&out, r.with).into_owned();
        }
    }
    out
}

/// Every string inside a JSON value, redacted.
#[must_use]
pub fn json(v: &serde_json::Value) -> serde_json::Value {
    match v {
        serde_json::Value::String(s) => serde_json::Value::String(text(s)),
        serde_json::Value::Array(a) => serde_json::Value::Array(a.iter().map(json).collect()),
        serde_json::Value::Object(o) => {
            serde_json::Value::Object(o.iter().map(|(k, v)| (k.clone(), json(v))).collect())
        }
        other => other.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deny_values_cover_their_long_prefixes() {
        let v = expand(["Hunter2Sesame99".to_owned(), "abc".to_owned()].into_iter());
        assert!(v.contains(&"Hunter2Sesame99".to_owned()));
        assert!(v.contains(&"Hunter2Ses".to_owned()), "a 10-char stem of 15 is caught");
        assert!(!v.contains(&"Hunter2S".to_owned()), "under 60% (8 of 15) is not");
        assert!(!v.iter().any(|x| x == "abc"), "short values are ignored");
        let w = expand(["sessionkeystore".to_owned()].into_iter());
        assert_eq!(w, vec!["sessionkeystore".to_owned()], "plain words yield no prefixes");
    }

    #[test]
    fn every_rule_compiles() {
        assert!(RULES.iter().all(|r| r.re.is_some()));
    }

    #[test]
    fn scrubs_what_it_should() {
        let cases = [
            ("cat /home/alice/notes.txt", "cat ~/notes.txt"),
            ("mail bob.smith@example.com now", "mail <email> now"),
            (
                "export OPENAI_API_KEY=sk-abcdefghijklmnop1234",
                "export OPENAI_API_KEY=<secret>",
            ),
            (
                "token: ghp_abcdefghijklmnopqrstuvwxyz0123",
                "token: <secret>",
            ),
            (
                r#"git -c user.name="Jane Doe" commit"#,
                "git -c user.name=<name> commit",
            ),
            (
                "curl https://u:p4ss@host/x",
                "curl https://<credentials>@host/x",
            ),
            (
                "Authorization: Bearer abcdefghijklmnopqrstu",
                "Authorization: Bearer <secret>",
            ),
            ("password=hunter22", "password=<secret>"),
            (
                "ssh in, sudo pw Hunter2x then",
                "ssh in, sudo pw <secret> then",
            ),
            ("the sudo password: `Abc123`", "the sudo password <secret>"),
            ("for the string 'S3cretVal'", "for the string 'S3cretVal'"),
            ("pw is 'Swordfish'", "pw is <secret>"),
        ];
        for (input, want) in cases {
            assert_eq!(text(input), want, "{input}");
        }
        let pem =
            "a\n-----BEGIN OPENSSH PRIVATE KEY-----\nabc\n-----END OPENSSH PRIVATE KEY-----\nb";
        assert_eq!(text(pem), "a\n<private-key>\nb");
    }

    #[test]
    fn leaves_ordinary_text_alone() {
        let s = "kubectl -n web get pods; grep -rn TODO src/ | head";
        assert_eq!(text(s), s);
        let prose = "password authentication failed; reset the password manager";
        assert_eq!(text(prose), prose);
        assert_eq!(text("tokens: 1234"), "tokens: 1234");
    }

    #[test]
    fn walks_json() {
        let v = serde_json::json!({"cmd": "cat /home/x/a", "n": 3, "l": ["me@x.io"]});
        assert_eq!(
            json(&v),
            serde_json::json!({"cmd": "cat ~/a", "n": 3, "l": ["<email>"]})
        );
    }
}
