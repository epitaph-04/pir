//! Static analysis for PolicyIR policies.
//!
//! Detects potential issues at compile time before any input is evaluated:
//! - Overlapping rules that could produce different values for the same input
//! - Subset rules where one rule's conditions are a subset of another's

use crate::ast::*;
use serde_json::Value;

/// A warning from static analysis (not necessarily a hard error).
#[derive(Debug, Clone)]
pub struct AnalysisWarning {
    pub severity: Severity,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Severity {
    Error,
    Warning,
}

impl std::fmt::Display for AnalysisWarning {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let tag = match self.severity {
            Severity::Error => "ERROR",
            Severity::Warning => "WARN",
        };
        write!(f, "[{}] {}", tag, self.message)
    }
}

/// Run all static analysis checks on a policy.
pub fn analyze_policy(policy: &Policy) -> Vec<AnalysisWarning> {
    let mut warnings = Vec::new();
    check_overlapping_rules(policy, &mut warnings);
    check_empty_rules(policy, &mut warnings);
    warnings
}

/// Detect rules that may overlap and produce different values.
///
/// Two rules overlap if one's conditions are a subset of the other's.
/// For example:
///   rule[0]: when [tier == "platinum", total > 500]  → value: 25
///   rule[1]: when [tier == "platinum"]                → value: 10
///
/// Rule 1's conditions are a subset of rule 0's, so any input matching
/// rule 0 also matches rule 1 → conflict if values differ.
fn check_overlapping_rules(policy: &Policy, warnings: &mut Vec<AnalysisWarning>) {
    let rules_with_values: Vec<(usize, &Rule)> = policy.rules.iter().enumerate()
        .filter(|(_, r)| r.value.is_some())
        .collect();

    // Only check rules that produce values (not boolean allow rules)
    for i in 0..rules_with_values.len() {
        for j in (i + 1)..rules_with_values.len() {
            let (idx_a, rule_a) = rules_with_values[i];
            let (idx_b, rule_b) = rules_with_values[j];

            let val_a = rule_a.value.as_ref().unwrap();
            let val_b = rule_b.value.as_ref().unwrap();

            // Skip if same value — no conflict possible
            if val_a == val_b {
                continue;
            }

            // Check if one rule's conditions are a subset of the other
            let a_subset_of_b = conditions_subset(&rule_a.when, &rule_b.when);
            let b_subset_of_a = conditions_subset(&rule_b.when, &rule_a.when);

            if a_subset_of_b || b_subset_of_a {
                let (broader, narrower) = if a_subset_of_b {
                    (idx_b, idx_a)
                } else {
                    (idx_a, idx_b)
                };
                warnings.push(AnalysisWarning {
                    severity: Severity::Error,
                    message: format!(
                        "rules[{}] (value={}) and rules[{}] (value={}) overlap: \
                         rules[{}] has fewer conditions, so any input matching rules[{}] \
                         also matches rules[{}], producing conflicting values",
                        idx_a, val_a, idx_b, val_b, broader, narrower, broader
                    ),
                });
            }
        }
    }

    // Also check boolean allow rules (no value field) — multiple matching is fine
    // since they all produce `true`. Only value-producing rules can conflict.
}

/// Check if conditions in `subset` are all present in `superset`.
/// This is a conservative check based on structural equality of conditions.
fn conditions_subset(superset: &[Condition], subset: &[Condition]) -> bool {
    if subset.is_empty() {
        return true; // empty conditions match everything
    }
    if subset.len() > superset.len() {
        return false; // can't be a subset if it has more conditions
    }

    // Every condition in subset must have a structural match in superset
    subset.iter().all(|sub_cond| {
        superset.iter().any(|sup_cond| conditions_equal(sub_cond, sup_cond))
    })
}

/// Structural equality of two conditions.
fn conditions_equal(a: &Condition, b: &Condition) -> bool {
    match (a, b) {
        (Condition::Compare { field: f1, op: o1, value: v1 },
         Condition::Compare { field: f2, op: o2, value: v2 }) => {
            f1 == f2 && o1 == o2 && values_equal(v1, v2)
        }
        (Condition::In { field: f1, values: v1 },
         Condition::In { field: f2, values: v2 }) => {
            f1 == f2 && v1.len() == v2.len() && v1.iter().zip(v2).all(|(a, b)| values_equal(a, b))
        }
        (Condition::NotIn { field: f1, values: v1 },
         Condition::NotIn { field: f2, values: v2 }) => {
            f1 == f2 && v1.len() == v2.len() && v1.iter().zip(v2).all(|(a, b)| values_equal(a, b))
        }
        (Condition::Exists { field: f1 }, Condition::Exists { field: f2 }) => f1 == f2,
        (Condition::FieldCompare { left: l1, op: o1, right: r1 },
         Condition::FieldCompare { left: l2, op: o2, right: r2 }) => {
            l1 == l2 && o1 == o2 && r1 == r2
        }
        (Condition::Not { condition: c1 }, Condition::Not { condition: c2 }) => {
            conditions_equal(c1, c2)
        }
        // For complex conditions (any/all/aggregate/nested), only match if fully identical
        // This is conservative — some overlaps may not be detected
        _ => false,
    }
}

fn values_equal(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(a), Value::Number(b)) => a.as_f64() == b.as_f64(),
        _ => a == b,
    }
}

/// Check for rules with empty `when` conditions (always match).
fn check_empty_rules(policy: &Policy, warnings: &mut Vec<AnalysisWarning>) {
    for (i, rule) in policy.rules.iter().enumerate() {
        if rule.when.is_empty() {
            if rule.value.is_some() {
                warnings.push(AnalysisWarning {
                    severity: Severity::Warning,
                    message: format!(
                        "rules[{}] has no conditions — it always matches. \
                         Consider using 'default' instead",
                        i
                    ),
                });
            }
        }
    }
}
