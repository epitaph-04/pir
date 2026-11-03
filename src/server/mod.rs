//! HTTP server for PolicyIR — feature-gated backends.
//!
//! Endpoints (shared across all backends):
//!   POST /eval/:package       — evaluate one input
//!   POST /batch/:package      — evaluate many inputs (JSON array)
//!   GET  /policies            — list loaded packages
//!   POST /policies            — add a new policy
//!   GET  /health              — health check
//!
//! Build with one of:
//!   cargo build --features server-actix
//!   cargo build --features server-axum
//!   cargo build --features server-ntex

pub mod handler;

#[cfg(feature = "server-actix")]
pub mod actix;

#[cfg(feature = "server-axum")]
pub mod axum;

#[cfg(feature = "server-ntex")]
pub mod ntex;
