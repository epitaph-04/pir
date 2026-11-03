# PolicyIR Examples — Natural Language → JSON IR

Every example below shows:
1. The **natural language policy** a human writes
2. The **PolicyIR JSON** the system compiles it to
3. What the evaluator returns for sample inputs

---

## 1. Simple Allow/Deny

**Policy:** "Allow access if the user's role is admin and their account is active."

```json
{
  "package": "auth.access",
  "default": false,
  "rules": [
    {
      "when": [
        {"kind": "compare", "field": "input.user.role", "op": "eq", "value": "admin"},
        {"kind": "compare", "field": "input.user.active", "op": "eq", "value": true}
      ]
    }
  ]
}
```

| Input | Decision |
|-------|----------|
| `{"user": {"role": "admin", "active": true}}` | `true` |
| `{"user": {"role": "admin", "active": false}}` | `false` (default) |
| `{"user": {"role": "viewer", "active": true}}` | `false` (default) |

---

## 2. Multiple Roles (OR logic)

**Policy:** "Allow if the user is an admin, editor, or moderator."

```json
{
  "package": "auth.multi_role",
  "default": false,
  "rules": [
    {
      "when": [
        {"kind": "in", "field": "input.user.role", "values": ["admin", "editor", "moderator"]}
      ]
    }
  ]
}
```

---

## 3. Range Check

**Policy:** "Approve the loan if the applicant's credit score is between 650 and 850 and their debt-to-income ratio is below 43 percent."

```json
{
  "package": "loan.approval",
  "default": false,
  "rules": [
    {
      "when": [
        {"kind": "compare", "field": "input.applicant.credit_score", "op": "gte", "value": 650},
        {"kind": "compare", "field": "input.applicant.credit_score", "op": "lte", "value": 850},
        {"kind": "compare", "field": "input.applicant.dti_pct", "op": "lt", "value": 43}
      ]
    }
  ]
}
```

---

## 4. Classification / Tiering

**Policy:** "Classify risk as critical if severity is 9 or above, high if 7-8, medium if 4-6, low otherwise."

```json
{
  "package": "risk.classification",
  "default": "low",
  "rules": [
    {
      "when": [{"kind": "compare", "field": "input.severity", "op": "gte", "value": 9}],
      "value": "critical"
    },
    {
      "when": [
        {"kind": "compare", "field": "input.severity", "op": "gte", "value": 7},
        {"kind": "compare", "field": "input.severity", "op": "lt", "value": 9}
      ],
      "value": "high"
    },
    {
      "when": [
        {"kind": "compare", "field": "input.severity", "op": "gte", "value": 4},
        {"kind": "compare", "field": "input.severity", "op": "lt", "value": 7}
      ],
      "value": "medium"
    }
  ]
}
```

| Input | Decision |
|-------|----------|
| `{"severity": 10}` | `"critical"` |
| `{"severity": 7}` | `"high"` |
| `{"severity": 5}` | `"medium"` |
| `{"severity": 2}` | `"low"` (default) |

---

## 5. Deny Overrides Allow (Hierarchy)

**Policy:** "Allow admin users. However, deny if the account is suspended or the IP is on the blocklist. Report why."

```json
{
  "package": "auth.hierarchical",
  "default": false,
  "rules": [
    {
      "when": [
        {"kind": "compare", "field": "input.user.role", "op": "eq", "value": "admin"}
      ]
    }
  ],
  "deny": [
    {
      "when": [{"kind": "compare", "field": "input.user.suspended", "op": "eq", "value": true}],
      "msg": "account {input.user.name} is suspended"
    },
    {
      "when": [{"kind": "in", "field": "input.source_ip", "values": ["10.0.0.99", "192.168.1.50"]}],
      "msg": "IP {input.source_ip} is blocklisted"
    }
  ]
}
```

| Input | Decision | Violations |
|-------|----------|------------|
| `{"user": {"role": "admin", "name": "Alice", "suspended": false}, "source_ip": "10.0.1.1"}` | `true` | `[]` |
| `{"user": {"role": "admin", "name": "Bob", "suspended": true}, "source_ip": "10.0.1.1"}` | `false` | `["account Bob is suspended"]` |
| `{"user": {"role": "admin", "name": "Eve", "suspended": false}, "source_ip": "10.0.0.99"}` | `false` | `["IP 10.0.0.99 is blocklisted"]` |

---

## 6. Existential Quantifier (ANY / some)

**Policy:** "Allow the request if any of the user's groups has the 'deploy' permission."

```json
{
  "package": "deploy.access",
  "default": false,
  "rules": [
    {
      "when": [
        {
          "kind": "any",
          "over": "input.user.groups",
          "as": "group",
          "where": [
            {"kind": "compare", "field": "group.permission", "op": "eq", "value": "deploy"}
          ]
        }
      ]
    }
  ]
}
```

