//! skills-view backend: reads a Claude Code skills repo, its usage log and
//! session transcripts, and serves them as a typed JSON API. Every value that
//! crosses a boundary is a branded type from [`types`].
#![forbid(unsafe_code)]

pub mod analysis;
pub mod api;
pub mod auth;
pub mod catalog;
pub mod config;
pub mod contract;
pub mod doctor;
pub mod frontmatter;
pub mod gateway;
pub mod library;
pub mod nav;
pub mod repo;
pub mod session;
pub mod transcripts;
pub mod types;
pub mod usage;
pub mod view;
