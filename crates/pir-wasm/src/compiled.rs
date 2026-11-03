// WASM-compatible compiled evaluator.
// This is a copy of pir/src/compiled.rs with rayon-dependent methods removed.

use crate::ast::*;
use crate::error::{PirError, Result};
use regex::Regex;
use serde_json::Value;
use smallvec::SmallVec;
use std::collections::HashMap;
use std::sync::Arc;

pub type FieldPath = SmallVec<[Arc<str>; 6]>;

fn split_path(path: &str) -> FieldPath {
    path.split('.').map(|s| Arc::from(s)).collect()
}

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
    pub msg_parts: Vec<MsgPart>,
}

#[derive(Debug, Clone)]
pub enum MsgPart {
    Literal(Arc<str>),
    Field(FieldPath),
}

#[derive(Debug, Clone)]
pub enum CompiledCondition {
    Compare { field: FieldPath, op: Op, value: Value },
    In { field: FieldPath, values: Vec<Value> },
    NotIn { field: FieldPath, values: Vec<Value> },
    Not { condition: Box<CompiledCondition> },
    Any { over: FieldPath, binding: Arc<str>, conditions: Vec<CompiledCondition> },
    All { over: FieldPath, binding: Arc<str>, conditions: Vec<CompiledCondition> },
    Aggregate { agg: Aggregate, over: FieldPath, filter: Vec<CompiledCondition>, compare: Op, value: Value },
    Nested { field: FieldPath, conditions: Vec<CompiledCondition> },
    FieldCompare { left: FieldPath, op: Op, right: FieldPath },
    Exists { field: FieldPath },
    RegexMatch { field: FieldPath, regex: Arc<Regex> },
}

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
            if *op == Op::Matches {
                if let Some(pattern) = value.as_str() {
                    let re = Regex::new(pattern).map_err(|e| PirError::InvalidRegex(e.to_string()))?;
                    return Ok(CompiledCondition::RegexMatch { field: split_path(field), regex: Arc::new(re) });
                }
            }
            Ok(CompiledCondition::Compare { field: split_path(field), op: *op, value: value.clone() })
        }
        Condition::In { field, values } => Ok(CompiledCondition::In { field: split_path(field), values: values.clone() }),
        Condition::NotIn { field, values } => Ok(CompiledCondition::NotIn { field: split_path(field), values: values.clone() }),
        Condition::Not { condition } => Ok(CompiledCondition::Not { condition: Box::new(compile_condition(condition)?) }),
        Condition::Any { over, binding, conditions } => Ok(CompiledCondition::Any {
            over: split_path(over), binding: Arc::from(binding.as_str()),
            conditions: conditions.iter().map(compile_condition).collect::<Result<_>>()?,
        }),
        Condition::All { over, binding, conditions } => Ok(CompiledCondition::All {
            over: split_path(over), binding: Arc::from(binding.as_str()),
            conditions: conditions.iter().map(compile_condition).collect::<Result<_>>()?,
        }),
        Condition::Aggregate { agg, over, filter, compare, value } => Ok(CompiledCondition::Aggregate {
            agg: *agg, over: split_path(over),
            filter: filter.iter().map(compile_condition).collect::<Result<_>>()?,
            compare: *compare, value: value.clone(),
        }),
        Condition::Nested { field, conditions } => Ok(CompiledCondition::Nested {
            field: split_path(field),
            conditions: conditions.iter().map(compile_condition).collect::<Result<_>>()?,
        }),
        Condition::FieldCompare { left, op, right } => Ok(CompiledCondition::FieldCompare {
            left: split_path(left), op: *op, right: split_path(right),
        }),
        Condition::Exists { field } => Ok(CompiledCondition::Exists { field: split_path(field) }),
    }
}

fn parse_msg_template(template: &str) -> Vec<MsgPart> {
    let mut parts = Vec::new();
    let mut rest = template;
    while let Some(open) = rest.find('{') {
        if open > 0 { parts.push(MsgPart::Literal(Arc::from(&rest[..open]))); }
        if let Some(close) = rest[open..].find('}') {
            parts.push(MsgPart::Field(split_path(&rest[open + 1..open + close])));
            rest = &rest[open + close + 1..];
        } else {
            parts.push(MsgPart::Literal(Arc::from(rest)));
            return parts;
        }
    }
    if !rest.is_empty() { parts.push(MsgPart::Literal(Arc::from(rest))); }
    parts
}

