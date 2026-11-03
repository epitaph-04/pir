use crate::ast::*;
use crate::error::{PirError, Result};
use rayon::prelude::*;
use serde_json::Value;
use std::collections::HashMap;

/// Evaluation result from a policy decision.
#[derive(Debug, Clone)]
pub struct EvalResult {
    /// The decision value (true/false for allow/deny, or a string/number for classification).
    pub decision: Value,
    /// Violation messages from deny rules that matched.
    pub violations: Vec<String>,
    /// Whether any deny rule overrode the allow decision.
    pub denied: bool,
}

/// Result of batch evaluation across many inputs.
#[derive(Debug, Clone)]
pub struct BatchResult {
    /// One result per input, same order as the input slice.
    pub results: Vec<EvalResult>,
    /// Count of inputs that were allowed (decision is truthy).
    pub allowed: usize,
    /// Count of inputs that were denied.
    pub denied: usize,
    /// Count of inputs that hit the default (no rule matched).
    pub defaulted: usize,
    /// Total violations collected across all inputs.
    pub total_violations: usize,
}

/// PolicyIR evaluation engine. Stateless — all state is in the policy + input.
pub struct Engine {
    // reserved for future: compiled regex cache, etc.
}

impl Engine {
    pub fn new() -> Self {
        Engine {}
    }

    /// Compile a JSON value into a typed Policy AST.
    pub fn compile(&self, json: Value) -> Result<Policy> {
        crate::parser::parse_policy(json)
    }

    /// Compile a JSON string into a typed Policy AST.
    pub fn compile_str(&self, s: &str) -> Result<Policy> {
        crate::parser::parse_policy_str(s)
    }

    /// Evaluate a policy against an input JSON document.
    /// The input is wrapped as `{"input": <your_data>}` internally if it doesn't
    /// already have an "input" key at the top level.
    pub fn evaluate(&self, policy: &Policy, input: &Value) -> Result<EvalResult> {
        // Wrap input under "input" key if needed
        let wrapped;
        let root = if input.get("input").is_some() {
            input
        } else {
            wrapped = serde_json::json!({"input": input});
            &wrapped
        };

        // 1. Evaluate allow rules (OR'd — first match wins)
        let mut decision = policy.default.clone();
        for rule in &policy.rules {
            if eval_conditions(&rule.when, root, &Value::Null)? {
                decision = rule.value.clone().unwrap_or(Value::Bool(true));
                break;
            }
        }

        // 2. Evaluate deny rules (hierarchical override)
        let mut violations = Vec::new();
        for deny in &policy.deny {
            if eval_conditions(&deny.when, root, &Value::Null)? {
                let msg = interpolate_msg(&deny.msg, root);
                violations.push(msg);
            }
        }

        let denied = !violations.is_empty();
        if denied {
            decision = Value::Bool(false);
        }

        Ok(EvalResult {
            decision,
            violations,
            denied,
        })
    }

    /// Evaluate a policy against many inputs sequentially.
    /// Use `evaluate_batch_par` for parallel evaluation on large batches.
    pub fn evaluate_batch(&self, policy: &Policy, inputs: &[Value]) -> Result<BatchResult> {
        let mut results = Vec::with_capacity(inputs.len());
        for input in inputs {
            results.push(self.evaluate(policy, input)?);
        }
        Ok(summarize_batch(results))
    }

    /// Evaluate a policy against many inputs in parallel using rayon.
    /// Splits work across all available CPU cores.
    pub fn evaluate_batch_par(&self, policy: &Policy, inputs: &[Value]) -> Result<BatchResult> {
        let results: Vec<EvalResult> = inputs
            .par_iter()
            .map(|input| self.evaluate(policy, input))
            .collect::<Result<Vec<_>>>()?;
        Ok(summarize_batch(results))
    }
}

/// Summarize a vec of individual results into a BatchResult with counters.
pub fn summarize_batch(results: Vec<EvalResult>) -> BatchResult {
    let mut allowed = 0usize;
    let mut denied = 0usize;
    let mut defaulted = 0usize;
    let mut total_violations = 0usize;

    for r in &results {
        total_violations += r.violations.len();
        if r.denied {
            denied += 1;
        } else if r.decision == Value::Bool(true) || r.decision.is_string() {
            // truthy: true or any non-default string value
            allowed += 1;
        } else {
            defaulted += 1;
        }
    }

    BatchResult {
        results,
        allowed,
        denied,
        defaulted,
        total_violations,
    }
}

