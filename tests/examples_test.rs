use pir::Engine;
use serde_json::json;

fn e() -> Engine {
    Engine::new()
}

#[test]
fn ex01_simple_allow_deny() {
    let eng = e();
    let p = eng.compile(json!({
        "package": "auth.access",
        "default": false,
        "rules": [{
            "when": [
                {"kind": "compare", "field": "input.user.role", "op": "eq", "value": "admin"},
                {"kind": "compare", "field": "input.user.active", "op": "eq", "value": true}
            ]
        }]
    })).unwrap();

    assert_eq!(eng.evaluate(&p, &json!({"user": {"role": "admin", "active": true}})).unwrap().decision, json!(true));
    assert_eq!(eng.evaluate(&p, &json!({"user": {"role": "admin", "active": false}})).unwrap().decision, json!(false));
    assert_eq!(eng.evaluate(&p, &json!({"user": {"role": "viewer", "active": true}})).unwrap().decision, json!(false));
}

#[test]
fn ex02_multiple_roles() {
    let eng = e();
    let p = eng.compile(json!({
        "package": "auth.multi_role",
        "default": false,
        "rules": [{"when": [{"kind": "in", "field": "input.user.role", "values": ["admin", "editor", "moderator"]}]}]
    })).unwrap();

    assert_eq!(eng.evaluate(&p, &json!({"user": {"role": "editor"}})).unwrap().decision, json!(true));
    assert_eq!(eng.evaluate(&p, &json!({"user": {"role": "viewer"}})).unwrap().decision, json!(false));
}

#[test]
fn ex03_range_check() {
    let eng = e();
    let p = eng.compile(json!({
        "package": "loan.approval",
        "default": false,
        "rules": [{"when": [
            {"kind": "compare", "field": "input.applicant.credit_score", "op": "gte", "value": 650},
            {"kind": "compare", "field": "input.applicant.credit_score", "op": "lte", "value": 850},
            {"kind": "compare", "field": "input.applicant.dti_pct", "op": "lt", "value": 43}
        ]}]
    })).unwrap();

    assert_eq!(eng.evaluate(&p, &json!({"applicant": {"credit_score": 720, "dti_pct": 35}})).unwrap().decision, json!(true));
    assert_eq!(eng.evaluate(&p, &json!({"applicant": {"credit_score": 600, "dti_pct": 35}})).unwrap().decision, json!(false));
    assert_eq!(eng.evaluate(&p, &json!({"applicant": {"credit_score": 720, "dti_pct": 50}})).unwrap().decision, json!(false));
}

#[test]
fn ex04_classification() {
    let eng = e();
    let p = eng.compile(json!({
        "package": "risk.classification",
        "default": "low",
        "rules": [
            {"when": [{"kind": "compare", "field": "input.severity", "op": "gte", "value": 9}], "value": "critical"},
            {"when": [
                {"kind": "compare", "field": "input.severity", "op": "gte", "value": 7},
                {"kind": "compare", "field": "input.severity", "op": "lt", "value": 9}
            ], "value": "high"},
            {"when": [
                {"kind": "compare", "field": "input.severity", "op": "gte", "value": 4},
                {"kind": "compare", "field": "input.severity", "op": "lt", "value": 7}
            ], "value": "medium"}
        ]
    })).unwrap();

    assert_eq!(eng.evaluate(&p, &json!({"severity": 10})).unwrap().decision, json!("critical"));
    assert_eq!(eng.evaluate(&p, &json!({"severity": 7})).unwrap().decision, json!("high"));
    assert_eq!(eng.evaluate(&p, &json!({"severity": 5})).unwrap().decision, json!("medium"));
    assert_eq!(eng.evaluate(&p, &json!({"severity": 2})).unwrap().decision, json!("low"));
}

#[test]
fn ex05_deny_overrides() {
    let eng = e();
    let p = eng.compile(json!({
        "package": "auth.hierarchical",
        "default": false,
        "rules": [{"when": [{"kind": "compare", "field": "input.user.role", "op": "eq", "value": "admin"}]}],
        "deny": [
            {"when": [{"kind": "compare", "field": "input.user.suspended", "op": "eq", "value": true}], "msg": "account {input.user.name} is suspended"},
            {"when": [{"kind": "in", "field": "input.source_ip", "values": ["10.0.0.99", "192.168.1.50"]}], "msg": "IP {input.source_ip} is blocklisted"}
        ]
    })).unwrap();

    let r = eng.evaluate(&p, &json!({"user": {"role": "admin", "name": "Alice", "suspended": false}, "source_ip": "10.0.1.1"})).unwrap();
    assert_eq!(r.decision, json!(true));
    assert!(r.violations.is_empty());

    let r = eng.evaluate(&p, &json!({"user": {"role": "admin", "name": "Bob", "suspended": true}, "source_ip": "10.0.1.1"})).unwrap();
    assert_eq!(r.decision, json!(false));
    assert_eq!(r.violations, vec!["account Bob is suspended"]);

    let r = eng.evaluate(&p, &json!({"user": {"role": "admin", "name": "Eve", "suspended": false}, "source_ip": "10.0.0.99"})).unwrap();
    assert_eq!(r.decision, json!(false));
    assert_eq!(r.violations, vec!["IP 10.0.0.99 is blocklisted"]);
}

