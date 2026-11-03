use pir::Engine;
use serde_json::json;

fn main() {
    let engine = Engine::new();

    let policy = engine.compile(json!({
        "package": "order.validation",
        "default": "rejected",
        "schema": {
            "input": {
                "fields": [
                    {"name": "customer", "type": "object", "required": true, "fields": [
                        {"name": "id", "type": "string", "required": true},
                        {"name": "tier", "type": "string", "required": true},
                        {"name": "credit_limit", "type": "float", "required": true}
                    ]},
                    {"name": "order", "type": "object", "required": true, "fields": [
                        {"name": "total", "type": "float", "required": true},
                        {"name": "items", "type": "array", "required": true}
                    ]}
                ]
            }
        },
        "rules": [
            {
                "when": [
                    {"kind": "in", "field": "input.customer.tier", "values": ["gold", "platinum"]},
                    {"kind": "field_compare", "left": "input.order.total", "op": "lte", "right": "input.customer.credit_limit"},
                    {"kind": "all", "over": "input.order.items", "as": "item",
                     "where": [
                        {"kind": "compare", "field": "item.quantity", "op": "gt", "value": 0},
                        {"kind": "compare", "field": "item.price", "op": "gt", "value": 0}
                     ]}
                ],
                "value": "approved"
            },
            {
                "when": [
                    {"kind": "compare", "field": "input.customer.tier", "op": "eq", "value": "standard"},
                    {"kind": "compare", "field": "input.order.total", "op": "lte", "value": 500}
                ],
                "value": "approved_with_limit"
            }
        ],
        "deny": [
            {
                "when": [
                    {"kind": "aggregate", "agg": "count", "over": "input.order.items",
                     "filter": [{"kind": "compare", "field": "item.quantity", "op": "lte", "value": 0}],
                     "compare": "gt", "value": 0}
                ],
                "msg": "order contains items with zero or negative quantity"
            }
        ]
    })).unwrap();

    println!("=== Schema Validation Demo ===\n");

    // Valid input
    let valid = json!({
        "customer": {"id": "C001", "tier": "gold", "credit_limit": 10000.0},
        "order": {"total": 500.0, "items": [
            {"name": "Widget", "quantity": 2, "price": 250.0}
        ]}
    });

    if let Some(ref schema) = policy.schema {
        match pir::validate_schema(schema, &valid) {
            Ok(()) => println!("✓ Valid input passes schema"),
            Err(e) => println!("✗ {e}"),
        }
    }

    let result = engine.evaluate(&policy, &valid).unwrap();
    println!("  Decision: {}", result.decision);

    // Invalid: wrong types
    println!();
    let invalid = json!({
        "customer": {"id": 123, "tier": "gold", "credit_limit": "not_a_number"},
        "order": {"total": 500.0, "items": []}
    });

    if let Some(ref schema) = policy.schema {
        match pir::validate_schema(schema, &invalid) {
            Ok(()) => println!("✓ passes (unexpected)"),
            Err(e) => println!("✗ Schema violations: {e}"),
        }
    }

    // Missing required field
    println!();
    let missing = json!({
        "customer": {"id": "C001", "tier": "gold"},
        "order": {"total": 500.0, "items": []}
    });

    if let Some(ref schema) = policy.schema {
        match pir::validate_schema(schema, &missing) {
            Ok(()) => println!("✓ passes (unexpected)"),
            Err(e) => println!("✗ Schema violations: {e}"),
        }
    }
}