impl Default for Engine {
    fn default() -> Self {
        Self::new()
    }
}

// ── PolicyStore ─────────────────────────────────────────────────────────────

/// A store that holds multiple policies indexed by package name.
/// Use when you have many policies and need to route evaluation by package.
pub struct PolicyStore {
    engine: Engine,
    policies: HashMap<String, Policy>,
}

impl PolicyStore {
    pub fn new() -> Self {
        PolicyStore {
            engine: Engine::new(),
            policies: HashMap::new(),
        }
    }

    /// Add a policy to the store. Indexed by its `package` field.
    /// Overwrites any existing policy with the same package name.
    pub fn add(&mut self, policy: Policy) {
        self.policies.insert(policy.package.clone(), policy);
    }

    /// Compile JSON and add to the store.
    pub fn add_json(&mut self, json: Value) -> Result<()> {
        let policy = self.engine.compile(json)?;
        self.add(policy);
        Ok(())
    }

    /// Get a policy by package name.
    pub fn get(&self, package: &str) -> Option<&Policy> {
        self.policies.get(package)
    }

    /// Evaluate a specific package against an input.
    pub fn evaluate(&self, package: &str, input: &Value) -> Result<EvalResult> {
        let policy = self.policies.get(package).ok_or_else(|| {
            PirError::Parse(format!("no policy for package: {package}"))
        })?;
        self.engine.evaluate(policy, input)
    }

    /// Evaluate a specific package against many inputs in parallel.
    pub fn evaluate_batch_par(&self, package: &str, inputs: &[Value]) -> Result<BatchResult> {
        let policy = self.policies.get(package).ok_or_else(|| {
            PirError::Parse(format!("no policy for package: {package}"))
        })?;
        self.engine.evaluate_batch_par(policy, inputs)
    }

    /// List all loaded package names.
    pub fn packages(&self) -> Vec<&str> {
        self.policies.keys().map(|k| k.as_str()).collect()
    }

    /// Number of loaded policies.
    pub fn len(&self) -> usize {
        self.policies.len()
    }

    /// Whether the store is empty.
    pub fn is_empty(&self) -> bool {
        self.policies.is_empty()
    }
}

// ── Condition evaluation ────────────────────────────────────────────────────

/// Evaluate a list of conditions (AND'd — all must pass).
fn eval_conditions(conditions: &[Condition], root: &Value, scope: &Value) -> Result<bool> {
    for cond in conditions {
        if !eval_condition(cond, root, scope)? {
            return Ok(false); // short-circuit AND
        }
    }
    Ok(true)
}

/// Evaluate a single condition.
fn eval_condition(cond: &Condition, root: &Value, scope: &Value) -> Result<bool> {
    match cond {
        Condition::Compare { field, op, value } => {
            let field_val = resolve_field(field, root, scope);
            Ok(compare_values(&field_val, op, value))
        }

        Condition::In { field, values } => {
            let field_val = resolve_field(field, root, scope);
            Ok(values.iter().any(|v| values_equal(&field_val, v)))
        }

        Condition::NotIn { field, values } => {
            let field_val = resolve_field(field, root, scope);
            Ok(!values.iter().any(|v| values_equal(&field_val, v)))
        }

        Condition::Not { condition } => {
            Ok(!eval_condition(condition, root, scope)?)
        }

        Condition::Any { over, binding, conditions } => {
            let arr = resolve_field(over, root, scope);
            let items = arr.as_array().ok_or_else(|| PirError::NotAnArray(over.clone()))?;
            for item in items {
                // Create a scope where `binding` maps to the current item
                let scoped = make_scope(binding, item, scope);
                if eval_conditions(conditions, root, &scoped)? {
                    return Ok(true); // short-circuit existential
                }
            }
            Ok(false)
        }

        Condition::All { over, binding, conditions } => {
            let arr = resolve_field(over, root, scope);
            let items = arr.as_array().ok_or_else(|| PirError::NotAnArray(over.clone()))?;
            if items.is_empty() {
                return Ok(true); // vacuous truth
            }
            for item in items {
                let scoped = make_scope(binding, item, scope);
                if !eval_conditions(conditions, root, &scoped)? {
                    return Ok(false); // short-circuit universal
                }
            }
            Ok(true)
        }

        Condition::Aggregate { agg, over, filter, compare, value } => {
            let arr = resolve_field(over, root, scope);
            let items = arr.as_array().ok_or_else(|| PirError::NotAnArray(over.clone()))?;

            let result = compute_aggregate(agg, items, filter, root, scope)?;
            Ok(compare_values(&result, compare, value))
        }

        Condition::Nested { field, conditions } => {
            let obj = resolve_field(field, root, scope);
            if obj.is_null() {
                return Ok(false);
            }
            // Use the nested object as the new scope
            eval_conditions(conditions, root, &obj)
        }

        Condition::FieldCompare { left, op, right } => {
            let lv = resolve_field(left, root, scope);
            let rv = resolve_field(right, root, scope);
            Ok(compare_values(&lv, op, &rv))
        }

        Condition::Exists { field } => {
            let v = resolve_field(field, root, scope);
            Ok(!v.is_null())
        }
    }
}

