//! Scoped capability tokens. Least privilege is the rule everything else rests
//! on: a token names one subject and the exact scopes it holds, the server
//! lists and runs only the tools those scopes allow, and the subject a write
//! is recorded under comes from the verified token, never from input.
//!
//! Format: `smcp1.<claims>.<signature>`, both parts base64url without padding.
//! The signature is Ed25519 over `smcp1.<claims>`. Only the holder of the
//! private key (the user) can mint; the server needs the public key alone.
//!
//! Two scopes are for the user only and are refused for `agent:*` subjects
//! both when minting and when verifying: raw (unredacted) trace text, and
//! calibration notes, which judge the agents.

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD as B64;
use ed25519_dalek::{Signature, Signer as _, SigningKey, Verifier as _, VerifyingKey};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::model::Subject;

const PREFIX: &str = "smcp1";

/// One capability.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
pub enum Scope {
    /// Skill metadata and text.
    #[serde(rename = "skills:read")]
    SkillsRead,
    /// Sessions, turns and calls, with text redacted.
    #[serde(rename = "traces:read")]
    TracesRead,
    /// Unredacted call and injection text. User only.
    #[serde(rename = "traces:read-raw")]
    TracesReadRaw,
    /// Runs and findings.
    #[serde(rename = "analysis:read")]
    AnalysisRead,
    /// Open, note and close own runs.
    #[serde(rename = "runlog:write")]
    RunlogWrite,
    /// Create findings, edit bodies, add evidence (within own runs).
    #[serde(rename = "findings:write")]
    FindingsWrite,
    /// Change finding status (within own runs).
    #[serde(rename = "findings:status")]
    FindingsStatus,
    /// Calibration notes on agents. User only.
    #[serde(rename = "calibration:write")]
    CalibrationWrite,
}

impl Scope {
    /// Every scope.
    pub const ALL: [Self; 8] = [
        Self::SkillsRead,
        Self::TracesRead,
        Self::TracesReadRaw,
        Self::AnalysisRead,
        Self::RunlogWrite,
        Self::FindingsWrite,
        Self::FindingsStatus,
        Self::CalibrationWrite,
    ];

    /// Scopes no agent may hold.
    #[must_use]
    pub const fn user_only(self) -> bool {
        matches!(self, Self::TracesReadRaw | Self::CalibrationWrite)
    }

    /// Scopes that write to the analysis store.
    #[must_use]
    pub const fn writes(self) -> bool {
        matches!(
            self,
            Self::RunlogWrite | Self::FindingsWrite | Self::FindingsStatus | Self::CalibrationWrite
        )
    }

    /// The wire name, e.g. `traces:read`.
    #[must_use]
    pub fn name(self) -> String {
        serde_json::to_value(self)
            .ok()
            .and_then(|v| v.as_str().map(str::to_owned))
            .unwrap_or_default()
    }

    /// Parse a wire name.
    #[must_use]
    pub fn from_name(s: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|x| x.name() == s)
    }
}

/// What a token grants.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Claims {
    /// Who.
    pub sub: Subject,
    /// What, sorted and unique.
    pub scopes: Vec<Scope>,
    /// Issued at, Unix seconds.
    pub iat: i64,
    /// Expires at, Unix seconds.
    pub exp: i64,
    /// A random id, for revocation lists and logs.
    pub jti: String,
}

impl Claims {
    /// Does the token hold `s`?
    #[must_use]
    pub fn has(&self, s: Scope) -> bool {
        self.scopes.contains(&s)
    }
}

/// Why a token was refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AuthError {
    /// Not of the form `smcp1.<claims>.<sig>`.
    Malformed,
    /// The signature does not verify.
    BadSignature,
    /// Past `exp`, or `iat` in the future.
    Expired,
    /// An agent subject holds a user-only scope.
    UserOnly(Scope),
    /// Revoked by `jti`.
    Revoked,
}

impl std::fmt::Display for AuthError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Malformed => write!(f, "malformed token"),
            Self::BadSignature => write!(f, "token signature does not verify"),
            Self::Expired => write!(f, "token expired or not yet valid"),
            Self::UserOnly(s) => write!(f, "{} is user-only; agents cannot hold it", s.name()),
            Self::Revoked => write!(f, "token revoked"),
        }
    }
}

impl std::error::Error for AuthError {}

fn policy(c: &Claims) -> Result<(), AuthError> {
    if c.sub.is_agent()
        && let Some(s) = c.scopes.iter().copied().find(|s| s.user_only())
    {
        return Err(AuthError::UserOnly(s));
    }
    Ok(())
}

/// A new token for `sub` with `scopes`, valid for `ttl_secs` from `now`.
pub fn mint(
    key: &SigningKey,
    sub: Subject,
    scopes: &[Scope],
    now: i64,
    ttl_secs: i64,
) -> Result<String, AuthError> {
    let mut scopes = scopes.to_vec();
    scopes.sort();
    scopes.dedup();
    let mut jti = [0u8; 8];
    rand_core::RngCore::fill_bytes(&mut rand_core::OsRng, &mut jti);
    let claims = Claims {
        sub,
        scopes,
        iat: now,
        exp: now.saturating_add(ttl_secs),
        jti: super::model::hex(&jti),
    };
    policy(&claims)?;
    let body = B64.encode(serde_json::to_vec(&claims).map_err(|_| AuthError::Malformed)?);
    let signed = format!("{PREFIX}.{body}");
    let sig = key.sign(signed.as_bytes());
    Ok(format!("{signed}.{}", B64.encode(sig.to_bytes())))
}

