// Minimal eval module for WASM — no rayon dependency.
// Only provides EvalResult and BatchResult types that compiled.rs references.

use serde_json::Value;

#[derive(Debug, Clone)]
pub struct EvalResult {
    pub decision: Value,
    pub violations: Vec<String>,
    pub denied: bool,
}

#[derive(Debug, Clone)]
pub struct BatchResult {
    pub results: Vec<EvalResult>,
    pub allowed: usize,
    pub denied: usize,
    pub defaulted: usize,
    pub total_violations: usize,
}

pub fn summarize_batch(results: Vec<EvalResult>) -> BatchResult {
    let allowed = results.iter().filter(|r| !r.denied && r.decision != Value::Bool(false)).count();
    let denied = results.iter().filter(|r| r.denied).count();
    let defaulted = results.len() - allowed - denied;
    let total_violations = results.iter().map(|r| r.violations.len()).sum();
    BatchResult { results, allowed, denied, defaulted, total_violations }
}