// ── Field resolution ────────────────────────────────────────────────────────

/// Resolve a dot-path field reference against root and current scope.
///
/// Resolution order:
/// 1. If path starts with "input.", resolve from root
/// 2. If scope has a matching top-level key, resolve from scope
/// 3. Try root as fallback
fn resolve_field(path: &str, root: &Value, scope: &Value) -> Value {
    let parts: Vec<&str> = path.split('.').collect();

    // Direct input path: input.user.role → root["input"]["user"]["role"]
    if parts.first() == Some(&"input") {
        return walk_path(root, &parts);
    }

    // Scope variable: item.name → scope["item"]["name"] or scope["name"]
    if !scope.is_null() {
        // Try scope as { "binding_name": { ... } }
        let from_scope = walk_path(scope, &parts);
        if !from_scope.is_null() {
            return from_scope;
        }

        // If binding is a flat value and there's only one part, try scope directly
        if parts.len() >= 2 {
            // Try scope[parts[1..]] (skip the binding name, treat scope as the bound value)
            let from_inner = walk_path(scope, &parts[1..]);
            if !from_inner.is_null() {
                return from_inner;
            }
        }
    }

    // Fallback: try root
    walk_path(root, &parts)
}

/// Walk a dot-path from a JSON value.
fn walk_path(value: &Value, parts: &[&str]) -> Value {
    let mut current = value;
    for part in parts {
        match current {
            Value::Object(map) => {
                if let Some(v) = map.get(*part) {
                    current = v;
                } else {
                    return Value::Null;
                }
            }
            Value::Array(arr) => {
                // Support numeric indexing: items.0.name
                if let Ok(idx) = part.parse::<usize>() {
                    if let Some(v) = arr.get(idx) {
                        current = v;
                    } else {
                        return Value::Null;
                    }
                } else {
                    return Value::Null;
                }
            }
            _ => return Value::Null,
        }
    }
    current.clone()
}

// ── Scope management ────────────────────────────────────────────────────────

/// Create a new scope with a binding.
fn make_scope(binding: &str, item: &Value, _parent: &Value) -> Value {
    serde_json::json!({ binding: item })
}

// ── Comparison ──────────────────────────────────────────────────────────────

fn compare_values(left: &Value, op: &Op, right: &Value) -> bool {
    match op {
        Op::Eq => values_equal(left, right),
        Op::Neq => !values_equal(left, right),
        Op::Gt => numeric_cmp(left, right).is_some_and(|o| o == std::cmp::Ordering::Greater),
        Op::Gte => numeric_cmp(left, right).is_some_and(|o| o != std::cmp::Ordering::Less),
        Op::Lt => numeric_cmp(left, right).is_some_and(|o| o == std::cmp::Ordering::Less),
        Op::Lte => numeric_cmp(left, right).is_some_and(|o| o != std::cmp::Ordering::Greater),
        Op::Contains => string_op(left, right, |hay, needle| hay.contains(needle)),
        Op::StartsWith => string_op(left, right, |hay, needle| hay.starts_with(needle)),
        Op::EndsWith => string_op(left, right, |hay, needle| hay.ends_with(needle)),
        Op::Matches => regex_match(left, right),
    }
}

fn values_equal(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(a), Value::Number(b)) => {
            // Compare numbers by f64 value to handle int/float mismatches
            a.as_f64() == b.as_f64()
        }
        _ => a == b,
    }
}

fn numeric_cmp(a: &Value, b: &Value) -> Option<std::cmp::Ordering> {
    let af = a.as_f64()?;
    let bf = b.as_f64()?;
    af.partial_cmp(&bf)
}

fn string_op(left: &Value, right: &Value, f: fn(&str, &str) -> bool) -> bool {
    match (left.as_str(), right.as_str()) {
        (Some(l), Some(r)) => f(l, r),
        _ => false,
    }
}