pub fn eval_compiled(policy: &CompiledPolicy, root: &Value) -> Result<super::eval::EvalResult> {
    let mut matched_values: Vec<Value> = Vec::new();
    let mut matched_indices: Vec<usize> = Vec::new();

    for (i, rule) in policy.rules.iter().enumerate() {
        if eval_compiled_conditions(&rule.when, root, &Value::Null)? {
            matched_values.push(rule.value.clone().unwrap_or(Value::Bool(true)));
            matched_indices.push(i);
        }
    }

    let mut decision = if matched_values.is_empty() {
        policy.default.clone()
    } else if matched_values.len() == 1 {
        matched_values.into_iter().next().unwrap()
    } else {
        let first = &matched_values[0];
        if matched_values.iter().any(|v| v != first) {
            let details: Vec<String> = matched_indices.iter().zip(matched_values.iter())
                .map(|(idx, val)| format!("rule[{}]={}", idx, val)).collect();
            return Err(PirError::RuleConflict(format!(
                "package '{}': rules produce different values: {}", policy.package, details.join(", ")
            )));
        }
        matched_values.into_iter().next().unwrap()
    };

    let mut violations = Vec::new();
    for deny in &policy.deny {
        if eval_compiled_conditions(&deny.when, root, &Value::Null)? {
            violations.push(interpolate_msg(&deny.msg_parts, root));
        }
    }

    let denied = !violations.is_empty();
    if denied { decision = Value::Bool(false); }

    Ok(super::eval::EvalResult { decision, violations, denied })
}

fn eval_compiled_conditions(conds: &[CompiledCondition], root: &Value, scope: &Value) -> Result<bool> {
    for cond in conds {
        if !eval_compiled_condition(cond, root, scope)? { return Ok(false); }
    }
    Ok(true)
}

fn eval_compiled_condition(cond: &CompiledCondition, root: &Value, scope: &Value) -> Result<bool> {
    match cond {
        CompiledCondition::Compare { field, op, value } => Ok(compare_values(resolve(field, root, scope), op, value)),
        CompiledCondition::In { field, values } => { let fv = resolve(field, root, scope); Ok(values.iter().any(|v| vals_eq(fv, v))) }
        CompiledCondition::NotIn { field, values } => { let fv = resolve(field, root, scope); Ok(!values.iter().any(|v| vals_eq(fv, v))) }
        CompiledCondition::Not { condition } => Ok(!eval_compiled_condition(condition, root, scope)?),
        CompiledCondition::RegexMatch { field, regex } => Ok(resolve(field, root, scope).as_str().is_some_and(|s| regex.is_match(s))),
        CompiledCondition::Any { over, binding, conditions } => {
            let items = resolve(over, root, scope).as_array().ok_or_else(|| PirError::NotAnArray(format!("{:?}", over)))?;
            for item in items {
                let sc = make_scope(binding, item);
                if eval_compiled_conditions(conditions, root, &sc)? { return Ok(true); }
            }
            Ok(false)
        }
        CompiledCondition::All { over, binding, conditions } => {
            let items = resolve(over, root, scope).as_array().ok_or_else(|| PirError::NotAnArray(format!("{:?}", over)))?;
            if items.is_empty() { return Ok(true); }
            for item in items {
                let sc = make_scope(binding, item);
                if !eval_compiled_conditions(conditions, root, &sc)? { return Ok(false); }
            }
            Ok(true)
        }
        CompiledCondition::Aggregate { agg, over, filter, compare, value } => {
            let items = resolve(over, root, scope).as_array().ok_or_else(|| PirError::NotAnArray(format!("{:?}", over)))?;
            let result = compute_agg(agg, items, filter, root, scope)?;
            Ok(compare_values(&result, compare, value))
        }
        CompiledCondition::Nested { field, conditions } => {
            let obj = resolve(field, root, scope);
            if obj.is_null() { return Ok(false); }
            eval_compiled_conditions(conditions, root, obj)
        }
        CompiledCondition::FieldCompare { left, op, right } => Ok(compare_values(resolve(left, root, scope), op, resolve(right, root, scope))),
        CompiledCondition::Exists { field } => Ok(!resolve(field, root, scope).is_null()),
    }
}