| Input | Decision |
|-------|----------|
| `{"user": {"groups": [{"name": "eng", "permission": "read"}, {"name": "sre", "permission": "deploy"}]}}` | `true` |
| `{"user": {"groups": [{"name": "eng", "permission": "read"}, {"name": "qa", "permission": "read"}]}}` | `false` |

---

## 7. Universal Quantifier (ALL / every)

**Policy:** "A shipment is cleared only if every item in the manifest has passed customs inspection."

```json
{
  "package": "customs.clearance",
  "default": false,
  "rules": [
    {
      "when": [
        {
          "kind": "all",
          "over": "input.manifest.items",
          "as": "item",
          "where": [
            {"kind": "compare", "field": "item.customs_inspected", "op": "eq", "value": true}
          ]
        }
      ]
    }
  ]
}
```

| Input | Decision |
|-------|----------|
| `{"manifest": {"items": [{"name": "A", "customs_inspected": true}, {"name": "B", "customs_inspected": true}]}}` | `true` |
| `{"manifest": {"items": [{"name": "A", "customs_inspected": true}, {"name": "B", "customs_inspected": false}]}}` | `false` |
| `{"manifest": {"items": []}}` | `true` (vacuous truth) |

---

## 8. Counting / Aggregation

**Policy:** "Approve the team roster if there are at least 3 members with 'senior' level and the total team size is at most 12."

```json
{
  "package": "team.roster_approval",
  "default": false,
  "rules": [
    {
      "when": [
        {
          "kind": "aggregate",
          "agg": "count",
          "over": "input.team.members",
          "filter": [
            {"kind": "compare", "field": "item.level", "op": "eq", "value": "senior"}
          ],
          "compare": "gte",
          "value": 3
        },
        {
          "kind": "aggregate",
          "agg": "count",
          "over": "input.team.members",
          "compare": "lte",
          "value": 12
        }
      ]
    }
  ]
}
```

---

## 9. Negation

**Policy:** "Allow access to the resource unless it has been marked as deleted."

```json
{
  "package": "resource.access",
  "default": false,
  "rules": [
    {
      "when": [
        {"kind": "exists", "field": "input.resource.id"},
        {
          "kind": "not",
          "condition": {"kind": "compare", "field": "input.resource.deleted", "op": "eq", "value": true}
        }
      ]
    }
  ]
}
```

---

## 10. String Matching

**Policy:** "Allow the webhook if the callback URL starts with https:// and the event type contains 'payment'."

```json
{
  "package": "webhook.validation",
  "default": false,
  "rules": [
    {
      "when": [
        {"kind": "compare", "field": "input.callback_url", "op": "starts_with", "value": "https://"},
        {"kind": "compare", "field": "input.event_type", "op": "contains", "value": "payment"}
      ]
    }
  ]
}
```

---

## 11. Field-to-Field Comparison

**Policy:** "Allow the transfer if the sender's balance is greater than or equal to the transfer amount, and the transfer is not to the same account."

```json
{
  "package": "banking.transfer",
  "default": false,
  "rules": [
    {
      "when": [
        {"kind": "field_compare", "left": "input.sender.balance", "op": "gte", "right": "input.transfer.amount"},
        {"kind": "field_compare", "left": "input.sender.account_id", "op": "neq", "right": "input.recipient.account_id"}
      ]
    }
  ]
}
```

---

## 12. Regex Matching

**Policy:** "Allow only requests from internal IPs matching the 10.x.x.x or 172.16.x.x patterns."

```json
{
  "package": "network.internal_only",
  "default": false,
  "rules": [
    {
      "when": [
        {"kind": "compare", "field": "input.source_ip", "op": "matches", "value": "^(10\\.|172\\.16\\.)"}
      ]
    }
  ]
}
```

---

## 13. Nested Scoping

**Policy:** "Allow if the user's profile is complete: has a verified email, a phone number on file, and accepted terms of service."

```json
{
  "package": "onboarding.profile_check",
  "default": false,
  "rules": [
    {
      "when": [
        {
          "kind": "nested",
          "field": "input.user.profile",
          "conditions": [
            {"kind": "compare", "field": "input.user.profile.email_verified", "op": "eq", "value": true},
            {"kind": "exists", "field": "input.user.profile.phone"},
            {"kind": "compare", "field": "input.user.profile.tos_accepted", "op": "eq", "value": true}
          ]
        }
      ]
    }
  ]
}
```

---

## 14. Sum Aggregation

**Policy:** "Approve the expense report if the total of all line item amounts does not exceed the budget of 10,000."