fn regex_match(left: &Value, right: &Value) -> bool {
    match (left.as_str(), right.as_str()) {
        (Some(hay), Some(pattern)) => {
            regex::Regex::new(pattern)
                .map(|re| re.is_match(hay))
                .unwrap_or(false)
        }
        _ => false,
    }
}

// ── Aggregation ─────────────────────────────────────────────────────────────

fn compute_aggregate(
    agg: &Aggregate,
    items: &[Value],
    filter: &[Condition],
    root: &Value,
    _scope: &Value,
) -> Result<Value> {
    // Filter items if filter conditions are provided
    let filtered: Vec<&Value> = if filter.is_empty() {
        items.iter().collect()
    } else {
        items
            .iter()
            .filter(|item| {
                let scoped = serde_json::json!({"item": item});
                eval_conditions(filter, root, &scoped).unwrap_or(false)
            })
            .collect()
    };

    match agg {
        Aggregate::Count => Ok(Value::Number(filtered.len().into())),
        Aggregate::Sum => {
            let s: f64 = filtered.iter().filter_map(|v| v.as_f64()).sum();
            Ok(serde_json::json!(s))
        }
        Aggregate::Min => {
            let m = filtered.iter().filter_map(|v| v.as_f64()).fold(f64::INFINITY, f64::min);
            if m == f64::INFINITY {
                Ok(Value::Null)
            } else {
                Ok(serde_json::json!(m))
            }
        }
        Aggregate::Max => {
            let m = filtered.iter().filter_map(|v| v.as_f64()).fold(f64::NEG_INFINITY, f64::max);
            if m == f64::NEG_INFINITY {
                Ok(Value::Null)
            } else {
                Ok(serde_json::json!(m))
            }
        }
    }
}

// ── Message interpolation ───────────────────────────────────────────────────

/// Simple {field.path} interpolation in deny messages.
fn interpolate_msg(template: &str, root: &Value) -> String {
    let mut result = template.to_string();
    let mut start = 0;
    while let Some(open) = result[start..].find('{') {
        let open = start + open;
        if let Some(close) = result[open..].find('}') {
            let close = open + close;
            let field_path = &result[open + 1..close];
            let val = resolve_field(field_path, root, &Value::Null);
            let replacement = match &val {
                Value::String(s) => s.clone(),
                Value::Null => "null".to_string(),
                other => other.to_string(),
            };
            result = format!("{}{}{}", &result[..open], replacement, &result[close + 1..]);
            start = open + replacement.len();
        } else {
            break;
        }
    }
    result
}