fn resolve<'a>(path: &FieldPath, root: &'a Value, scope: &'a Value) -> &'a Value {
    if path.first().map(|s| s.as_ref()) == Some("input") { return walk(root, path); }
    if !scope.is_null() {
        let from_scope = walk(scope, path);
        if !from_scope.is_null() { return from_scope; }
        if path.len() >= 2 {
            let inner = walk(scope, &path[1..]);
            if !inner.is_null() { return inner; }
        }
    }
    walk(root, path)
}

fn walk<'a>(value: &'a Value, parts: &[Arc<str>]) -> &'a Value {
    let mut cur = value;
    for p in parts {
        match cur {
            Value::Object(m) => { cur = m.get(p.as_ref()).unwrap_or(&Value::Null); }
            Value::Array(a) => { cur = p.parse::<usize>().ok().and_then(|i| a.get(i)).unwrap_or(&Value::Null); }
            _ => return &Value::Null,
        }
    }
    cur
}

fn make_scope(binding: &Arc<str>, item: &Value) -> Value {
    let mut m = serde_json::Map::with_capacity(1);
    m.insert(binding.to_string(), item.clone());
    Value::Object(m)
}

fn compare_values(left: &Value, op: &Op, right: &Value) -> bool {
    match op {
        Op::Eq => vals_eq(left, right),
        Op::Neq => !vals_eq(left, right),
        Op::Gt => num_cmp(left, right).is_some_and(|o| o == std::cmp::Ordering::Greater),
        Op::Gte => num_cmp(left, right).is_some_and(|o| o != std::cmp::Ordering::Less),
        Op::Lt => num_cmp(left, right).is_some_and(|o| o == std::cmp::Ordering::Less),
        Op::Lte => num_cmp(left, right).is_some_and(|o| o != std::cmp::Ordering::Greater),
        Op::Contains => str_op(left, right, |h, n| h.contains(n)),
        Op::StartsWith => str_op(left, right, |h, n| h.starts_with(n)),
        Op::EndsWith => str_op(left, right, |h, n| h.ends_with(n)),
        Op::Matches => false,
    }
}

fn vals_eq(a: &Value, b: &Value) -> bool {
    match (a, b) { (Value::Number(a), Value::Number(b)) => a.as_f64() == b.as_f64(), _ => a == b }
}

fn num_cmp(a: &Value, b: &Value) -> Option<std::cmp::Ordering> { a.as_f64()?.partial_cmp(&b.as_f64()?) }

fn str_op(l: &Value, r: &Value, f: fn(&str, &str) -> bool) -> bool {
    match (l.as_str(), r.as_str()) { (Some(l), Some(r)) => f(l, r), _ => false }
}

fn compute_agg(agg: &Aggregate, items: &[Value], filter: &[CompiledCondition], root: &Value, _scope: &Value) -> Result<Value> {
    let filtered: Vec<&Value> = if filter.is_empty() {
        items.iter().collect()
    } else {
        items.iter().filter(|item| {
            let sc = serde_json::json!({"item": item});
            eval_compiled_conditions(filter, root, &sc).unwrap_or(false)
        }).collect()
    };
    match agg {
        Aggregate::Count => Ok(Value::Number(filtered.len().into())),
        Aggregate::Sum => { let s: f64 = filtered.iter().filter_map(|v| v.as_f64()).sum(); Ok(serde_json::json!(s)) }
        Aggregate::Min => { let m = filtered.iter().filter_map(|v| v.as_f64()).fold(f64::INFINITY, f64::min); Ok(if m == f64::INFINITY { Value::Null } else { serde_json::json!(m) }) }
        Aggregate::Max => { let m = filtered.iter().filter_map(|v| v.as_f64()).fold(f64::NEG_INFINITY, f64::max); Ok(if m == f64::NEG_INFINITY { Value::Null } else { serde_json::json!(m) }) }
    }
}

fn interpolate_msg(parts: &[MsgPart], root: &Value) -> String {
    let mut buf = String::with_capacity(64);
    for p in parts {
        match p {
            MsgPart::Literal(s) => buf.push_str(s),
            MsgPart::Field(path) => match resolve(path, root, &Value::Null) {
                Value::String(s) => buf.push_str(s),
                Value::Null => buf.push_str("null"),
                other => buf.push_str(&other.to_string()),
            },
        }
    }
    buf
}
