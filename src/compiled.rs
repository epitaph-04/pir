//! Compiled policy — pre-processes the AST at load time for zero-overhead evaluation.
//!
//! Optimizations:
//! - Field paths pre-split into segments (no per-eval string splitting)
//! - Regex patterns pre-compiled (no per-eval regex compilation)
//! - Conditions flattened into a contiguous Vec (cache-friendly layout)
//! - Default and rule outputs cloned once, reused by reference

use crate::ast::*;
use crate::error::{PirError, Result};
use regex::Regex;
use serde_json::Value;
use smallvec::SmallVec;
use std::collections::HashMap;
use std::sync::Arc;

/// Pre-split field path. Stack-allocated for paths up to 6 segments (covers 99% of policies).
pub type FieldPath = SmallVec<[Arc<str>; 6]>;

fn split_path(path: &str) -> FieldPath {
    path.split('.').map(|s| Arc::from(s)).collect()
}

// ── Compiled types ──────────────────────────────────────────────────────────

/// A fully compiled policy ready for evaluation.
#[derive(Debug, Clone)]
pub struct CompiledPolicy {
    pub package: Arc<str>,
    pub default: Value,
    pub schema: Option<Schema>,
    pub rules: Vec<CompiledRule>,
    pub deny: Vec<CompiledDenyRule>,
}

#[derive(Debug, Clone)]
pub struct CompiledRule {
    pub when: Vec<CompiledCondition>,
    pub value: Option<Value>,
}

#[derive(Debug, Clone)]
pub struct CompiledDenyRule {
    pub when: Vec<CompiledCondition>,
    pub msg_template: Arc<str>,
    /// Pre-parsed interpolation slots: (literal_before, field_path) pairs.
    pub msg_parts: Vec<MsgPart>,
}

#[derive(Debug, Clone)]
pub enum MsgPart {
    Literal(Arc<str>),
    Field(FieldPath),
}

#[derive(Debug, Clone)]
pub enum CompiledCondition {
    Compare {
        field: FieldPath,
        op: Op,
        value: Value,
    },
    In {
        field: FieldPath,
        values: Vec<Value>,
    },
    NotIn {
        field: FieldPath,
        values: Vec<Value>,
    },
    Not {
        condition: Box<CompiledCondition>,
    },
    Any {
        over: FieldPath,
        binding: Arc<str>,
        conditions: Vec<CompiledCondition>,
    },
    All {
        over: FieldPath,
        binding: Arc<str>,
        conditions: Vec<CompiledCondition>,
    },
    Aggregate {
        agg: Aggregate,
        over: FieldPath,
        filter: Vec<CompiledCondition>,
        compare: Op,
        value: Value,
    },
    Nested {
        field: FieldPath,
        conditions: Vec<CompiledCondition>,
    },
    FieldCompare {
        left: FieldPath,
        op: Op,
        right: FieldPath,
    },
    Exists {
        field: FieldPath,
    },
    /// Pre-compiled regex match (compiled once at load, reused every eval).
    RegexMatch {
        field: FieldPath,
        regex: Arc<Regex>,
    },
}

// ── Compilation ─────────────────────────────────────────────────────────────

/// Compile an AST policy into an optimized CompiledPolicy.
pub fn compile_policy(policy: &Policy) -> Result<CompiledPolicy> {
    Ok(CompiledPolicy {
        package: Arc::from(policy.package.as_str()),
        default: policy.default.clone(),
        schema: policy.schema.clone(),
        rules: policy.rules.iter().map(compile_rule).collect::<Result<_>>()?,
        deny: policy.deny.iter().map(compile_deny_rule).collect::<Result<_>>()?,
    })
}

fn compile_rule(rule: &Rule) -> Result<CompiledRule> {
    Ok(CompiledRule {
        when: rule.when.iter().map(compile_condition).collect::<Result<_>>()?,
        value: rule.value.clone(),
    })
}