/// The claims of `token` if it verifies under `key` at `now` and is not in
/// `revoked` (a list of `jti`s).
pub fn verify(
    key: &VerifyingKey,
    token: &str,
    now: i64,
    revoked: &[String],
) -> Result<Claims, AuthError> {
    let mut parts = token.trim().split('.');
    let (Some(p), Some(body), Some(sig), None) =
        (parts.next(), parts.next(), parts.next(), parts.next())
    else {
        return Err(AuthError::Malformed);
    };
    if p != PREFIX {
        return Err(AuthError::Malformed);
    }
    let sig_bytes: [u8; 64] = B64
        .decode(sig)
        .map_err(|_| AuthError::Malformed)?
        .try_into()
        .map_err(|_| AuthError::Malformed)?;
    key.verify(
        format!("{p}.{body}").as_bytes(),
        &Signature::from_bytes(&sig_bytes),
    )
    .map_err(|_| AuthError::BadSignature)?;
    let claims: Claims =
        serde_json::from_slice(&B64.decode(body).map_err(|_| AuthError::Malformed)?)
            .map_err(|_| AuthError::Malformed)?;
    if now >= claims.exp || claims.iat > now.saturating_add(60) {
        return Err(AuthError::Expired);
    }
    if revoked.iter().any(|r| r == &claims.jti) {
        return Err(AuthError::Revoked);
    }
    policy(&claims)?;
    Ok(claims)
}

/// A fresh key pair.
#[must_use]
pub fn keygen() -> SigningKey {
    SigningKey::generate(&mut rand_core::OsRng)
}

/// Hex of a key's 32 bytes, for key files.
#[must_use]
pub fn to_hex(bytes: &[u8; 32]) -> String {
    super::model::hex(bytes)
}

/// 32 bytes from 64 hex characters.
#[must_use]
pub fn from_hex(s: &str) -> Option<[u8; 32]> {
    let s = s.trim();
    if s.len() != 64 {
        return None;
    }
    let mut out = [0u8; 32];
    for (i, b) in out.iter_mut().enumerate() {
        let pair = s.get(i * 2..i * 2 + 2)?;
        *b = u8::from_str_radix(pair, 16).ok()?;
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sub(s: &str) -> Option<Subject> {
        Subject::parse(s).ok()
    }

    #[test]
    fn mint_verify_and_tamper() {
        let k = keygen();
        let v = k.verifying_key();
        let Some(agent) = sub("agent:time") else {
            return;
        };
        let t = mint(
            &k,
            agent,
            &[Scope::TracesRead, Scope::SkillsRead],
            1000,
            3600,
        );
        let Ok(t) = t else { return assert!(t.is_ok()) };
        let c = verify(&v, &t, 1001, &[]);
        assert!(
            c.as_ref()
                .is_ok_and(|c| c.has(Scope::TracesRead) && !c.has(Scope::FindingsWrite))
        );
        assert_eq!(verify(&v, &t, 5000, &[]), Err(AuthError::Expired));
        let jti = c.map_or_default(|c| c.jti);
        assert_eq!(verify(&v, &t, 1001, &[jti]), Err(AuthError::Revoked));
        // Swap in claims granting more: the signature no longer verifies.
        let mut parts: Vec<&str> = t.split('.').collect();
        let forged = B64.encode(
            br#"{"sub":"agent:time","scopes":["findings:status"],"iat":1000,"exp":9999,"jti":"x"}"#,
        );
        if let Some(slot) = parts.get_mut(1) {
            *slot = &forged;
        }
        assert_eq!(
            verify(&v, &parts.join("."), 1001, &[]),
            Err(AuthError::BadSignature)
        );
        // Another key's token does not verify.
        let other = keygen();
        let Some(agent) = sub("agent:time") else {
            return;
        };
        let t2 = mint(&other, agent, &[Scope::TracesRead], 1000, 60).unwrap_or_default();
        assert_eq!(verify(&v, &t2, 1001, &[]), Err(AuthError::BadSignature));
        assert_eq!(verify(&v, "nonsense", 1001, &[]), Err(AuthError::Malformed));
    }

    #[test]
    fn agents_never_hold_user_only_scopes() {
        let k = keygen();
        let Some(agent) = sub("agent:context") else {
            return;
        };
        assert_eq!(
            mint(&k, agent, &[Scope::TracesReadRaw], 0, 60),
            Err(AuthError::UserOnly(Scope::TracesReadRaw))
        );
        let Some(user) = sub("user:alice") else {
            return;
        };
        assert!(
            mint(
                &k,
                user,
                &[Scope::TracesReadRaw, Scope::CalibrationWrite],
                0,
                60
            )
            .is_ok()
        );
    }

    #[test]
    fn scope_names_round_trip() {
        for s in Scope::ALL {
            assert_eq!(Scope::from_name(&s.name()), Some(s));
        }
        assert_eq!(Scope::from_name("traces:read"), Some(Scope::TracesRead));
        assert_eq!(Scope::from_name("admin"), None);
        let k = keygen();
        let hex = to_hex(&k.to_bytes());
        assert_eq!(from_hex(&hex), Some(k.to_bytes()));
    }
}