#[test]
fn ex06_any_existential() {
    let eng = e();
    let p = eng.compile(json!({
        "package": "deploy.access",
        "default": false,
        "rules": [{"when": [{"kind": "any", "over": "input.user.groups", "as": "group",
            "where": [{"kind": "compare", "field": "group.permission", "op": "eq", "value": "deploy"}]}
        ]}]
    })).unwrap();

    assert_eq!(eng.evaluate(&p, &json!({"user": {"groups": [{"name": "eng", "permission": "read"}, {"name": "sre", "permission": "deploy"}]}})).unwrap().decision, json!(true));
    assert_eq!(eng.evaluate(&p, &json!({"user": {"groups": [{"name": "eng", "permission": "read"}, {"name": "qa", "permission": "read"}]}})).unwrap().decision, json!(false));
}

#[test]
fn ex07_all_universal() {
    let eng = e();
    let p = eng.compile(json!({
        "package": "customs.clearance",
        "default": false,
        "rules": [{"when": [{"kind": "all", "over": "input.manifest.items", "as": "item",
            "where": [{"kind": "compare", "field": "item.customs_inspected", "op": "eq", "value": true}]}
        ]}]
    })).unwrap();

    assert_eq!(eng.evaluate(&p, &json!({"manifest": {"items": [{"name": "A", "customs_inspected": true}, {"name": "B", "customs_inspected": true}]}})).unwrap().decision, json!(true));
    assert_eq!(eng.evaluate(&p, &json!({"manifest": {"items": [{"name": "A", "customs_inspected": true}, {"name": "B", "customs_inspected": false}]}})).unwrap().decision, json!(false));
    assert_eq!(eng.evaluate(&p, &json!({"manifest": {"items": []}})).unwrap().decision, json!(true));
}

#[test]
fn ex08_counting() {
    let eng = e();
    let p = eng.compile(json!({
        "package": "team.roster_approval",
        "default": false,
        "rules": [{"when": [
            {"kind": "aggregate", "agg": "count", "over": "input.team.members",
             "filter": [{"kind": "compare", "field": "item.level", "op": "eq", "value": "senior"}],
             "compare": "gte", "value": 3},
            {"kind": "aggregate", "agg": "count", "over": "input.team.members", "compare": "lte", "value": 12}
        ]}]
    })).unwrap();

    let members: Vec<serde_json::Value> = (0..10).map(|i| json!({"name": format!("m{i}"), "level": if i < 4 { "senior" } else { "junior" }})).collect();
    assert_eq!(eng.evaluate(&p, &json!({"team": {"members": members}})).unwrap().decision, json!(true));

    let few_seniors: Vec<serde_json::Value> = (0..5).map(|i| json!({"name": format!("m{i}"), "level": if i < 2 { "senior" } else { "junior" }})).collect();
    assert_eq!(eng.evaluate(&p, &json!({"team": {"members": few_seniors}})).unwrap().decision, json!(false));
}

#[test]
fn ex09_negation() {
    let eng = e();
    let p = eng.compile(json!({
        "package": "resource.access",
        "default": false,
        "rules": [{"when": [
            {"kind": "exists", "field": "input.resource.id"},
            {"kind": "not", "condition": {"kind": "compare", "field": "input.resource.deleted", "op": "eq", "value": true}}
        ]}]
    })).unwrap();

    assert_eq!(eng.evaluate(&p, &json!({"resource": {"id": "r1", "deleted": false}})).unwrap().decision, json!(true));
    assert_eq!(eng.evaluate(&p, &json!({"resource": {"id": "r1", "deleted": true}})).unwrap().decision, json!(false));
}

#[test]
fn ex10_string_matching() {
    let eng = e();
    let p = eng.compile(json!({
        "package": "webhook.validation",
        "default": false,
        "rules": [{"when": [
            {"kind": "compare", "field": "input.callback_url", "op": "starts_with", "value": "https://"},
            {"kind": "compare", "field": "input.event_type", "op": "contains", "value": "payment"}
        ]}]
    })).unwrap();

    assert_eq!(eng.evaluate(&p, &json!({"callback_url": "https://example.com/hook", "event_type": "payment.completed"})).unwrap().decision, json!(true));
    assert_eq!(eng.evaluate(&p, &json!({"callback_url": "http://example.com/hook", "event_type": "payment.completed"})).unwrap().decision, json!(false));
}

