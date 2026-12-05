//! Trace analysis by agents: the git-backed store of runs and findings, the
//! scoped tokens that decide what each caller may do, redaction of trace
//! text, and the MCP server that exposes all of it as typed tools.

pub mod auth;
pub mod mcp;
pub mod model;
pub mod redact;
pub mod store;
