//! Shared handler logic for all HTTP backends.
//! Pure functions that take JSON in, return JSON out — no framework dependency.

use crate::compiled::CompiledStore;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::time::Instant;

// ── Request / Response types ────────────────────────────────────────────────

/// Single eval request body.
#[derive(Deserialize)]
pub struct EvalRequest {
    pub package: String,
    pub input: Value,
}

/// Batch eval request body.
#[derive(Deserialize)]
pub struct BatchRequest {
    pub package: String,
    pub inputs: Vec<Value>,
}

/// Query parameters for /v1/eval
#[derive(Deserialize, Default)]
pub struct EvalQuery {
    #[serde(default)]
    pub batch: Option<bool>,
}

#[derive(Serialize)]
pub struct EvalResponse {
    pub decision: Value,
    pub denied: bool,
    pub violations: Vec<String>,
    pub eval_ns: u64,
}

#[derive(Serialize)]
pub struct BatchResponse {
    pub total: usize,
    pub allowed: usize,
    pub denied: usize,
    pub defaulted: usize,
    pub total_violations: usize,
    pub elapsed_ms: f64,
    pub avg_ns: f64,
}

#[derive(Serialize)]
pub struct PolicyInfo {
    pub packages: Vec<String>,
    pub count: usize,
}

#[derive(Serialize)]
pub struct HealthResponse {
    pub status: &'static str,
    pub policies_loaded: usize,
}

#[derive(Serialize)]
pub struct ErrorResponse {
    pub error: String,
}

// ── Handler logic ───────────────────────────────────────────────────────────

pub fn handle_eval(store: &CompiledStore, req: EvalRequest) -> Result<EvalResponse, String> {
    let start = Instant::now();
    let result = store.evaluate(&req.package, &req.input).map_err(|e| e.to_string())?;
    let elapsed = start.elapsed();

    Ok(EvalResponse {
        decision: result.decision,
        denied: result.denied,
        violations: result.violations,
        eval_ns: elapsed.as_nanos() as u64,
    })
}

pub fn handle_batch(store: &CompiledStore, req: BatchRequest) -> Result<BatchResponse, String> {
    let start = Instant::now();
    let batch = store.evaluate_batch_par(&req.package, &req.inputs).map_err(|e| e.to_string())?;
    let elapsed = start.elapsed();

    Ok(BatchResponse {
        total: batch.results.len(),
        allowed: batch.allowed,
        denied: batch.denied,
        defaulted: batch.defaulted,
        total_violations: batch.total_violations,
        elapsed_ms: elapsed.as_nanos() as f64 / 1_000_000.0,
        avg_ns: elapsed.as_nanos() as f64 / batch.results.len().max(1) as f64,
    })
}

pub fn handle_list(store: &CompiledStore) -> PolicyInfo {
    let pkgs = store.packages();
    PolicyInfo {
        count: pkgs.len(),
        packages: pkgs.iter().map(|s| s.to_string()).collect(),
    }
}

pub fn handle_health(store: &CompiledStore) -> HealthResponse {
    HealthResponse {
        status: "ok",
        policies_loaded: store.len(),
    }
}
