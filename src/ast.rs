use serde::{Deserialize, Serialize};
use serde_json::Value;

// ── Policy ──────────────────────────────────────────────────────────────────

/// A compiled PolicyIR policy.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Policy {
    /// Package name (e.g. "auth.login").
    pub package: String,

    /// Default decision when no rule matches.
    pub default: Value,

    /// Schema for input validation (optional).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub schema: Option<Schema>,

    /// Decision rules — evaluated top-to-bottom. 
    /// Multiple rules for the same output are OR'd.
    pub rules: Vec<Rule>,

    /// Deny rules — if ANY deny rule matches, the decision is overridden.
    /// Implements "deny overrides allow" hierarchy.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub deny: Vec<DenyRule>,
}

// ── Rules ───────────────────────────────────────────────────────────────────

/// A single allow/decision rule.
/// All conditions in `when` are AND'd. The rule matches if all pass.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Rule {
    /// Conditions that must ALL be true for this rule to match.
    pub when: Vec<Condition>,

    /// Optional output value override (default: `true`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value: Option<Value>,
}

/// A deny rule that overrides allow decisions.
/// Matches produce a violation message.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DenyRule {
    /// Conditions that must ALL be true.
    pub when: Vec<Condition>,

    /// Violation message (supports {field} interpolation).
    pub msg: String,
}

// ── Conditions ──────────────────────────────────────────────────────────────

/// A single condition in a rule.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Condition {
    /// Compare a field to a literal value.
    /// `{"kind": "compare", "field": "input.user.role", "op": "eq", "value": "admin"}`
    Compare {
        field: String,
        op: Op,
        value: Value,
    },

    /// Check field membership in a set of values.
    /// `{"kind": "in", "field": "input.user.role", "values": ["admin", "editor"]}`
    In {
        field: String,
        values: Vec<Value>,
    },

    /// Check field is NOT in a set.
    NotIn {
        field: String,
        values: Vec<Value>,
    },

    /// Negate a sub-condition.
    /// `{"kind": "not", "condition": {...}}`
    Not {
        condition: Box<Condition>,
    },

    /// ANY element in an array satisfies the sub-conditions (existential / `some`).
    /// `{"kind": "any", "over": "input.items", "as": "item", "where": [...]}`
    Any {
        over: String,
        #[serde(rename = "as")]
        binding: String,
        #[serde(rename = "where")]
        conditions: Vec<Condition>,
    },

    /// ALL elements in an array satisfy the sub-conditions (universal / `every`).
    All {
        over: String,
        #[serde(rename = "as")]
        binding: String,
        #[serde(rename = "where")]
        conditions: Vec<Condition>,
    },

    /// Aggregate over an array and compare the result.
    /// `{"kind": "aggregate", "op": "count", "over": "input.items", "filter": [...], "compare": "gte", "value": 3}`
    Aggregate {
        agg: Aggregate,
        over: String,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        filter: Vec<Condition>,
        compare: Op,
        value: Value,
    },

    /// Scope into a nested object and evaluate conditions on it.
    /// `{"kind": "nested", "field": "input.user.profile", "conditions": [...]}`
    Nested {
        field: String,
        conditions: Vec<Condition>,
    },

    /// Compare two fields against each other.
    /// `{"kind": "field_compare", "left": "input.a", "op": "eq", "right": "input.b"}`
    FieldCompare {
        left: String,
        op: Op,
        right: String,
    },

    /// Check that a field exists (is not null/absent).
    Exists {
        field: String,
    },
}

// ── Operators ───────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Op {
    Eq,
    Neq,
    Gt,
    Gte,
    Lt,
    Lte,
    Contains,
    StartsWith,
    EndsWith,
    Matches,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Aggregate {
    Count,
    Sum,
    Min,
    Max,
}

// ── Schema ──────────────────────────────────────────────────────────────────

/// Input schema definition for validation.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Schema {
    pub input: SchemaObject,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SchemaObject {
    pub fields: Vec<SchemaField>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SchemaField {
    pub name: String,
    #[serde(rename = "type")]
    pub typ: SchemaType,
    #[serde(default)]
    pub required: bool,
    /// Nested object fields (for Object type).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fields: Option<Vec<SchemaField>>,
    /// Array element type (for Array type).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub items: Option<Box<SchemaType>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SchemaType {
    Bool,
    Int,
    Float,
    String,
    Array,
    Object,
    Any,
}
