use pir::Engine;
use serde_json::json;
use std::time::Instant;

fn main() {
    let engine = Engine::new();

    let policy = engine.compile(json!({
        "package": "auth.api",
        "default": false,
        "rules": [
            {
                "when": [
                    {"kind": "in", "field": "input.user.role", "values": ["admin", "sre", "devops"]},
                    {"kind": "compare", "field": "input.user.active", "op": "eq", "value": true}
                ]
            },
            {
                "when": [
                    {"kind": "compare", "field": "input.user.role", "op": "eq", "value": "developer"},
                    {"kind": "compare", "field": "input.resource.method", "op": "eq", "value": "GET"},
                    {"kind": "compare", "field": "input.resource.public", "op": "eq", "value": true}
                ]
            }
        ],
        "deny": [
            {
                "when": [{"kind": "compare", "field": "input.user.suspended", "op": "eq", "value": true}],
                "msg": "user {input.user.name} is suspended"
            },
            {
                "when": [
                    {"kind": "compare", "field": "input.resource.path", "op": "starts_with", "value": "/admin"},
                    {"kind": "not", "condition": {"kind": "compare", "field": "input.user.role", "op": "eq", "value": "admin"}}
                ],
                "msg": "non-admin accessing /admin"
            }
        ]
    })).unwrap();

    let roles = ["admin", "developer", "viewer", "sre", "devops", "analyst"];
    let methods = ["GET", "POST", "PUT", "DELETE"];
    let paths = ["/api/data", "/api/users", "/admin/settings", "/public/health"];

    for &count in &[1_000, 10_000, 100_000] {
        // Generate inputs
        let inputs: Vec<serde_json::Value> = (0..count)
            .map(|i| {
                json!({
                    "user": {
                        "name": format!("user_{i}"),
                        "role": roles[i % roles.len()],
                        "active": i % 20 != 0,       // 5% inactive
                        "suspended": i % 100 == 0,    // 1% suspended
                    },
                    "resource": {
                        "method": methods[i % methods.len()],
                        "path": paths[i % paths.len()],
                        "public": i % 3 == 0,
                    }
                })
            })
            .collect();

        // Sequential
        let start = Instant::now();
        let seq = engine.evaluate_batch(&policy, &inputs).unwrap();
        let seq_time = start.elapsed();

        // Parallel
        let start = Instant::now();
        let par = engine.evaluate_batch_par(&policy, &inputs).unwrap();
        let par_time = start.elapsed();

        let speedup = seq_time.as_secs_f64() / par_time.as_secs_f64();

        println!("━━━ {count:>7} inputs ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━");
        println!("  Sequential: {:>10.2?}  ({:.0} ns/eval, {:.0} evals/s)",
            seq_time,
            seq_time.as_nanos() as f64 / count as f64,
            count as f64 / seq_time.as_secs_f64()
        );
        println!("  Parallel:   {:>10.2?}  ({:.0} ns/eval, {:.0} evals/s)",
            par_time,
            par_time.as_nanos() as f64 / count as f64,
            count as f64 / par_time.as_secs_f64()
        );
        println!("  Speedup:    {speedup:.1}x");
        println!("  Results:    allowed={}, denied={}, defaulted={}, violations={}",
            par.allowed, par.denied, par.defaulted, par.total_violations);
        // Verify sequential and parallel agree
        assert_eq!(seq.allowed, par.allowed);
        assert_eq!(seq.denied, par.denied);
        assert_eq!(seq.defaulted, par.defaulted);
        println!();
    }
}