fn compile_deny_rule(rule: &DenyRule) -> Result<CompiledDenyRule> {
    Ok(CompiledDenyRule {
        when: rule.when.iter().map(compile_condition).collect::<Result<_>>()?,
        msg_template: Arc::from(rule.msg.as_str()),
        msg_parts: parse_msg_template(&rule.msg),
    })
}

fn compile_condition(cond: &Condition) -> Result<CompiledCondition> {
    match cond {
        Condition::Compare { field, op, value } => {
            // Special case: Op::Matches → pre-compile regex
            if *op == Op::Matches {
                if let Some(pattern) = value.as_str() {
                    let re = Regex::new(pattern)
                        .map_err(|e| PirError::InvalidRegex(e.to_string()))?;
                    return Ok(CompiledCondition::RegexMatch {
                        field: split_path(field),
                        regex: Arc::new(re),
                    });
                }
            }
            Ok(CompiledCondition::Compare {
                field: split_path(field),
                op: *op,
                value: value.clone(),
            })
        }
        Condition::In { field, values } => Ok(CompiledCondition::In {
            field: split_path(field),
            values: values.clone(),
        }),
        Condition::NotIn { field, values } => Ok(CompiledCondition::NotIn {
            field: split_path(field),
            values: values.clone(),
        }),
        Condition::Not { condition } => Ok(CompiledCondition::Not {
            condition: Box::new(compile_condition(condition)?),
        }),
        Condition::Any { over, binding, conditions } => Ok(CompiledCondition::Any {
            over: split_path(over),
            binding: Arc::from(binding.as_str()),
            conditions: conditions.iter().map(compile_condition).collect::<Result<_>>()?,
        }),
        Condition::All { over, binding, conditions } => Ok(CompiledCondition::All {
            over: split_path(over),
            binding: Arc::from(binding.as_str()),
            conditions: conditions.iter().map(compile_condition).collect::<Result<_>>()?,
        }),
        Condition::Aggregate { agg, over, filter, compare, value } => Ok(CompiledCondition::Aggregate {
            agg: *agg,
            over: split_path(over),
            filter: filter.iter().map(compile_condition).collect::<Result<_>>()?,
            compare: *compare,
            value: value.clone(),
        }),
        Condition::Nested { field, conditions } => Ok(CompiledCondition::Nested {
            field: split_path(field),
            conditions: conditions.iter().map(compile_condition).collect::<Result<_>>()?,
        }),
        Condition::FieldCompare { left, op, right } => Ok(CompiledCondition::FieldCompare {
            left: split_path(left),
            op: *op,
            right: split_path(right),
        }),
        Condition::Exists { field } => Ok(CompiledCondition::Exists {
            field: split_path(field),
        }),
    }
}

fn parse_msg_template(template: &str) -> Vec<MsgPart> {
    let mut parts = Vec::new();
    let mut rest = template;
    while let Some(open) = rest.find('{') {
        if open > 0 {
            parts.push(MsgPart::Literal(Arc::from(&rest[..open])));
        }
        if let Some(close) = rest[open..].find('}') {
            let field = &rest[open + 1..open + close];
            parts.push(MsgPart::Field(split_path(field)));
            rest = &rest[open + close + 1..];
        } else {
            parts.push(MsgPart::Literal(Arc::from(rest)));
            return parts;
        }
    }
    if !rest.is_empty() {
        parts.push(MsgPart::Literal(Arc::from(rest)));
    }
    parts
}

// ── Fast evaluator on compiled policy ───────────────────────────────────────

