use pir::Engine;
use serde_json::json;
use std::time::Instant;

fn main() {
    let engine = Engine::new();

    // Compile a policy
    let policy = engine.compile(json!({
        "package": "auth.api_access",
        "default": false,
        "schema": {
            "input": {
                "fields": [
                    {"name": "user", "type": "object", "required": true, "fields": [
                        {"name": "role", "type": "string", "required": true},
                        {"name": "active", "type": "bool", "required": true},
                        {"name": "groups", "type": "array", "items": "string"}
                    ]},
                    {"name": "resource", "type": "object", "required": true, "fields": [
                        {"name": "path", "type": "string", "required": true},
                        {"name": "method", "type": "string", "required": true}
                    ]}
                ]
            }
        },
        "rules": [
            {
                "when": [
                    {"kind": "compare", "field": "input.user.role", "op": "eq", "value": "admin"},
                    {"kind": "compare", "field": "input.user.active", "op": "eq", "value": true}
                ]
            },
            {
                "when": [
                    {"kind": "in", "field": "input.user.role", "values": ["editor", "author"]},
                    {"kind": "compare", "field": "input.resource.method", "op": "eq", "value": "GET"}
                ]
            },
            {
                "when": [
                    {"kind": "any", "over": "input.user.groups", "as": "g",
                     "where": [{"kind": "compare", "field": "g", "op": "eq", "value": "superusers"}]}
                ]
            }
        ],
        "deny": [
            {
                "when": [{"kind": "compare", "field": "input.user.active", "op": "eq", "value": false}],
                "msg": "user {input.user.role} is deactivated"
            },
            {
                "when": [
                    {"kind": "compare", "field": "input.resource.path", "op": "starts_with", "value": "/admin"},
                    {"kind": "not", "condition": {"kind": "compare", "field": "input.user.role", "op": "eq", "value": "admin"}}
                ],
                "msg": "only admins can access /admin paths"
            }
        ]
    })).unwrap();

    // Test cases
    let cases = vec![
        ("admin active", json!({"user": {"role": "admin", "active": true, "groups": []}, "resource": {"path": "/api/data", "method": "POST"}})),
        ("editor GET", json!({"user": {"role": "editor", "active": true, "groups": []}, "resource": {"path": "/api/data", "method": "GET"}})),
        ("editor POST (deny)", json!({"user": {"role": "editor", "active": true, "groups": []}, "resource": {"path": "/api/data", "method": "POST"}})),
        ("superuser group", json!({"user": {"role": "viewer", "active": true, "groups": ["eng", "superusers"]}, "resource": {"path": "/api/data", "method": "DELETE"}})),
        ("inactive (deny override)", json!({"user": {"role": "admin", "active": false, "groups": []}, "resource": {"path": "/api/data", "method": "GET"}})),
        ("non-admin on /admin", json!({"user": {"role": "editor", "active": true, "groups": []}, "resource": {"path": "/admin/settings", "method": "GET"}})),
    ];

    // Validate schema
    if let Some(ref schema) = policy.schema {
        for (name, input) in &cases {
            match pir::validate_schema(schema, input) {
                Ok(()) => println!("  schema OK: {name}"),
                Err(e) => println!("  schema FAIL: {name}: {e}"),
            }
        }
        println!();
    }

    // Evaluate
    println!("PolicyIR evaluation results:");
    println!("{:-<70}", "");
    for (name, input) in &cases {
        let start = Instant::now();
        let result = engine.evaluate(&policy, input).unwrap();
        let elapsed = start.elapsed();

        println!(
            "  {name:30} → decision={:<8} denied={:<6} time={:>6.0}ns{}",
            format!("{}", result.decision),
            result.denied,
            elapsed.as_nanos(),
            if !result.violations.is_empty() {
                format!("  violations={:?}", result.violations)
            } else {
                String::new()
            }
        );
    }

    // Benchmark: 10K evaluations
    println!("\nBenchmark: 10,000 evaluations...");
    let input = &cases[0].1;
    let start = Instant::now();
    for _ in 0..10_000 {
        let _ = engine.evaluate(&policy, input);
    }
    let total = start.elapsed();
    println!(
        "  Total: {:?}, Per eval: {:?} ({:.0} evals/sec)",
        total,
        total / 10_000,
        10_000.0 / total.as_secs_f64()
    );
}