#[test]
fn ex11_field_compare() {
    let eng = e();
    let p = eng.compile(json!({
        "package": "banking.transfer",
        "default": false,
        "rules": [{"when": [
            {"kind": "field_compare", "left": "input.sender.balance", "op": "gte", "right": "input.transfer.amount"},
            {"kind": "field_compare", "left": "input.sender.account_id", "op": "neq", "right": "input.recipient.account_id"}
        ]}]
    })).unwrap();

    assert_eq!(eng.evaluate(&p, &json!({"sender": {"balance": 1000, "account_id": "A1"}, "transfer": {"amount": 500}, "recipient": {"account_id": "A2"}})).unwrap().decision, json!(true));
    assert_eq!(eng.evaluate(&p, &json!({"sender": {"balance": 100, "account_id": "A1"}, "transfer": {"amount": 500}, "recipient": {"account_id": "A2"}})).unwrap().decision, json!(false));
    assert_eq!(eng.evaluate(&p, &json!({"sender": {"balance": 1000, "account_id": "A1"}, "transfer": {"amount": 500}, "recipient": {"account_id": "A1"}})).unwrap().decision, json!(false));
}

#[test]
fn ex12_regex() {
    let eng = e();
    let p = eng.compile(json!({
        "package": "network.internal_only",
        "default": false,
        "rules": [{"when": [{"kind": "compare", "field": "input.source_ip", "op": "matches", "value": "^(10\\.|172\\.16\\.)"}]}]
    })).unwrap();

    assert_eq!(eng.evaluate(&p, &json!({"source_ip": "10.0.1.5"})).unwrap().decision, json!(true));
    assert_eq!(eng.evaluate(&p, &json!({"source_ip": "172.16.0.1"})).unwrap().decision, json!(true));
    assert_eq!(eng.evaluate(&p, &json!({"source_ip": "192.168.1.1"})).unwrap().decision, json!(false));
}

#[test]
fn ex16_tiered_approval() {
    let eng = e();
    let p = eng.compile(json!({
        "package": "procurement.approval_chain",
        "default": "pending_review",
        "rules": [
            {"when": [{"kind": "compare", "field": "input.order.amount", "op": "lt", "value": 1000}], "value": "auto_approved"},
            {"when": [
                {"kind": "compare", "field": "input.order.amount", "op": "gte", "value": 1000},
                {"kind": "compare", "field": "input.order.amount", "op": "lt", "value": 10000},
                {"kind": "compare", "field": "input.approver.role", "op": "eq", "value": "manager"}
            ], "value": "manager_approved"},
            {"when": [
                {"kind": "compare", "field": "input.order.amount", "op": "gte", "value": 10000},
                {"kind": "compare", "field": "input.approver.role", "op": "eq", "value": "vp"},
                {"kind": "aggregate", "agg": "count", "over": "input.order.receipts", "compare": "gte", "value": 2}
            ], "value": "vp_approved"}
        ]
    })).unwrap();

    assert_eq!(eng.evaluate(&p, &json!({"order": {"amount": 500, "receipts": []}, "approver": {"role": "employee"}})).unwrap().decision, json!("auto_approved"));
    assert_eq!(eng.evaluate(&p, &json!({"order": {"amount": 5000, "receipts": []}, "approver": {"role": "manager"}})).unwrap().decision, json!("manager_approved"));
    assert_eq!(eng.evaluate(&p, &json!({"order": {"amount": 50000, "receipts": [{"url": "r1"}, {"url": "r2"}]}, "approver": {"role": "vp"}})).unwrap().decision, json!("vp_approved"));
    assert_eq!(eng.evaluate(&p, &json!({"order": {"amount": 50000, "receipts": []}, "approver": {"role": "vp"}})).unwrap().decision, json!("pending_review"));
}

#[test]
fn ex18_not_in() {
    let eng = e();
    let p = eng.compile(json!({
        "package": "trade.export_control",
        "default": false,
        "rules": [{"when": [
            {"kind": "exists", "field": "input.shipment.destination"},
            {"kind": "not_in", "field": "input.shipment.destination", "values": ["NK", "IR", "SY", "CU"]}
        ]}]
    })).unwrap();

    assert_eq!(eng.evaluate(&p, &json!({"shipment": {"destination": "US"}})).unwrap().decision, json!(true));
    assert_eq!(eng.evaluate(&p, &json!({"shipment": {"destination": "NK"}})).unwrap().decision, json!(false));
}

#[test]
fn ex19_multi_violation() {
    let eng = e();
    let p = eng.compile(json!({
        "package": "registration.validation",
        "default": true,
        "rules": [],
        "deny": [
            {"when": [{"kind": "not", "condition": {"kind": "exists", "field": "input.name"}}], "msg": "name is required"},
            {"when": [{"kind": "not", "condition": {"kind": "compare", "field": "input.email", "op": "contains", "value": "@"}}], "msg": "email must contain @"},
            {"when": [{"kind": "compare", "field": "input.age", "op": "lt", "value": 13}], "msg": "must be 13 or older"},
            {"when": [{"kind": "compare", "field": "input.password_length", "op": "lt", "value": 8}], "msg": "password must be at least 8 characters"}
        ]
    })).unwrap();

    let r = eng.evaluate(&p, &json!({"name": "Alice", "email": "a@b.com", "age": 25, "password_length": 12})).unwrap();
    assert_eq!(r.decision, json!(true));
    assert!(r.violations.is_empty());

    let r = eng.evaluate(&p, &json!({"email": "bad", "age": 10, "password_length": 3})).unwrap();
    assert_eq!(r.decision, json!(false));
    assert_eq!(r.violations.len(), 4);
}