/// Evaluate a compiled policy against input. Zero string splitting, zero regex compilation.
/// Returns a RuleConflict error if multiple rules match with different values.
pub fn eval_compiled(policy: &CompiledPolicy, root: &Value) -> Result<super::eval::EvalResult> {
    // 1. Allow rules — collect ALL matches, error on conflict
    let mut matched_values: Vec<Value> = Vec::new();
    let mut matched_indices: Vec<usize> = Vec::new();

    for (i, rule) in policy.rules.iter().enumerate() {
        if eval_compiled_conditions(&rule.when, root, &Value::Null)? {
            let val = rule.value.clone().unwrap_or(Value::Bool(true));
            matched_values.push(val);
            matched_indices.push(i);
        }
    }

    let mut decision = if matched_values.is_empty() {
        policy.default.clone()
    } else if matched_values.len() == 1 {
        matched_values.into_iter().next().unwrap()
    } else {
        // Multiple rules matched — check if they all produce the same value
        let first = &matched_values[0];
        let conflict = matched_values.iter().any(|v| v != first);
        if conflict {
            let details: Vec<String> = matched_indices.iter().zip(matched_values.iter())
                .map(|(idx, val)| format!("rule[{}]={}", idx, val))
                .collect();
            return Err(PirError::RuleConflict(
                format!("package '{}': rules produce different values: {}",
                    policy.package, details.join(", "))
            ));
        }
        // All matched rules produce the same value — no conflict
        matched_values.into_iter().next().unwrap()
    };

    // 2. Deny rules
    let mut violations = Vec::new();
    for deny in &policy.deny {
        if eval_compiled_conditions(&deny.when, root, &Value::Null)? {
            violations.push(interpolate_compiled_msg(&deny.msg_parts, root));
        }
    }

    let denied = !violations.is_empty();
    if denied {
        decision = Value::Bool(false);
    }

    Ok(super::eval::EvalResult {
        decision,
        violations,
        denied,
    })
}

fn eval_compiled_conditions(conds: &[CompiledCondition], root: &Value, scope: &Value) -> Result<bool> {
    for cond in conds {
        if !eval_compiled_condition(cond, root, scope)? {
            return Ok(false);
        }
    }
    Ok(true)
}

fn eval_compiled_condition(cond: &CompiledCondition, root: &Value, scope: &Value) -> Result<bool> {
    match cond {
        CompiledCondition::Compare { field, op, value } => {
            let fv = resolve_compiled(field, root, scope);
            Ok(compare_values(fv, op, value))
        }
        CompiledCondition::In { field, values } => {
            let fv = resolve_compiled(field, root, scope);
            Ok(values.iter().any(|v| values_equal(fv, v)))
        }
        CompiledCondition::NotIn { field, values } => {
            let fv = resolve_compiled(field, root, scope);
            Ok(!values.iter().any(|v| values_equal(fv, v)))
        }
        CompiledCondition::Not { condition } => {
            Ok(!eval_compiled_condition(condition, root, scope)?)
        }
        CompiledCondition::RegexMatch { field, regex } => {
            let fv = resolve_compiled(field, root, scope);
            Ok(fv.as_str().is_some_and(|s| regex.is_match(s)))
        }
        CompiledCondition::Any { over, binding, conditions } => {
            let arr = resolve_compiled(over, root, scope);
            let items = arr.as_array().ok_or_else(|| PirError::NotAnArray(format!("{:?}", over)))?;
            for item in items {
                let scoped = make_compiled_scope(binding, item);
                if eval_compiled_conditions(conditions, root, &scoped)? {
                    return Ok(true);
                }
            }
            Ok(false)
        }
        CompiledCondition::All { over, binding, conditions } => {
            let arr = resolve_compiled(over, root, scope);
            let items = arr.as_array().ok_or_else(|| PirError::NotAnArray(format!("{:?}", over)))?;
            if items.is_empty() {
                return Ok(true);
            }
            for item in items {
                let scoped = make_compiled_scope(binding, item);
                if !eval_compiled_conditions(conditions, root, &scoped)? {
                    return Ok(false);
                }
            }
            Ok(true)
        }
        CompiledCondition::Aggregate { agg, over, filter, compare, value } => {
            let arr = resolve_compiled(over, root, scope);
            let items = arr.as_array().ok_or_else(|| PirError::NotAnArray(format!("{:?}", over)))?;
            let result = compute_compiled_aggregate(agg, items, filter, root, scope)?;
            Ok(compare_values(&result, compare, value))
        }
        CompiledCondition::Nested { field, conditions } => {
            let obj = resolve_compiled(field, root, scope);
            if obj.is_null() {
                return Ok(false);
            }
            eval_compiled_conditions(conditions, root, obj)
        }
        CompiledCondition::FieldCompare { left, op, right } => {
            let lv = resolve_compiled(left, root, scope);
            let rv = resolve_compiled(right, root, scope);
            Ok(compare_values(lv, op, rv))
        }
        CompiledCondition::Exists { field } => {
            let v = resolve_compiled(field, root, scope);
            Ok(!v.is_null())
        }
    }
}

