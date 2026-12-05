//! Branded primitives: one newtype per kind of value, so a skill name can never
//! be passed where a path or a session id is expected.
//!
//! Every newtype has a private field. The only ways to get one are:
//! - `TryFrom<String>` / `parse`, which validates (used for files, env, JSON);
//! - a constructor for values that are correct by construction (a sum of
//!   token counts, a char count of a string).
//!
//! Serde goes through the same validation (`try_from = "String"`), so data
//! read from JSON is checked on the way in. The TypeScript UI mirrors these
//! as Zod brands in `web/src/lib/types/primitives.ts`.

use std::fmt;
use std::sync::LazyLock;

use regex::Regex;
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;

/// A value failed its brand's validation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BrandError {
    /// Which brand rejected the value.
    pub brand: &'static str,
    /// The rejected input.
    pub value: String,
}

impl fmt::Display for BrandError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "not a valid {}: {:?}", self.brand, self.value)
    }
}

impl std::error::Error for BrandError {}

/// Patterns are constants covered by tests; an invalid one matches nothing.
fn matches(re: &LazyLock<Option<Regex>>, s: &str) -> bool {
    re.as_ref().is_some_and(|r| r.is_match(s))
}

macro_rules! string_brand {
    ($(#[$doc:meta])* $name:ident, $check:expr) => {
        $(#[$doc])*
        #[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, ::serde::Serialize, ::serde::Deserialize)]
        #[serde(try_from = "String", into = "String")]
        pub struct $name(String);

        impl TryFrom<String> for $name {
            type Error = $crate::types::BrandError;
            fn try_from(s: String) -> Result<Self, $crate::types::BrandError> {
                let check: fn(&str) -> bool = $check;
                if check(&s) {
                    Ok(Self(s))
                } else {
                    Err($crate::types::BrandError { brand: stringify!($name), value: s })
                }
            }
        }

        impl $name {
            /// Validate and wrap.
            pub fn parse(s: impl Into<String>) -> Result<Self, $crate::types::BrandError> {
                Self::try_from(s.into())
            }
            /// The underlying string.
            #[must_use]
            pub fn as_str(&self) -> &str {
                &self.0
            }
        }

        impl From<$name> for String {
            fn from(v: $name) -> String {
                v.0
            }
        }

        impl ::std::fmt::Display for $name {
            fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
                f.write_str(&self.0)
            }
        }

        impl schemars::JsonSchema for $name {
            fn schema_name() -> std::borrow::Cow<'static, str> {
                stringify!($name).into()
            }
            fn json_schema(_: &mut schemars::SchemaGenerator) -> schemars::Schema {
                schemars::json_schema!({"type": "string", "x-brand": stringify!($name)})
            }
        }
    };
}
pub(crate) use string_brand;

macro_rules! count_brand {
    ($(#[$doc:meta])* $name:ident) => {
        $(#[$doc])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Default, Serialize, Deserialize)]
        #[serde(transparent)]
        pub struct $name(u64);

        impl $name {
            /// Zero.
            pub const ZERO: Self = Self(0);
            /// Wrap a count (counts cannot be invalid).
            #[must_use]
            pub const fn new(n: u64) -> Self {
                Self(n)
            }
            /// The underlying number.
            #[must_use]
            pub const fn get(self) -> u64 {
                self.0
            }
            /// `self + 1`, saturating.
            #[must_use]
            pub const fn incremented(self) -> Self {
                Self(self.0.saturating_add(1))
            }
            /// `self + other`, saturating.
            #[must_use]
            pub const fn plus(self, other: Self) -> Self {
                Self(self.0.saturating_add(other.0))
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                self.0.fmt(f)
            }
        }

        impl schemars::JsonSchema for $name {
            fn schema_name() -> std::borrow::Cow<'static, str> {
                stringify!($name).into()
            }
            fn json_schema(_: &mut schemars::SchemaGenerator) -> schemars::Schema {
                schemars::json_schema!({"type": "integer", "minimum": 0, "x-brand": stringify!($name)})
            }
        }
    };
}

// ------------------------------------------------------------------ names, paths

static SKILL_NAME: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"^[A-Za-z0-9][A-Za-z0-9._:-]{0,127}$").ok());
static SHORT_SESSION: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new(r"^[0-9a-f]{8}$").ok());

string_brand!(
    /// A skill's folder name, or `plugin:skill` for plugin skills seen in usage logs.
    SkillName,
    |s| matches(&SKILL_NAME, s)
);
string_brand!(
    /// A `library/<domain>/` folder name, capitalised for display, or `Core`.
    DomainName,
    |s| !s.is_empty() && s.len() <= 64
);
string_brand!(
    /// A POSIX path relative to the skills repo root: no leading slash, no `..`.
    RelPath,
    |s| !s.is_empty() && !s.starts_with('/') && !s.split('/').any(|p| p == "..")
);
string_brand!(
    /// A file name inside a skill folder, e.g. `SKILL.md`.
    FileName,
    |s| !s.is_empty() && !s.contains('/')
);
string_brand!(
    /// The first 8 hex characters of a Claude Code session id.
    ShortSessionId,
    |s| matches(&SHORT_SESSION, s)
);
string_brand!(
    /// A tool-use id from a transcript (`toolu_…`), linking a call to its result.
    CallId,
    |s| !s.is_empty()
        && s.len() <= 128
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
);
string_brand!(
    /// A machine name.
    HostName,
    |s| !s.is_empty() && s.len() <= 128
);
string_brand!(
    /// A model id as written in transcripts (may be empty when unknown).
    ModelId,
    |s| s.len() <= 128
);
string_brand!(
    /// An RFC 3339 timestamp, kept as written.
    IsoTimestamp,
    |s| OffsetDateTime::parse(s, &Rfc3339).is_ok()
);
string_brand!(
    /// A calendar date, `YYYY-MM-DD`.
    IsoDate,
    |s| s.len() == 10 && OffsetDateTime::parse(&format!("{s}T00:00:00Z"), &Rfc3339).is_ok()
);