```json
{
  "package": "expense.budget_check",
  "default": false,
  "rules": [
    {
      "when": [
        {
          "kind": "aggregate",
          "agg": "sum",
          "over": "input.line_items",
          "compare": "lte",
          "value": 10000
        }
      ]
    }
  ]
}
```

Note: `sum` aggregates the numeric values of the array elements directly. If items are objects, the field to sum would be extracted by filter.

---

## 15. Combined: Multiple Allow + Deny + Iteration + Aggregation

**Policy:** "Approve an order if the customer is gold or platinum tier and the order total is within their credit limit. All items must have positive quantity. Deny if any item is on the restricted list. Deny if the order has more than 50 line items."

```json
{
  "package": "order.approval",
  "default": "rejected",
  "schema": {
    "input": {
      "fields": [
        {"name": "customer", "type": "object", "required": true, "fields": [
          {"name": "tier", "type": "string", "required": true},
          {"name": "credit_limit", "type": "float", "required": true}
        ]},
        {"name": "order", "type": "object", "required": true, "fields": [
          {"name": "total", "type": "float", "required": true},
          {"name": "items", "type": "array", "required": true}
        ]},
        {"name": "restricted_products", "type": "array"}
      ]
    }
  },
  "rules": [
    {
      "when": [
        {"kind": "in", "field": "input.customer.tier", "values": ["gold", "platinum"]},
        {"kind": "field_compare", "left": "input.order.total", "op": "lte", "right": "input.customer.credit_limit"},
        {
          "kind": "all",
          "over": "input.order.items",
          "as": "item",
          "where": [
            {"kind": "compare", "field": "item.quantity", "op": "gt", "value": 0}
          ]
        }
      ],
      "value": "approved"
    }
  ],
  "deny": [
    {
      "when": [
        {
          "kind": "any",
          "over": "input.order.items",
          "as": "item",
          "where": [
            {"kind": "in", "field": "item.product_id", "values": ["RESTRICTED_001", "RESTRICTED_002"]}
          ]
        }
      ],
      "msg": "order contains restricted product"
    },
    {
      "when": [
        {
          "kind": "aggregate",
          "agg": "count",
          "over": "input.order.items",
          "compare": "gt",
          "value": 50
        }
      ],
      "msg": "order exceeds maximum 50 line items"
    }
  ]
}
```

---

## 16. Tiered Approval Chain

**Policy:** "Orders under $1,000 are auto-approved. Orders $1,000–$9,999 require manager approval. Orders $10,000+ require VP approval and at least 2 receipts attached."

```json
{
  "package": "procurement.approval_chain",
  "default": "pending_review",
  "rules": [
    {
      "when": [
        {"kind": "compare", "field": "input.order.amount", "op": "lt", "value": 1000}
      ],
      "value": "auto_approved"
    },
    {
      "when": [
        {"kind": "compare", "field": "input.order.amount", "op": "gte", "value": 1000},
        {"kind": "compare", "field": "input.order.amount", "op": "lt", "value": 10000},
        {"kind": "compare", "field": "input.approver.role", "op": "eq", "value": "manager"}
      ],
      "value": "manager_approved"
    },
    {
      "when": [
        {"kind": "compare", "field": "input.order.amount", "op": "gte", "value": 10000},
        {"kind": "compare", "field": "input.approver.role", "op": "eq", "value": "vp"},
        {
          "kind": "aggregate",
          "agg": "count",
          "over": "input.order.receipts",
          "compare": "gte",
          "value": 2
        }
      ],
      "value": "vp_approved"
    }
  ]
}
```

| Input | Decision |
|-------|----------|
| `{"order": {"amount": 500, "receipts": []}, "approver": {"role": "employee"}}` | `"auto_approved"` |
| `{"order": {"amount": 5000, "receipts": []}, "approver": {"role": "manager"}}` | `"manager_approved"` |
| `{"order": {"amount": 50000, "receipts": [{"url": "r1"}, {"url": "r2"}]}, "approver": {"role": "vp"}}` | `"vp_approved"` |
| `{"order": {"amount": 50000, "receipts": []}, "approver": {"role": "vp"}}` | `"pending_review"` (default — receipts missing) |

---

## 17. Time/Schedule-Based

**Policy:** "Allow access during business hours (9–17) on weekdays. Outside hours, only security and on-call staff. On holidays, only the CEO."