// ── Zero-copy field resolution (returns &Value, no clone) ───────────────────

fn resolve_compiled<'a>(path: &FieldPath, root: &'a Value, scope: &'a Value) -> &'a Value {
    // input.x.y.z → root["input"]["x"]["y"]["z"]
    if path.first().map(|s| s.as_ref()) == Some("input") {
        return walk_compiled(root, path);
    }
    // scope resolution
    if !scope.is_null() {
        let from_scope = walk_compiled(scope, path);
        if !from_scope.is_null() {
            return from_scope;
        }
        if path.len() >= 2 {
            let from_inner = walk_compiled(scope, &path[1..]);
            if !from_inner.is_null() {
                return from_inner;
            }
        }
    }
    walk_compiled(root, path)
}

fn walk_compiled<'a>(value: &'a Value, parts: &[Arc<str>]) -> &'a Value {
    let mut current = value;
    for part in parts {
        match current {
            Value::Object(map) => {
                if let Some(v) = map.get(part.as_ref()) {
                    current = v;
                } else {
                    return &Value::Null;
                }
            }
            Value::Array(arr) => {
                if let Ok(idx) = part.parse::<usize>() {
                    if let Some(v) = arr.get(idx) {
                        current = v;
                    } else {
                        return &Value::Null;
                    }
                } else {
                    return &Value::Null;
                }
            }
            _ => return &Value::Null,
        }
    }
    current
}

fn make_compiled_scope(binding: &Arc<str>, item: &Value) -> Value {
    let mut map = serde_json::Map::with_capacity(1);
    map.insert(binding.to_string(), item.clone());
    Value::Object(map)
}

// ── Comparison (borrowed — no clones) ───────────────────────────────────────

fn compare_values(left: &Value, op: &Op, right: &Value) -> bool {
    match op {
        Op::Eq => values_equal(left, right),
        Op::Neq => !values_equal(left, right),
        Op::Gt => numeric_cmp(left, right).is_some_and(|o| o == std::cmp::Ordering::Greater),
        Op::Gte => numeric_cmp(left, right).is_some_and(|o| o != std::cmp::Ordering::Less),
        Op::Lt => numeric_cmp(left, right).is_some_and(|o| o == std::cmp::Ordering::Less),
        Op::Lte => numeric_cmp(left, right).is_some_and(|o| o != std::cmp::Ordering::Greater),
        Op::Contains => string_op(left, right, |h, n| h.contains(n)),
        Op::StartsWith => string_op(left, right, |h, n| h.starts_with(n)),
        Op::EndsWith => string_op(left, right, |h, n| h.ends_with(n)),
        Op::Matches => false, // handled by RegexMatch variant at compile time
    }
}

fn values_equal(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(a), Value::Number(b)) => a.as_f64() == b.as_f64(),
        _ => a == b,
    }
}

fn numeric_cmp(a: &Value, b: &Value) -> Option<std::cmp::Ordering> {
    a.as_f64()?.partial_cmp(&b.as_f64()?)
}

fn string_op(left: &Value, right: &Value, f: fn(&str, &str) -> bool) -> bool {
    match (left.as_str(), right.as_str()) {
        (Some(l), Some(r)) => f(l, r),
        _ => false,
    }
}