impl ShortSessionId {
    /// `00000000`, for a transcript whose name carries no id.
    #[must_use]
    pub fn zero() -> Self {
        Self("00000000".to_owned())
    }
}

impl DomainName {
    /// The domain of always-on skills.
    #[must_use]
    pub fn core() -> Self {
        Self("Core".to_owned())
    }
}

impl FileName {
    /// `SKILL.md`.
    #[must_use]
    pub fn skill_md() -> Self {
        Self("SKILL.md".to_owned())
    }
}

impl ModelId {
    /// No model recorded.
    #[must_use]
    pub const fn unknown() -> Self {
        Self(String::new())
    }
}

impl IsoTimestamp {
    /// The current UTC time.
    #[must_use]
    pub fn now() -> Self {
        let now = OffsetDateTime::now_utc();
        Self(
            now.format(&Rfc3339)
                .unwrap_or_else(|_| "1970-01-01T00:00:00Z".to_owned()),
        )
    }
    /// The instant this timestamp names.
    #[must_use]
    pub fn instant(&self) -> Option<OffsetDateTime> {
        OffsetDateTime::parse(&self.0, &Rfc3339).ok()
    }
    /// `YYYY-MM-DD` of this timestamp as written.
    #[must_use]
    pub fn date(&self) -> Option<IsoDate> {
        self.0.get(..10).and_then(|d| IsoDate::parse(d).ok())
    }
}

impl IsoDate {
    /// Midnight UTC on this date.
    #[must_use]
    pub fn midnight(&self) -> Option<OffsetDateTime> {
        OffsetDateTime::parse(&format!("{}T00:00:00Z", self.0), &Rfc3339).ok()
    }
}

// ------------------------------------------------------------------ counts

count_brand!(
    /// Estimated tokens: characters ÷ 4, rounded down.
    TokenCount
);
count_brand!(
    /// Characters (Unicode scalar values).
    CharCount
);
count_brand!(
    /// Newline-terminated lines.
    LineCount
);
count_brand!(
    /// Logged uses of a skill.
    UseCount
);
count_brand!(
    /// Whole seconds since a session started.
    Seconds
);

impl CharCount {
    /// Characters in `s`.
    #[must_use]
    pub fn of(s: &str) -> Self {
        Self(u64::try_from(s.chars().count()).unwrap_or(u64::MAX))
    }
}

impl LineCount {
    /// Newlines in `s`.
    #[must_use]
    pub fn of(s: &str) -> Self {
        Self(u64::try_from(s.matches('\n').count()).unwrap_or(u64::MAX))
    }
}

impl TokenCount {
    /// The always-on listing budget: about 1% of a 200k context window.
    pub const LISTING_BUDGET: Self = Self(2000);
    /// Estimate from characters (or bytes): ÷ 4, rounded down.
    #[must_use]
    pub const fn from_chars(chars: u64) -> Self {
        Self(chars / 4)
    }
}

impl Seconds {
    /// Whole seconds from `from` to `to`, zero if `to` is earlier.
    #[must_use]
    pub fn between(from: OffsetDateTime, to: OffsetDateTime) -> Self {
        let secs = (to - from).whole_seconds();
        Self(u64::try_from(secs).unwrap_or(0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn brands_validate() {
        assert!(SkillName::parse("deploy-runbook").is_ok());
        assert!(SkillName::parse("mattpocock-skills:grilling").is_ok());
        assert!(SkillName::parse("../etc").is_err());
        assert!(RelPath::parse("library/web/x/SKILL.md").is_ok());
        assert!(RelPath::parse("/abs").is_err());
        assert!(RelPath::parse("a/../b").is_err());
        assert!(ShortSessionId::parse("abcdef12").is_ok());
        assert!(ShortSessionId::parse("ABCDEF12").is_err());
        assert!(IsoTimestamp::parse("2026-12-01T14:02:00.123Z").is_ok());
        assert!(IsoTimestamp::parse("2026-12-01 14:02").is_err());
        assert!(IsoDate::parse("2026-11-30").is_ok());
        assert!(IsoDate::parse("2026-13-30").is_err());
    }

    #[test]
    fn serde_validates_on_the_way_in() {
        let ok: Result<SkillName, _> = serde_json::from_str("\"lint-rules\"");
        assert!(ok.is_ok());
        let bad: Result<SkillName, _> = serde_json::from_str("\"bad name\"");
        assert!(bad.is_err());
    }

    #[test]
    fn counts() {
        assert_eq!(CharCount::of("a⚠b").get(), 3);
        assert_eq!(LineCount::of("a\nb\n").get(), 2);
        assert_eq!(TokenCount::from_chars(7).get(), 1);
        assert_eq!(UseCount::ZERO.incremented().get(), 1);
    }
}
