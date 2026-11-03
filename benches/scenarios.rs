//! Shared benchmark scenarios — used by both timing and memory benches.

use pir::compiled::{compile_policy, CompiledStore, CompiledPolicy};
use pir::Engine;
use serde_json::{json, Value};

pub struct Scenario {
    pub name: &'static str,
    pub compiled: CompiledPolicy,
    pub input: Value,
}

pub fn all_scenarios() -> Vec<Scenario> {
    let engine = Engine::new();
    vec![
        Scenario {
            name: "simple_2cond_allow",
            compiled: compile_policy(&engine.compile(json!({
                "package": "bench.simple",
                "default": false,
                "rules": [{
                    "when": [
                        {"kind": "compare", "field": "input.user.role", "op": "eq", "value": "admin"},
                        {"kind": "compare", "field": "input.user.active", "op": "eq", "value": true}
                    ]
                }]
            })).unwrap()).unwrap(),
            input: json!({"input": {"user": {"role": "admin", "active": true}}}),
        },
        Scenario {
            name: "5rules_worst_case",
            compiled: compile_policy(&engine.compile(json!({
                "package": "bench.multi",
                "default": false,
                "rules": [
                    {"when": [{"kind": "compare", "field": "input.role", "op": "eq", "value": "admin"}]},
                    {"when": [{"kind": "compare", "field": "input.role", "op": "eq", "value": "editor"}]},
                    {"when": [{"kind": "compare", "field": "input.role", "op": "eq", "value": "moderator"}]},
                    {"when": [{"kind": "compare", "field": "input.role", "op": "eq", "value": "author"}]},
                    {"when": [
                        {"kind": "compare", "field": "input.role", "op": "eq", "value": "viewer"},
                        {"kind": "compare", "field": "input.resource.public", "op": "eq", "value": true}
                    ]}
                ]
            })).unwrap()).unwrap(),
            input: json!({"input": {"role": "viewer", "resource": {"public": true}}}),
        },
        Scenario {
            name: "real_world_expense_allow",
            compiled: compile_policy(&engine.compile(json!({
                "package": "expense.approval",
                "default": false,
                "rules": [
                    {"when": [
                        {"kind": "compare", "field": "input.amount", "op": "lt", "value": 100},
                        {"kind": "compare", "field": "input.employee.active", "op": "eq", "value": true}
                    ], "value": "auto"},
                    {"when": [
                        {"kind": "compare", "field": "input.amount", "op": "gte", "value": 100},
                        {"kind": "compare", "field": "input.amount", "op": "lt", "value": 5000},
                        {"kind": "in", "field": "input.category", "values": ["travel", "equipment", "training"]},
                        {"kind": "compare", "field": "input.approver.level", "op": "gte", "value": 2}
                    ], "value": "manager"},
                    {"when": [
                        {"kind": "compare", "field": "input.amount", "op": "gte", "value": 5000},
                        {"kind": "compare", "field": "input.approver.level", "op": "gte", "value": 4},
                        {"kind": "all", "over": "input.receipts", "as": "r",
                         "where": [{"kind": "exists", "field": "r.url"}]}
                    ], "value": "director"}
                ],
                "deny": [
                    {"when": [{"kind": "compare", "field": "input.employee.active", "op": "eq", "value": false}], "msg": "inactive {input.employee.name}"},
                    {"when": [
                        {"kind": "compare", "field": "input.amount", "op": "gte", "value": 5000},
                        {"kind": "aggregate", "agg": "count", "over": "input.receipts", "compare": "lt", "value": 1}
                    ], "msg": "receipts required"}
                ]
            })).unwrap()).unwrap(),
            input: json!({"input": {
                "amount": 2500,
                "employee": {"active": true, "name": "Alice"},
                "category": "travel",
                "approver": {"level": 3},
                "receipts": [{"url": "r1"}, {"url": "r2"}]
            }}),
        },
        Scenario {
            name: "real_world_expense_deny",
            compiled: compile_policy(&engine.compile(json!({
                "package": "expense.deny",
                "default": false,
                "rules": [
                    {"when": [
                        {"kind": "compare", "field": "input.amount", "op": "lt", "value": 100},
                        {"kind": "compare", "field": "input.employee.active", "op": "eq", "value": true}
                    ], "value": "auto"}
                ],
                "deny": [
                    {"when": [{"kind": "compare", "field": "input.employee.active", "op": "eq", "value": false}], "msg": "inactive {input.employee.name}"}
                ]
            })).unwrap()).unwrap(),
            input: json!({"input": {
                "amount": 50,
                "employee": {"active": false, "name": "Bob"},
                "category": "supplies",
                "receipts": []
            }}),
        },
        Scenario {
            name: "regex_precompiled",
            compiled: compile_policy(&engine.compile(json!({
                "package": "bench.regex",
                "default": false,
                "rules": [{
                    "when": [{"kind": "compare", "field": "input.ip", "op": "matches", "value": "^10\\.0\\.\\d+\\.\\d+$"}]
                }]
            })).unwrap()).unwrap(),
            input: json!({"input": {"ip": "10.0.1.55"}}),
        },
        Scenario {
            name: "deny_hierarchy_3checks",
            compiled: compile_policy(&engine.compile(json!({
                "package": "bench.deny",
                "default": false,
                "rules": [
                    {"when": [{"kind": "compare", "field": "input.role", "op": "eq", "value": "admin"}]},
                    {"when": [{"kind": "compare", "field": "input.role", "op": "eq", "value": "editor"}]}
                ],
                "deny": [
                    {"when": [{"kind": "compare", "field": "input.suspended", "op": "eq", "value": true}], "msg": "suspended"},
                    {"when": [{"kind": "compare", "field": "input.ip_blocked", "op": "eq", "value": true}], "msg": "ip blocked"},
                    {"when": [{"kind": "compare", "field": "input.region", "op": "eq", "value": "restricted"}], "msg": "restricted"}
                ]
            })).unwrap()).unwrap(),
            input: json!({"input": {"role": "admin", "suspended": false, "ip_blocked": false, "region": "us"}}),
        },
    ]
}

pub fn batch_store() -> CompiledStore {
    let engine = Engine::new();
    let mut store = CompiledStore::new();
    store.add(engine.compile(json!({
        "package": "bench.batch",
        "default": false,
        "rules": [
            {"when": [
                {"kind": "in", "field": "input.user.role", "values": ["admin", "editor"]},
                {"kind": "compare", "field": "input.user.active", "op": "eq", "value": true}
            ]},
            {"when": [
                {"kind": "compare", "field": "input.user.role", "op": "eq", "value": "moderator"},
                {"kind": "compare", "field": "input.resource.method", "op": "eq", "value": "GET"}
            ]}
        ],
        "deny": [
            {"when": [{"kind": "compare", "field": "input.user.suspended", "op": "eq", "value": true}], "msg": "suspended"}
        ]
    })).unwrap()).unwrap();
    store
}

pub fn make_batch_inputs(n: usize) -> Vec<Value> {
    let roles = ["admin", "editor", "viewer", "moderator"];
    (0..n)
        .map(|i| json!({
            "user": {
                "role": roles[i % roles.len()],
                "active": i % 10 != 0,
                "suspended": i % 50 == 0,
            },
            "resource": {"method": "GET", "path": "/api/data"}
        }))
        .collect()
}
