use wasm_bindgen::prelude::*;
use serde::Serialize;
use serde_json::Value;

// ── Include core PIR source files directly ──────────────────────────────────
// This avoids depending on the pir crate (which has rayon/clap that can't
// compile to WASM). We include only the modules needed for evaluation.

#[path = "../../../src/ast.rs"]
mod ast;
#[path = "../../../src/error.rs"]
mod error;
#[path = "../../../src/parser.rs"]
mod parser;
#[path = "../../../src/schema.rs"]
mod schema;
#[path = "../../../src/analysis.rs"]
mod analysis;

// eval and compiled use super::eval references and rayon — provide our own
mod eval;
mod compiled;

// ── WASM-exported types ─────────────────────────────────────────────────────

#[derive(Serialize)]
struct CheckResult {
    valid: bool,
    package: String,
    rules: usize,
    deny: usize,
    conditions: usize,
    warnings: Vec<String>,
    errors: Vec<String>,
}

#[derive(Serialize)]
struct EvalResultJson {
    decision: Value,
    denied: bool,
    violations: Vec<String>,
}

#[derive(Serialize)]
struct ErrorJson {
    error: String,
}

// ── WASM-exported functions ─────────────────────────────────────────────────

/// Validate PolicyIR JSON. Returns JSON string.
#[wasm_bindgen]
pub fn pir_check(policy_json: &str) -> String {
    match check_inner(policy_json) {
        Ok(r) => serde_json::to_string(&r).unwrap(),
        Err(e) => serde_json::to_string(&ErrorJson { error: e }).unwrap(),
    }
}

/// Evaluate PolicyIR policy against input. Returns JSON string.
#[wasm_bindgen]
pub fn pir_eval(policy_json: &str, input_json: &str) -> String {
    match eval_inner(policy_json, input_json) {
        Ok(r) => serde_json::to_string(&r).unwrap(),
        Err(e) => serde_json::to_string(&ErrorJson { error: e }).unwrap(),
    }
}

// ── Inner logic ─────────────────────────────────────────────────────────────

fn check_inner(policy_json: &str) -> Result<CheckResult, String> {
    let json: Value = serde_json::from_str(policy_json).map_err(|e| format!("JSON parse: {e}"))?;
    let policy: ast::Policy = serde_json::from_value(json).map_err(|e| format!("PolicyIR parse: {e}"))?;

    compiled::compile_policy(&policy).map_err(|e| format!("Compile: {e}"))?;

    let warnings = analysis::analyze_policy(&policy);
    let has_errors = warnings.iter().any(|w| w.severity == analysis::Severity::Error);

    Ok(CheckResult {
        valid: !has_errors,
        package: policy.package.clone(),
        rules: policy.rules.len(),
        deny: policy.deny.len(),
        conditions: count_conditions(&policy),
        warnings: warnings.iter().filter(|w| w.severity == analysis::Severity::Warning).map(|w| w.message.clone()).collect(),
        errors: warnings.iter().filter(|w| w.severity == analysis::Severity::Error).map(|w| w.message.clone()).collect(),
    })
}

fn eval_inner(policy_json: &str, input_json: &str) -> Result<EvalResultJson, String> {
    let pv: Value = serde_json::from_str(policy_json).map_err(|e| format!("Policy JSON: {e}"))?;
    let policy: ast::Policy = serde_json::from_value(pv).map_err(|e| format!("PolicyIR: {e}"))?;
    let cp = compiled::compile_policy(&policy).map_err(|e| format!("Compile: {e}"))?;

    let input: Value = serde_json::from_str(input_json).map_err(|e| format!("Input JSON: {e}"))?;
    let wrapped = if input.get("input").is_some() { input } else { serde_json::json!({"input": input}) };

    let result = compiled::eval_compiled(&cp, &wrapped).map_err(|e| format!("Eval: {e}"))?;

    Ok(EvalResultJson {
        decision: result.decision,
        denied: result.denied,
        violations: result.violations,
    })
}

fn count_conditions(policy: &ast::Policy) -> usize {
    fn count(conds: &[ast::Condition]) -> usize {
        conds.iter().map(|c| 1 + match c {
            ast::Condition::Not { condition } => count(&[*condition.clone()]),
            ast::Condition::Any { conditions, .. }
            | ast::Condition::All { conditions, .. }
            | ast::Condition::Nested { conditions, .. } => count(conditions),
            ast::Condition::Aggregate { filter, .. } => count(filter),
            _ => 0,
        }).sum()
    }
    policy.rules.iter().map(|r| count(&r.when)).sum::<usize>()
        + policy.deny.iter().map(|d| count(&d.when)).sum::<usize>()
}
