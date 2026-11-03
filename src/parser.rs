use crate::ast::Policy;
use crate::error::{PirError, Result};
use serde_json::Value;

/// Parse a JSON value into a compiled Policy.
pub fn parse_policy(json: Value) -> Result<Policy> {
    serde_json::from_value(json).map_err(|e| PirError::Parse(e.to_string()))
}

/// Parse a JSON string into a compiled Policy.
pub fn parse_policy_str(s: &str) -> Result<Policy> {
    let v: Value = serde_json::from_str(s).map_err(|e| PirError::Parse(e.to_string()))?;
    parse_policy(v)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parse_simple_policy() {
        let j = json!({
            "package": "test.simple",
            "default": false,
            "rules": [
                {
                    "when": [
                        {"kind": "compare", "field": "input.role", "op": "eq", "value": "admin"}
                    ]
                }
            ]
        });
        let p = parse_policy(j).unwrap();
        assert_eq!(p.package, "test.simple");
        assert_eq!(p.default, json!(false));
        assert_eq!(p.rules.len(), 1);
    }

    #[test]
    fn parse_iteration_policy() {
        let j = json!({
            "package": "test.iter",
            "default": false,
            "rules": [
                {
                    "when": [
                        {
                            "kind": "any",
                            "over": "input.items",
                            "as": "item",
                            "where": [
                                {"kind": "compare", "field": "item.status", "op": "eq", "value": "active"}
                            ]
                        }
                    ]
                }
            ]
        });
        let p = parse_policy(j).unwrap();
        assert_eq!(p.rules[0].when.len(), 1);
    }

    #[test]
    fn parse_deny_hierarchy() {
        let j = json!({
            "package": "test.deny",
            "default": false,
            "rules": [
                {"when": [{"kind": "compare", "field": "input.role", "op": "eq", "value": "admin"}]}
            ],
            "deny": [
                {"when": [{"kind": "compare", "field": "input.suspended", "op": "eq", "value": true}], "msg": "account suspended"}
            ]
        });
        let p = parse_policy(j).unwrap();
        assert_eq!(p.deny.len(), 1);
        assert_eq!(p.deny[0].msg, "account suspended");
    }

    #[test]
    fn parse_with_schema() {
        let j = json!({
            "package": "test.schema",
            "default": false,
            "schema": {
                "input": {
                    "fields": [
                        {"name": "user", "type": "object", "required": true, "fields": [
                            {"name": "role", "type": "string", "required": true},
                            {"name": "age", "type": "int", "required": false}
                        ]},
                        {"name": "items", "type": "array", "items": "any"}
                    ]
                }
            },
            "rules": [
                {"when": [{"kind": "compare", "field": "input.user.role", "op": "eq", "value": "admin"}]}
            ]
        });
        let p = parse_policy(j).unwrap();
        assert!(p.schema.is_some());
    }

    #[test]
    fn parse_aggregate_condition() {
        let j = json!({
            "package": "test.agg",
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
                    "value": 3
                }]
            }]
        });
        let p = parse_policy(j).unwrap();
        assert_eq!(p.rules.len(), 1);
    }
}
