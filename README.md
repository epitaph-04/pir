# PolicyIR (PIR)

PolicyIR is a JSON-based policy language and evaluation engine for authorization, validation, classification, and approval workflows. It is implemented in Rust and provides:

- a typed Rust API,
- a `pir` command-line tool,
- compiled in-process evaluation,
- parallel JSONL batch evaluation,
- Actix, Axum, and ntex HTTP servers,
- WebAssembly bindings,
- a Bun/TypeScript playground powered by a local GGUF model,
- utilities for fine-tuning and exporting a natural-language-to-PolicyIR model.

The repository treats policies as data: a policy is parsed into a typed AST, compiled once, and then evaluated against JSON inputs. Rules are OR'd, conditions within a rule are AND'd, and matching deny rules override allow decisions and collect violation messages.

## Contents

- [Policy model](#policy-model)
- [Quick start](#quick-start)
- [CLI](#cli)
- [HTTP server](#http-server)
- [Rust library](#rust-library)
- [Policy reference](#policy-reference)
- [Schema validation](#schema-validation)
- [Batch evaluation](#batch-evaluation)
- [WebAssembly](#webassembly)
- [Playground](#playground)
- [Model training](#model-training)
- [Development](#development)
- [Repository layout](#repository-layout)

## Policy model

A PolicyIR document has a package name, a default decision, optional allow rules, optional deny rules, and an optional input schema.

```json
{
  "package": "auth.login",
  "default": false,
  "rules": [
    {
      "when": [
        {
          "kind": "compare",
          "field": "input.user.role",
          "op": "eq",
          "value": "admin"
        },
        {
          "kind": "compare",
          "field": "input.user.active",
          "op": "eq",
          "value": true
        }
      ],
      "value": true
    }
  ],
  "deny": [
    {
      "when": [
        {
          "kind": "compare",
          "field": "input.user.suspended",
          "op": "eq",
          "value": true
        }
      ],
      "msg": "account {input.user.name} is suspended"
    }
  ]
}
```

Evaluation behavior:

- The engine starts with `default`.
- The first matching allow rule wins and supplies `rule.value`, or `true` when `value` is omitted.
- Every matching deny rule adds its formatted message to `violations`.
- Any matching deny rule sets the final decision to `false`, regardless of allow rules.
- A bare input object is wrapped as `{"input": <object>}`. A top-level object that already has an `input` property is used as-is.

For a larger set of examples, see [EXAMPLES.md](EXAMPLES.md).

## Quick start

### Requirements

- Rust and Cargo
- Optional for HTTP server: one of the feature-gated server dependencies
- Optional for the playground: [Bun](https://bun.sh/) and the supplied GGUF model
- Optional for training: NVIDIA GPU, CUDA-capable PyTorch, and Python packages listed in the training scripts

Build the CLI:

```bash
cargo build --release
```

Check a policy:

```bash
./target/release/pir check fixtures/policy.json
```

Validate input against a policy schema:

```bash
./target/release/pir schema fixtures/policy.json fixtures/input_good.json
```

Evaluate one input:

```bash
./target/release/pir eval fixtures/policy.json fixtures/input_good.json
```

An input may be a file path or an inline JSON string:

```bash
./target/release/pir eval fixtures/policy.json \
  '{"amount":50,"employee":{"active":true,"name":"Alice"},"category":"supplies"}'
```

Run the example batch:

```bash
./target/release/pir batch fixtures/policy.json fixtures/inputs_1k.jsonl
```

## CLI

The main binary is configured in `Cargo.toml` as `pir`.

### `check`

```bash
pir check <POLICY_JSON>
```

Validates JSON, parses and compiles the policy, and runs static analysis. It prints package, defaults, rule counts, condition counts, schema status, and warnings or conflicting-rule errors.

### `eval`

```bash
pir eval <POLICY_JSON> <INPUT_JSON>
```

Accepts an input file or inline JSON. If the policy defines a schema, the CLI emits a warning for invalid input but continues evaluation. It prints the decision, denied state, violations, and elapsed evaluation time.

Example output:

```json
{
  "decision": "auto_approved",
  "denied": false,
  "violations": [],
  "eval_ns": 842
}
```

### `batch`

```bash
pir batch <POLICY_JSON> <INPUTS_JSONL> [--sequential]
```

Reads newline-delimited JSON, evaluates each input, and prints totals for allowed, denied, defaulted, and violations. Parallel evaluation is the default; `--sequential` disables the Rayon parallel path.

### `schema`

```bash
pir schema <POLICY_JSON> <INPUT_JSON>
```

Validates a file or inline JSON object against the policy's `schema.input` definition.

### `serve`

The server subcommand is available when at least one server feature is enabled:

```bash
cargo build --release --features server-actix
./target/release/pir serve fixtures/policy.json fixtures/auth.json \
  --host 0.0.0.0 --port 8080 --workers 0
```

`--workers 0` uses the available CPU parallelism. A policy path may point to a JSON file or directory; directory loading includes all files with a `.json` extension.

## HTTP server

Three feature-gated implementations expose the same routes:

```bash
cargo run --features server-actix -- serve fixtures/policy.json fixtures/auth.json --port 8080
cargo run --features server-axum -- serve fixtures/policy.json fixtures/auth.json --port 8080
cargo run --features server-ntex -- serve fixtures/policy.json fixtures/auth.json --port 8080
```

Only one backend should normally be enabled. The startup code prefers Actix, then Axum, then ntex if multiple backend features are enabled.

### `GET /health`

```bash
curl http://localhost:8080/health
```

```json
{"status":"ok","policies_loaded":2}
```

### `GET /v1/policies`

```bash
curl http://localhost:8080/v1/policies
```

```json
{"packages":["expense.approval","auth.api"],"count":2}
```

### `POST /v1/eval`

```bash
curl -X POST http://localhost:8080/v1/eval \
  -H 'Content-Type: application/json' \
  -d '{
    "package": "expense.approval",
    "input": {
      "amount": 2500,
      "employee": {"active": true, "name": "Bob"},
      "category": "travel",
      "approver": {"level": 3}
    }
  }'
```

Response fields:

| Field | Type | Meaning |
|---|---|---|
| `decision` | JSON value | Matched rule value, or the policy default |
| `denied` | boolean | Whether one or more deny rules matched |
| `violations` | string array | Interpolated deny-rule messages |
| `eval_ns` | integer | Evaluation duration in nanoseconds |

### `POST /v1/eval?batch=true`

```bash
curl -X POST 'http://localhost:8080/v1/eval?batch=true' \
  -H 'Content-Type: application/json' \
  -d '{
    "package": "expense.approval",
    "inputs": [
      {"amount":50,"employee":{"active":true,"name":"Alice"},"category":"supplies"},
      {"amount":2500,"employee":{"active":false,"name":"Bob"},"category":"travel"}
    ]
  }'
```

Batch responses include total, allowed, denied, defaulted, total violations, elapsed milliseconds, and average nanoseconds per input.

The server currently has no authentication, TLS, or persistence layer. Run it behind an appropriate reverse proxy or service mesh when deploying publicly.

## Rust library

Add the crate from this workspace or publish it in your project as a dependency.

```rust
use pir::{Engine, validate_schema};
use serde_json::json;

let engine = Engine::new();
let policy = engine.compile(json!({
    "package": "auth.login",
    "default": false,
    "rules": [{
        "when": [{
            "kind": "compare",
            "field": "input.user.role",
            "op": "eq",
            "value": "admin"
        }]
    }]
}))?;

let input = json!({"user": {"role": "admin"}});
let result = engine.evaluate(&policy, &input)?;

assert_eq!(result.decision, json!(true));
assert!(!result.denied);
```

### Main API types

| Type / function | Purpose |
|---|---|
| `Engine` | Parse and evaluate policies |
| `Policy` | Typed policy AST |
| `CompiledPolicy` | Preprocessed policy for low-overallocation evaluation |
| `CompiledStore` | Multi-policy compiled store indexed by package |
| `PolicyStore` | AST-based multi-policy store |
| `EvalResult` | Decision, denied state, and violations |
| `BatchResult` | Individual results plus aggregate counters |
| `compile_policy` | Compile a `Policy` into an optimized representation |
| `eval_compiled` | Evaluate a compiled policy |
| `validate_schema` | Validate input against a policy schema |
| `analyze_policy` | Run static policy analysis |

Sequential batch evaluation:

```rust
let batch = engine.evaluate_batch(&policy, &inputs)?;
```

Parallel batch evaluation with Rayon:

```rust
let batch = engine.evaluate_batch_par(&policy, &inputs)?;
```

## Policy reference

### Top-level fields

| Field | Required | Meaning |
|---|---:|---|
| `package` | yes | Stable policy identifier, commonly dotted: `auth.login` |
| `default` | yes | Decision used when no allow rule matches |
| `rules` | no/yes | Allow or classification rules |
| `deny` | no/yes | Rules that override decisions and produce violations |
| `schema` | no | Input validation schema |

A rule has:

- `when`: condition array, all conditions must match
- `value`: optional JSON output value; defaults to `true`

A deny rule has:

- `when`: condition array, all conditions must match
- `msg`: violation template supporting `{input.path}` interpolation

### Condition kinds

| Kind | Fields | Purpose |
|---|---|---|
| `compare` | `field`, `op`, `value` | Compare a field with a literal |
| `in` | `field`, `values` | Check membership in a value set |
| `not_in` | `field`, `values` | Check exclusion from a value set |
| `not` | `condition` | Negate a condition |
| `any` | `over`, `as`, `where` | Existential: at least one array element matches |
| `all` | `over`, `as`, `where` | Universal: every array element matches |
| `aggregate` | `agg`, `over`, `filter`, `compare`, `value` | Count, sum, minimum, or maximum |
| `nested` | `field`, `conditions` | Scope conditions under an object field |
| `field_compare` | `left`, `op`, `right` | Compare two input fields |
| `exists` | `field` | Confirm that a field exists and is not null |

Example quantifiers:

```json
{
  "kind": "any",
  "over": "input.user.groups",
  "as": "group",
  "where": [
    {"kind": "compare", "field": "group.permission", "op": "eq", "value": "deploy"}
  ]
}
```

```json
{
  "kind": "all",
  "over": "input.order.items",
  "as": "item",
  "where": [
    {"kind": "compare", "field": "item.quantity", "op": "gt", "value": 0}
  ]
}
```

### Operators

| Operator | Meaning |
|---|---|
| `eq` | Equal |
| `neq` | Not equal |
| `gt` | Greater than |
| `gte` | Greater than or equal |
| `lt` | Less than |
| `lte` | Less than or equal |
| `contains` | String contains substring |
| `starts_with` | String starts with prefix |
| `ends_with` | String ends with suffix |
| `matches` | Match a Rust regular expression |

### Aggregates

```json
{
  "kind": "aggregate",
  "agg": "count",
  "over": "input.team.members",
  "filter": [
    {"kind": "compare", "field": "item.level", "op": "eq", "value": "senior"}
  ],
  "compare": "gte",
  "value": 3
}
```

Supported aggregate names are `count`, `sum`, `min`, and `max`. Filter conditions use `item` binding behavior in quantifiers and aggregate evaluation.

## Schema validation

Add `schema.input.fields` to validate nested JSON inputs:

```json
{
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
  "rules": []
}
```

Supported schema types:

| Type | JSON meaning |
|---|---|
| `bool` | Boolean |
| `int` | JSON integer |
| `float` | JSON integer or floating-point number |
| `string` | String |
| `array` | Array |
| `object` | JSON object |
| `any` | Any JSON value |

Nested object fields use `fields`. Array element types can be declared with `items`.

Schema validation is available through `validate_schema`, `pir schema`, and API/CLI evaluation paths. The evaluation engine itself does not reject invalid input; callers decide whether schema warnings are fatal.

## Batch evaluation

For Rust, `Engine::evaluate_batch` runs sequentially and `Engine::evaluate_batch_par` uses Rayon.

For the CLI, JSONL files contain one input object per line:

```text
{"amount":50,"employee":{"active":true,"name":"Alice"},"category":"supplies"}
{"amount":2500,"employee":{"active":true,"name":"Bob"},"category":"travel","approver":{"level":3}}
```

```bash
pir batch fixtures/policy.json fixtures/inputs_1k.jsonl
pir batch fixtures/policy.json fixtures/inputs_1k.jsonl --sequential
```

For HTTP batch evaluation, send `POST /v1/eval?batch=true` with a `package` and `inputs` array.

## WebAssembly

The `crates/pir-wasm` package exports:

- `pir_check(policy_json)` — parse, compile, and statically analyze a policy
- `pir_eval(policy_json, input_json)` — evaluate one policy/input pair

Both functions return JSON strings. Build with `wasm-pack`:

```bash
cd crates/pir-wasm
wasm-pack build --target web --out-dir pkg
```

The WASM package intentionally excludes the Rust Rayon and Clap dependencies. It uses the same policy AST, parser, evaluator, schema, analysis, and compiled evaluation modules through source inclusion.

JavaScript package usage pattern:

```javascript
import { pir_check, pir_eval } from "./pkg/pir_wasm.js";

const check = JSON.parse(pir_check(policyJson));
const result = JSON.parse(pir_eval(policyJson, inputJson));
```

## Playground

`pir-playground` is a Hono/Bun chat UI that loads a local GGUF model in-process through `node-llama-cpp`. It uses:

- `/api/chat` to compile natural-language policies and generate test cases,
- `/api/reset` to reset the model chat session,
- `/api/health` for model readiness,
- WASM `pir_check` and `pir_eval` tools for validation and test execution,
- a policy saver for writing JSON under `pir-playground/policies`.

Install and run:

```bash
cd pir-playground
bun install
bun run dev
```

Open `http://localhost:3000`.

Configuration environment variables:

| Variable | Default |
|---|---|
| `PORT` | `3000` |
| `MODEL_PATH` | `models/pir-compiler-gguf/pir-compiler-merged.Q8_0.gguf` |
| `POLICIES_DIR` | `pir-playground/policies` |

The playground expects `../pir/crates/pir-wasm/pkg` as the `pir-wasm` Bun dependency. Build that package first with `wasm-pack`.

Example chat flow:

1. Describe a policy in natural language.
2. The model emits PolicyIR JSON.
3. WASM validates and statically analyzes it.
4. Ask for test cases.
5. Generated inputs are evaluated by WASM.
6. Save a policy with `SAVE: <package.name>`.

## Model training

The `training/` directory contains tools for fine-tuning a model to translate natural-language policies into PolicyIR.

Provided data:

- `training/data/nl_to_pir.jsonl`: chat-format training examples
- `training/data/test_cases_pir.jsonl`: unseen test cases
- `training/test_results.json`: generated test report
- `training/test_model.py`: model validation and similarity testing

Fine-tune and export:

```bash
python3 training/finetune.py \
  --model models/qwen3-1.7b \
  --data training/data/nl_to_pir.jsonl \
  --output models/pir-compiler \
  --epochs 3 \
  --lr 2e-4 \
  --batch-size 2 \
  --grad-accum 4 \
  --max-seq-len 2048 \
  --lora-rank 16 \
  --lora-alpha 32
```

The fine-tuning script creates a LoRA adapter, merged Hugging Face model, GGUF export, and optional ONNX export. Output conventions include:

```text
models/pir-compiler/
models/pir-compiler-merged/
models/pir-compiler-gguf/
models/pir-compiler-onnx/
```

Test a merged model:

```bash
python3 training/test_model.py \
  --model models/pir-compiler-merged \
  --test-file training/data/test_cases_pir.jsonl
```

Quick validation:

```bash
python3 training/test_model.py \
  --model models/pir-compiler-merged \
  --limit 10 \
  --verbose
```

Run the complete pipeline:

```bash
bash training/train_and_test.sh
```

GGUF export can also be run separately:

```bash
python3 training/export_gguf.py \
  --model models/pir-compiler-merged \
  --output models/pir-compiler-gguf \
  --quantize Q8_0
```

Deploy a GGUF export with Ollama using the generated `Modelfile`:

```bash
ollama create pir-compiler -f models/pir-compiler-gguf/Modelfile
ollama run pir-compiler
```

## Development

### Build and test

```bash
cargo build
cargo test
cargo test --all-features
```

Run examples:

```bash
cargo run --example demo
cargo run --example schema_demo
cargo run --example batch_demo
```

Run the server end-to-end script:

```bash
bash tests/e2e_server.sh
```

The script builds the release server with the Actix feature, starts it on port `18090`, exercises health, policy listing, single evaluation, batch evaluation, and denial behavior, then shuts it down.

### Benchmarks

Timing benchmark:

```bash
cargo bench --bench timing
```

Memory benchmark:

```bash
cargo bench --bench memory --features mem-profile
```

Benchmark sources are in `benches/`:

- `timing.rs`: Criterion timing scenarios
- `scenarios.rs`: shared benchmark workloads
- `memory.rs`: DHAT memory profiling

## Repository layout

```text
.
├── src/
│   ├── ast.rs             # Policy, rule, condition, operator, and schema types
│   ├── parser.rs          # JSON parsing
│   ├── eval.rs            # Core and batch evaluation
│   ├── compiled.rs        # Preprocessed, low-overhead evaluator
│   ├── schema.rs          # Input schema validation
│   ├── analysis.rs        # Static policy checks
│   └── server/
│       ├── handler.rs     # Backend-independent HTTP handlers
│       ├── actix.rs
│       ├── axum.rs
│       └── ntex.rs
├── crates/pir-wasm/       # wasm-bindgen browser/Node bindings
├── pir-playground/        # Bun/Hono local chat and policy playground
├── training/              # Fine-tuning, export, and model-test scripts
├── fixtures/              # Example policies and inputs
├── examples/              # Rust usage demonstrations
├── benches/               # Criterion and DHAT benchmarks
├── tests/                 # Integration and HTTP end-to-end tests
└── models/                # Supplied/derived GGUF and model metadata
```

Additional documentation:

- [EXAMPLES.md](EXAMPLES.md) contains 20+ policy examples and condition/operator references.
- [pir-playground/docs/plan.md](pir-playground/docs/plan.md) contains the playground implementation design.
- [playground/RESEARCH.md](playground/RESEARCH.md) contains implementation research notes.