// ── Tests ───────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn engine() -> Engine {
        Engine::new()
    }

    #[test]
    fn simple_allow() {
        let e = engine();
        let p = e.compile(json!({
            "package": "test",
            "default": false,
            "rules": [{"when": [{"kind": "compare", "field": "input.role", "op": "eq", "value": "admin"}]}]
        })).unwrap();

        let r = e.evaluate(&p, &json!({"role": "admin"})).unwrap();
        assert_eq!(r.decision, json!(true));

        let r = e.evaluate(&p, &json!({"role": "user"})).unwrap();
        assert_eq!(r.decision, json!(false));
    }

    #[test]
    fn multiple_rules_or() {
        let e = engine();
        let p = e.compile(json!({
            "package": "test",
            "default": false,
            "rules": [
                {"when": [{"kind": "compare", "field": "input.role", "op": "eq", "value": "admin"}]},
                {"when": [{"kind": "compare", "field": "input.role", "op": "eq", "value": "editor"}]}
            ]
        })).unwrap();

        assert_eq!(e.evaluate(&p, &json!({"role": "editor"})).unwrap().decision, json!(true));
        assert_eq!(e.evaluate(&p, &json!({"role": "viewer"})).unwrap().decision, json!(false));
    }

    #[test]
    fn and_conditions() {
        let e = engine();
        let p = e.compile(json!({
            "package": "test",
            "default": false,
            "rules": [{
                "when": [
                    {"kind": "compare", "field": "input.role", "op": "eq", "value": "admin"},
                    {"kind": "compare", "field": "input.active", "op": "eq", "value": true}
                ]
            }]
        })).unwrap();

        assert_eq!(e.evaluate(&p, &json!({"role": "admin", "active": true})).unwrap().decision, json!(true));
        assert_eq!(e.evaluate(&p, &json!({"role": "admin", "active": false})).unwrap().decision, json!(false));
    }

    #[test]
    fn deny_overrides_allow() {
        let e = engine();
        let p = e.compile(json!({
            "package": "test",
            "default": false,
            "rules": [{"when": [{"kind": "compare", "field": "input.role", "op": "eq", "value": "admin"}]}],
            "deny": [{"when": [{"kind": "compare", "field": "input.suspended", "op": "eq", "value": true}], "msg": "account suspended"}]
        })).unwrap();

        let r = e.evaluate(&p, &json!({"role": "admin", "suspended": true})).unwrap();
        assert_eq!(r.decision, json!(false));
        assert!(r.denied);
        assert_eq!(r.violations, vec!["account suspended"]);
    }

    #[test]
    fn set_membership() {
        let e = engine();
        let p = e.compile(json!({
            "package": "test",
            "default": false,
            "rules": [{
                "when": [{"kind": "in", "field": "input.role", "values": ["admin", "editor", "moderator"]}]
            }]
        })).unwrap();

        assert_eq!(e.evaluate(&p, &json!({"role": "editor"})).unwrap().decision, json!(true));
        assert_eq!(e.evaluate(&p, &json!({"role": "viewer"})).unwrap().decision, json!(false));
    }

    #[test]
    fn numeric_comparisons() {
        let e = engine();
        let p = e.compile(json!({
            "package": "test",
            "default": "standard",
            "rules": [
                {"when": [{"kind": "compare", "field": "input.score", "op": "gte", "value": 90}], "value": "excellent"},
                {"when": [{"kind": "compare", "field": "input.score", "op": "gte", "value": 70}], "value": "good"}
            ]
        })).unwrap();

        assert_eq!(e.evaluate(&p, &json!({"score": 95})).unwrap().decision, json!("excellent"));
        assert_eq!(e.evaluate(&p, &json!({"score": 80})).unwrap().decision, json!("good"));
        assert_eq!(e.evaluate(&p, &json!({"score": 50})).unwrap().decision, json!("standard"));
    }

    #[test]
    fn negation() {
        let e = engine();
        let p = e.compile(json!({
            "package": "test",
            "default": false,
            "rules": [{
                "when": [{
                    "kind": "not",
                    "condition": {"kind": "compare", "field": "input.blocked", "op": "eq", "value": true}
                }]
            }]
        })).unwrap();

        assert_eq!(e.evaluate(&p, &json!({"blocked": false})).unwrap().decision, json!(true));
        assert_eq!(e.evaluate(&p, &json!({"blocked": true})).unwrap().decision, json!(false));
    }

    #[test]
    fn any_iteration() {
        let e = engine();
        let p = e.compile(json!({
            "package": "test",
            "default": false,
            "rules": [{
                "when": [{
                    "kind": "any",
                    "over": "input.items",
                    "as": "item",
                    "where": [
                        {"kind": "compare", "field": "item.status", "op": "eq", "value": "active"}
                    ]
                }]
            }]
        })).unwrap();

        assert_eq!(
            e.evaluate(&p, &json!({"items": [{"status": "inactive"}, {"status": "active"}]})).unwrap().decision,
            json!(true)
        );
        assert_eq!(
            e.evaluate(&p, &json!({"items": [{"status": "inactive"}, {"status": "deleted"}]})).unwrap().decision,
            json!(false)
        );
    }

    #[test]
    fn all_iteration() {
        let e = engine();
        let p = e.compile(json!({
            "package": "test",
            "default": false,
            "rules": [{
                "when": [{
                    "kind": "all",
                    "over": "input.users",
                    "as": "u",
                    "where": [
                        {"kind": "compare", "field": "u.verified", "op": "eq", "value": true}
                    ]
                }]
            }]
        })).unwrap();

        assert_eq!(
            e.evaluate(&p, &json!({"users": [{"verified": true}, {"verified": true}]})).unwrap().decision,
            json!(true)
        );
        assert_eq!(
            e.evaluate(&p, &json!({"users": [{"verified": true}, {"verified": false}]})).unwrap().decision,
            json!(false)
        );
        // Empty array → vacuous truth
        assert_eq!(
            e.evaluate(&p, &json!({"users": []})).unwrap().decision,
            json!(true)
        );
    }

    #[test]
    fn aggregate_count() {
        let e = engine();
        let p = e.compile(json!({
            "package": "test",
            "default": false,
            "rules": [{
                "when": [{
                    "kind": "aggregate",
                    "agg": "count",
                    "over": "input.items",
                    "filter": [
                        {"kind": "compare", "field": "item.active", "op": "eq", "value": true}
                    ],
                    "compare": "gte",
                    "value": 2
                }]
            }]
        })).unwrap();

        assert_eq!(
            e.evaluate(&p, &json!({"items": [
                {"active": true}, {"active": false}, {"active": true}
            ]})).unwrap().decision,
            json!(true)
        );
        assert_eq!(
            e.evaluate(&p, &json!({"items": [
                {"active": true}, {"active": false}
            ]})).unwrap().decision,
            json!(false)
        );
    }

    #[test]
    fn aggregate_sum() {
        let e = engine();
        let p = e.compile(json!({
            "package": "test",
            "default": false,
            "rules": [{
                "when": [{
                    "kind": "aggregate",
                    "agg": "sum",
                    "over": "input.amounts",
                    "compare": "gt",
                    "value": 100
                }]
            }]
        })).unwrap();

        assert_eq!(
            e.evaluate(&p, &json!({"amounts": [50, 60, 10]})).unwrap().decision,
            json!(true)
        );
    }

    #[test]
    fn nested_object() {
        let e = engine();
        let p = e.compile(json!({
            "package": "test",
            "default": false,
            "rules": [{
                "when": [{
                    "kind": "nested",
                    "field": "input.user",
                    "conditions": [
                        {"kind": "compare", "field": "input.user.role", "op": "eq", "value": "admin"},
                        {"kind": "compare", "field": "input.user.age", "op": "gte", "value": 18}
                    ]
                }]
            }]
        })).unwrap();

        assert_eq!(
            e.evaluate(&p, &json!({"user": {"role": "admin", "age": 25}})).unwrap().decision,
            json!(true)
        );
    }

    #[test]
    fn field_compare() {
        let e = engine();
        let p = e.compile(json!({
            "package": "test",
            "default": false,
            "rules": [{
                "when": [{
                    "kind": "field_compare",
                    "left": "input.expiry",
                    "op": "gt",
                    "right": "input.today"
                }]
            }]
        })).unwrap();

        assert_eq!(
            e.evaluate(&p, &json!({"expiry": 20261231, "today": 20260928})).unwrap().decision,
            json!(true)
        );
    }

    #[test]
    fn exists_check() {
        let e = engine();
        let p = e.compile(json!({
            "package": "test",
            "default": false,
            "rules": [{
                "when": [{"kind": "exists", "field": "input.token"}]
            }]
        })).unwrap();

        assert_eq!(e.evaluate(&p, &json!({"token": "abc123"})).unwrap().decision, json!(true));
        assert_eq!(e.evaluate(&p, &json!({"no_token": true})).unwrap().decision, json!(false));
    }

    #[test]
    fn string_ops() {
        let e = engine();
        let p = e.compile(json!({
            "package": "test",
            "default": false,
            "rules": [{
                "when": [
                    {"kind": "compare", "field": "input.email", "op": "ends_with", "value": "@company.com"}
                ]
            }]
        })).unwrap();

        assert_eq!(e.evaluate(&p, &json!({"email": "alice@company.com"})).unwrap().decision, json!(true));
        assert_eq!(e.evaluate(&p, &json!({"email": "alice@gmail.com"})).unwrap().decision, json!(false));
    }

    #[test]
    fn regex_match() {
        let e = engine();
        let p = e.compile(json!({
            "package": "test",
            "default": false,
            "rules": [{
                "when": [
                    {"kind": "compare", "field": "input.ip", "op": "matches", "value": r"^10\.0\."}
                ]
            }]
        })).unwrap();

        assert_eq!(e.evaluate(&p, &json!({"ip": "10.0.1.5"})).unwrap().decision, json!(true));
        assert_eq!(e.evaluate(&p, &json!({"ip": "192.168.1.1"})).unwrap().decision, json!(false));
    }

    #[test]
    fn deny_message_interpolation() {
        let e = engine();
        let p = e.compile(json!({
            "package": "test",
            "default": false,
            "rules": [{"when": [{"kind": "compare", "field": "input.role", "op": "eq", "value": "admin"}]}],
            "deny": [{
                "when": [{"kind": "compare", "field": "input.suspended", "op": "eq", "value": true}],
                "msg": "user {input.name} is suspended"
            }]
        })).unwrap();

        let r = e.evaluate(&p, &json!({"role": "admin", "suspended": true, "name": "Alice"})).unwrap();
        assert_eq!(r.violations, vec!["user Alice is suspended"]);
    }

    #[test]
    fn classification_output() {
        let e = engine();
        let p = e.compile(json!({
            "package": "classifier",
            "default": "low",
            "rules": [
                {"when": [{"kind": "compare", "field": "input.severity", "op": "gte", "value": 9}], "value": "critical"},
                {"when": [{"kind": "compare", "field": "input.severity", "op": "gte", "value": 7}], "value": "high"},
                {"when": [{"kind": "compare", "field": "input.severity", "op": "gte", "value": 4}], "value": "medium"}
            ]
        })).unwrap();

        assert_eq!(e.evaluate(&p, &json!({"severity": 10})).unwrap().decision, json!("critical"));
        assert_eq!(e.evaluate(&p, &json!({"severity": 8})).unwrap().decision, json!("high"));
        assert_eq!(e.evaluate(&p, &json!({"severity": 5})).unwrap().decision, json!("medium"));
        assert_eq!(e.evaluate(&p, &json!({"severity": 2})).unwrap().decision, json!("low"));
    }

    #[test]
    fn complex_real_world_policy() {
        let e = engine();
        // Employee expense approval policy
        let p = e.compile(json!({
            "package": "expense.approval",
            "default": false,
            "rules": [
                {
                    "when": [
                        {"kind": "compare", "field": "input.amount", "op": "lt", "value": 100},
                        {"kind": "compare", "field": "input.employee.active", "op": "eq", "value": true}
                    ],
                    "value": "auto_approved"
                },
                {
                    "when": [
                        {"kind": "compare", "field": "input.amount", "op": "gte", "value": 100},
                        {"kind": "compare", "field": "input.amount", "op": "lt", "value": 5000},
                        {"kind": "in", "field": "input.category", "values": ["travel", "equipment", "training"]},
                        {"kind": "compare", "field": "input.approver.level", "op": "gte", "value": 2}
                    ],
                    "value": "manager_approved"
                },
                {
                    "when": [
                        {"kind": "compare", "field": "input.amount", "op": "gte", "value": 5000},
                        {"kind": "compare", "field": "input.approver.level", "op": "gte", "value": 4},
                        {"kind": "all", "over": "input.receipts", "as": "r",
                         "where": [{"kind": "exists", "field": "r.url"}]}
                    ],
                    "value": "director_approved"
                }
            ],
            "deny": [
                {
                    "when": [{"kind": "compare", "field": "input.employee.active", "op": "eq", "value": false}],
                    "msg": "inactive employee"
                },
                {
                    "when": [
                        {"kind": "compare", "field": "input.amount", "op": "gte", "value": 5000},
                        {"kind": "aggregate", "agg": "count", "over": "input.receipts", "compare": "lt", "value": 1}
                    ],
                    "msg": "expenses over 5000 require at least one receipt"
                }
            ]
        })).unwrap();

        // Auto-approve small expense
        let r = e.evaluate(&p, &json!({
            "amount": 50,
            "employee": {"active": true},
            "category": "supplies",
            "receipts": []
        })).unwrap();
        assert_eq!(r.decision, json!("auto_approved"));

        // Deny inactive employee
        let r = e.evaluate(&p, &json!({
            "amount": 50,
            "employee": {"active": false},
            "category": "supplies",
            "receipts": []
        })).unwrap();
        assert!(r.denied);
        assert_eq!(r.violations, vec!["inactive employee"]);

        // Director approved with receipts
        let r = e.evaluate(&p, &json!({
            "amount": 10000,
            "employee": {"active": true},
            "category": "equipment",
            "approver": {"level": 5},
            "receipts": [{"url": "https://receipt.com/1"}]
        })).unwrap();
        assert_eq!(r.decision, json!("director_approved"));
        assert!(!r.denied);
    }

    #[test]
    fn batch_sequential() {
        let e = engine();
        let p = e.compile(json!({
            "package": "test",
            "default": false,
            "rules": [{"when": [{"kind": "compare", "field": "input.role", "op": "eq", "value": "admin"}]}],
            "deny": [{"when": [{"kind": "compare", "field": "input.banned", "op": "eq", "value": true}], "msg": "banned"}]
        })).unwrap();

        let inputs = vec![
            json!({"role": "admin", "banned": false}),   // allowed
            json!({"role": "user", "banned": false}),     // defaulted
            json!({"role": "admin", "banned": true}),     // denied
            json!({"role": "editor", "banned": false}),   // defaulted
        ];

        let batch = e.evaluate_batch(&p, &inputs).unwrap();
        assert_eq!(batch.results.len(), 4);
        assert_eq!(batch.allowed, 1);
        assert_eq!(batch.denied, 1);
        assert_eq!(batch.defaulted, 2);
        assert_eq!(batch.total_violations, 1);
    }

    #[test]
    fn batch_parallel() {
        let e = engine();
        let p = e.compile(json!({
            "package": "test",
            "default": false,
            "rules": [{"when": [{"kind": "compare", "field": "input.score", "op": "gte", "value": 50}]}]
        })).unwrap();

        // 1000 inputs
        let inputs: Vec<Value> = (0..1000)
            .map(|i| json!({"score": i}))
            .collect();

        let batch = e.evaluate_batch_par(&p, &inputs).unwrap();
        assert_eq!(batch.results.len(), 1000);
        // scores 50..999 → 950 allowed, 0..49 → 50 defaulted
        assert_eq!(batch.allowed, 950);
        assert_eq!(batch.defaulted, 50);
        assert_eq!(batch.denied, 0);
    }

    #[test]
    fn batch_large_with_deny() {
        let e = engine();
        let p = e.compile(json!({
            "package": "test",
            "default": false,
            "rules": [{"when": [{"kind": "compare", "field": "input.active", "op": "eq", "value": true}]}],
            "deny": [{"when": [{"kind": "compare", "field": "input.id", "op": "lt", "value": 10}], "msg": "id too low"}]
        })).unwrap();

        let inputs: Vec<Value> = (0..10000)
            .map(|i| json!({"active": true, "id": i}))
            .collect();

        let batch = e.evaluate_batch_par(&p, &inputs).unwrap();
        assert_eq!(batch.results.len(), 10000);
        assert_eq!(batch.denied, 10);          // ids 0..9
        assert_eq!(batch.allowed, 9990);       // ids 10..9999
        assert_eq!(batch.total_violations, 10);
    }

    #[test]
    fn policy_store_routing() {
        let mut store = PolicyStore::new();

        store.add_json(json!({
            "package": "auth.login",
            "default": false,
            "rules": [{"when": [{"kind": "compare", "field": "input.role", "op": "eq", "value": "admin"}]}]
        })).unwrap();

        store.add_json(json!({
            "package": "auth.api",
            "default": false,
            "rules": [{"when": [{"kind": "compare", "field": "input.token_valid", "op": "eq", "value": true}]}]
        })).unwrap();

        store.add_json(json!({
            "package": "risk.scoring",
            "default": "low",
            "rules": [
                {"when": [{"kind": "compare", "field": "input.amount", "op": "gte", "value": 10000}], "value": "high"},
                {"when": [{"kind": "compare", "field": "input.amount", "op": "gte", "value": 1000}], "value": "medium"}
            ]
        })).unwrap();

        assert_eq!(store.len(), 3);

        // Route to different policies by package name
        let r = store.evaluate("auth.login", &json!({"role": "admin"})).unwrap();
        assert_eq!(r.decision, json!(true));

        let r = store.evaluate("auth.login", &json!({"role": "user"})).unwrap();
        assert_eq!(r.decision, json!(false));

        let r = store.evaluate("auth.api", &json!({"token_valid": true})).unwrap();
        assert_eq!(r.decision, json!(true));

        let r = store.evaluate("risk.scoring", &json!({"amount": 50000})).unwrap();
        assert_eq!(r.decision, json!("high"));

        let r = store.evaluate("risk.scoring", &json!({"amount": 5000})).unwrap();
        assert_eq!(r.decision, json!("medium"));

        let r = store.evaluate("risk.scoring", &json!({"amount": 100})).unwrap();
        assert_eq!(r.decision, json!("low"));

        // Unknown package → error
        assert!(store.evaluate("unknown.pkg", &json!({})).is_err());
    }

    #[test]
    fn policy_store_batch() {
        let mut store = PolicyStore::new();
        store.add_json(json!({
            "package": "access.check",
            "default": false,
            "rules": [{"when": [{"kind": "compare", "field": "input.level", "op": "gte", "value": 5}]}]
        })).unwrap();

        let inputs: Vec<Value> = (0..1000).map(|i| json!({"level": i % 10})).collect();
        let batch = store.evaluate_batch_par("access.check", &inputs).unwrap();
        assert_eq!(batch.results.len(), 1000);
        // levels 5,6,7,8,9 → 500 allowed; 0,1,2,3,4 → 500 defaulted
        assert_eq!(batch.allowed, 500);
        assert_eq!(batch.defaulted, 500);
    }
}