```json
{
  "package": "facility.access",
  "default": false,
  "rules": [
    {
      "when": [
        {"kind": "compare", "field": "input.is_holiday", "op": "eq", "value": true},
        {"kind": "compare", "field": "input.user.role", "op": "eq", "value": "ceo"}
      ]
    },
    {
      "when": [
        {"kind": "compare", "field": "input.is_holiday", "op": "eq", "value": false},
        {"kind": "compare", "field": "input.hour", "op": "gte", "value": 9},
        {"kind": "compare", "field": "input.hour", "op": "lt", "value": 17},
        {"kind": "in", "field": "input.day", "values": ["mon", "tue", "wed", "thu", "fri"]}
      ]
    },
    {
      "when": [
        {"kind": "compare", "field": "input.is_holiday", "op": "eq", "value": false},
        {"kind": "in", "field": "input.user.role", "values": ["security", "oncall"]},
        {
          "kind": "not",
          "condition": {
            "kind": "compare", "field": "input.hour", "op": "gte", "value": 9
          }
        }
      ]
    },
    {
      "when": [
        {"kind": "compare", "field": "input.is_holiday", "op": "eq", "value": false},
        {"kind": "in", "field": "input.user.role", "values": ["security", "oncall"]},
        {"kind": "compare", "field": "input.hour", "op": "gte", "value": 17}
      ]
    }
  ]
}
```

---

## 18. Not-In (Exclusion Set)

**Policy:** "Allow the export unless the destination country is in the embargo list."

```json
{
  "package": "trade.export_control",
  "default": false,
  "rules": [
    {
      "when": [
        {"kind": "exists", "field": "input.shipment.destination"},
        {"kind": "not_in", "field": "input.shipment.destination", "values": ["NK", "IR", "SY", "CU"]}
      ]
    }
  ]
}
```

---

## 19. Multi-Violation Collection

**Policy:** "Validate a user registration form. Flag each problem: name must be non-empty, email must contain @, age must be 13 or older, password must be 8+ characters."

```json
{
  "package": "registration.validation",
  "default": true,
  "rules": [],
  "deny": [
    {
      "when": [
        {"kind": "not", "condition": {"kind": "exists", "field": "input.name"}}
      ],
      "msg": "name is required"
    },
    {
      "when": [
        {"kind": "not", "condition": {"kind": "compare", "field": "input.email", "op": "contains", "value": "@"}}
      ],
      "msg": "email must contain @"
    },
    {
      "when": [
        {"kind": "compare", "field": "input.age", "op": "lt", "value": 13}
      ],
      "msg": "must be 13 or older"
    },
    {
      "when": [
        {"kind": "compare", "field": "input.password_length", "op": "lt", "value": 8}
      ],
      "msg": "password must be at least 8 characters"
    }
  ]
}
```

| Input | Decision | Violations |
|-------|----------|------------|
| `{"name": "Alice", "email": "a@b.com", "age": 25, "password_length": 12}` | `true` | `[]` |
| `{"email": "bad", "age": 10, "password_length": 3}` | `false` | `["name is required", "email must contain @", "must be 13 or older", "password must be at least 8 characters"]` |

---

## 20. Schema Validation

**Policy:** "Same as example 15, but with input schema enforcement."

The `schema` block validates input shape before evaluation:

```json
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
}
```

Schema errors:
- Missing required field: `"input.customer.id: required field missing"`
- Wrong type: `"input.customer.credit_limit: expected float, got string"`
- Not an object: `"input.customer: expected object, got string"`

---

## Condition Reference

| Kind | Purpose | Example |
|------|---------|---------|
| `compare` | Field vs literal | `{"kind": "compare", "field": "input.age", "op": "gte", "value": 18}` |
| `in` | Field in set | `{"kind": "in", "field": "input.role", "values": ["a", "b"]}` |
| `not_in` | Field not in set | `{"kind": "not_in", "field": "input.country", "values": ["NK"]}` |
| `not` | Negate condition | `{"kind": "not", "condition": {...}}` |
| `any` | ∃ element matches | `{"kind": "any", "over": "input.items", "as": "i", "where": [...]}` |
| `all` | ∀ elements match | `{"kind": "all", "over": "input.items", "as": "i", "where": [...]}` |
| `aggregate` | count/sum/min/max | `{"kind": "aggregate", "agg": "count", "over": "...", "compare": "gte", "value": 3}` |
| `nested` | Scope into object | `{"kind": "nested", "field": "input.profile", "conditions": [...]}` |
| `field_compare` | Field vs field | `{"kind": "field_compare", "left": "input.a", "op": "gt", "right": "input.b"}` |
| `exists` | Field is present | `{"kind": "exists", "field": "input.token"}` |

## Operator Reference

| Op | Meaning | Types |
|----|---------|-------|
| `eq` | equals | any |
| `neq` | not equals | any |
| `gt` | greater than | number |
| `gte` | greater or equal | number |
| `lt` | less than | number |
| `lte` | less or equal | number |
| `contains` | string contains | string |
| `starts_with` | string prefix | string |
| `ends_with` | string suffix | string |
| `matches` | regex match | string |