fn compute_compiled_aggregate(
    agg: &Aggregate,
    items: &[Value],
    filter: &[CompiledCondition],
    root: &Value,
    _scope: &Value,
) -> Result<Value> {
    let filtered: Vec<&Value> = if filter.is_empty() {
        items.iter().collect()
    } else {
        items.iter().filter(|item| {
            let scoped = serde_json::json!({"item": item});
            eval_compiled_conditions(filter, root, &scoped).unwrap_or(false)
        }).collect()
    };
    match agg {
        Aggregate::Count => Ok(Value::Number(filtered.len().into())),
        Aggregate::Sum => {
            let s: f64 = filtered.iter().filter_map(|v| v.as_f64()).sum();
            Ok(serde_json::json!(s))
        }
        Aggregate::Min => {
            let m = filtered.iter().filter_map(|v| v.as_f64()).fold(f64::INFINITY, f64::min);
            if m == f64::INFINITY { Ok(Value::Null) } else { Ok(serde_json::json!(m)) }
        }
        Aggregate::Max => {
            let m = filtered.iter().filter_map(|v| v.as_f64()).fold(f64::NEG_INFINITY, f64::max);
            if m == f64::NEG_INFINITY { Ok(Value::Null) } else { Ok(serde_json::json!(m)) }
        }
    }
}

fn interpolate_compiled_msg(parts: &[MsgPart], root: &Value) -> String {
    let mut buf = String::with_capacity(64);
    for part in parts {
        match part {
            MsgPart::Literal(s) => buf.push_str(s),
            MsgPart::Field(path) => {
                let v = resolve_compiled(path, root, &Value::Null);
                match v {
                    Value::String(s) => buf.push_str(s),
                    Value::Null => buf.push_str("null"),
                    other => buf.push_str(&other.to_string()),
                }
            }
        }
    }
    buf
}

// ── Compiled PolicyStore ────────────────────────────────────────────────────

/// Thread-safe store of pre-compiled policies. Wrap in Arc for sharing across HTTP handlers.
pub struct CompiledStore {
    policies: HashMap<Arc<str>, CompiledPolicy>,
}

impl CompiledStore {
    pub fn new() -> Self {
        Self { policies: HashMap::new() }
    }

    pub fn add(&mut self, policy: Policy) -> Result<()> {
        let compiled = compile_policy(&policy)?;
        self.policies.insert(compiled.package.clone(), compiled);
        Ok(())
    }

    pub fn add_json(&mut self, json: Value) -> Result<()> {
        let policy: Policy = serde_json::from_value(json)?;
        self.add(policy)
    }

    pub fn get(&self, package: &str) -> Option<&CompiledPolicy> {
        self.policies.get(package)
    }

    pub fn evaluate(&self, package: &str, input: &Value) -> Result<super::eval::EvalResult> {
        let policy = self.policies.get(package)
            .ok_or_else(|| PirError::Parse(format!("no policy: {package}")))?;
        let wrapped;
        let root = if input.get("input").is_some() {
            input
        } else {
            wrapped = serde_json::json!({"input": input});
            &wrapped
        };
        eval_compiled(policy, root)
    }

    /// Parallel batch eval using rayon.
    pub fn evaluate_batch_par(&self, package: &str, inputs: &[Value]) -> Result<super::eval::BatchResult> {
        use rayon::prelude::*;
        let policy = self.policies.get(package)
            .ok_or_else(|| PirError::Parse(format!("no policy: {package}")))?;
        let results: Vec<super::eval::EvalResult> = inputs.par_iter().map(|input| {
            let wrapped;
            let root = if input.get("input").is_some() {
                input
            } else {
                wrapped = serde_json::json!({"input": input});
                &wrapped
            };
            eval_compiled(policy, root)
        }).collect::<Result<_>>()?;
        Ok(super::eval::summarize_batch(results))
    }

    pub fn packages(&self) -> Vec<&str> {
        self.policies.keys().map(|k| k.as_ref()).collect()
    }

    pub fn len(&self) -> usize {
        self.policies.len()
    }

    pub fn is_empty(&self) -> bool {
        self.policies.is_empty()
    }
}
