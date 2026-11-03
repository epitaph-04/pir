"""Test the fine-tuned NL→PolicyIR model against unseen test cases.

Usage:
    python pir/training/test_model.py
    python pir/training/test_model.py --model models/pir-compiler-merged
    python pir/training/test_model.py --limit 10 --verbose       # quick sanity check
    python pir/training/test_model.py --category edge             # filter by domain prefix

Evaluates on 5 axes:
  1. JSON valid       — is the output parseable JSON?
  2. PIR schema valid — does it have package, default, rules/deny with correct structure?
  3. PIR binary valid — does `pir check` pass? (if binary available)
  4. Package match    — does the output package name match the expected one?
  5. Similarity       — character-level similarity to the reference PolicyIR
"""

import argparse
import json
import os
import re
import subprocess
import sys
import tempfile
from difflib import SequenceMatcher

import torch
from transformers import AutoModelForCausalLM, AutoTokenizer


# ── Helpers ──────────────────────────────────────────────────────────

PIR_BIN = os.path.join(os.path.dirname(__file__), "..", "target", "release", "pir")

SYSTEM_PROMPT = (
    "You are a PolicyIR compiler. Convert the natural language policy "
    "to valid PolicyIR JSON. Write clean, minimal JSON. /no_think"
)


def strip_think_tags(text: str) -> str:
    """Strip Qwen3 <think>...</think> reasoning blocks."""
    text = re.sub(r'<think>.*?</think>\s*', '', text, flags=re.DOTALL)
    text = re.sub(r'<think>.*', '', text, flags=re.DOTALL)
    return text.strip()


def extract_json(text: str) -> str:
    """Extract the first JSON object from model output (handles markdown fences)."""
    text = strip_think_tags(text)
    # Strip markdown code fences if present
    text = re.sub(r'^```(?:json)?\s*', '', text)
    text = re.sub(r'\s*```\s*$', '', text)
    text = text.strip()
    # Find the first { ... } block
    start = text.find('{')
    if start == -1:
        return text
    depth = 0
    for i in range(start, len(text)):
        if text[i] == '{':
            depth += 1
        elif text[i] == '}':
            depth -= 1
            if depth == 0:
                return text[start:i+1]
    return text[start:]


def generate_pir(model, tokenizer, user_prompt: str, max_new_tokens: int = 512) -> str:
    """Generate PolicyIR JSON from a natural language policy prompt."""
    messages = [
        {"role": "system", "content": SYSTEM_PROMPT},
        {"role": "user", "content": user_prompt},
    ]
    text = tokenizer.apply_chat_template(
        messages, tokenize=False, add_generation_prompt=True,
    )
    inputs = tokenizer(text, return_tensors="pt").to(model.device)

    with torch.no_grad():
        outputs = model.generate(
            **inputs,
            max_new_tokens=max_new_tokens,
            temperature=0.1,
            top_p=0.95,
            do_sample=True,
            pad_token_id=tokenizer.pad_token_id,
        )

    new_tokens = outputs[0][inputs.input_ids.shape[1]:]
    raw = tokenizer.decode(new_tokens, skip_special_tokens=True)
    return extract_json(raw)


# ── Validation ───────────────────────────────────────────────────────

def check_json_valid(text: str) -> tuple[bool, str]:
    """Check if the output is valid JSON."""
    try:
        json.loads(text)
        return True, ""
    except json.JSONDecodeError as e:
        return False, str(e)[:200]


def check_pir_schema(pir_text: str) -> tuple[bool, str]:
    """Validate PolicyIR schema: package, default, rules/deny structure."""
    try:
        d = json.loads(pir_text)
    except json.JSONDecodeError as e:
        return False, f"JSON parse error: {e}"

    errors = []
    if "package" not in d:
        errors.append("missing 'package'")
    if "default" not in d:
        errors.append("missing 'default'")

    has_rules = "rules" in d and isinstance(d.get("rules"), list)
    has_deny = "deny" in d and isinstance(d.get("deny"), list)

    if not has_rules and not has_deny:
        errors.append("missing 'rules' or 'deny' array")

    # Validate rule structure
    if has_rules:
        for i, rule in enumerate(d["rules"]):
            if "when" not in rule:
                errors.append(f"rules[{i}] missing 'when'")
            elif not isinstance(rule["when"], list):
                errors.append(f"rules[{i}] 'when' must be array")

    # Validate deny structure
    if has_deny:
        for i, deny in enumerate(d["deny"]):
            if "when" not in deny:
                errors.append(f"deny[{i}] missing 'when'")
            if "msg" not in deny:
                errors.append(f"deny[{i}] missing 'msg'")

    if errors:
        return False, "; ".join(errors[:3])
    return True, ""


VALID_KINDS = {"compare", "in", "not_in", "not", "any", "all",
               "aggregate", "nested", "field_compare", "exists"}


def check_condition_kinds(pir_text: str) -> tuple[bool, list[str]]:
    """Check that all condition 'kind' values are valid PolicyIR kinds."""
    try:
        d = json.loads(pir_text)
    except json.JSONDecodeError:
        return False, ["JSON parse error"]

    bad_kinds = set()

    def walk_conditions(conditions):
        if not isinstance(conditions, list):
            return
        for c in conditions:
            if not isinstance(c, dict):
                continue
            kind = c.get("kind", "")
            if kind and kind not in VALID_KINDS:
                bad_kinds.add(kind)
            # Recurse into sub-conditions
            if "condition" in c and isinstance(c["condition"], dict):
                walk_conditions([c["condition"]])
            if "conditions" in c and isinstance(c["conditions"], list):
                walk_conditions(c["conditions"])
            if "where" in c and isinstance(c["where"], list):
                walk_conditions(c["where"])
            if "filter" in c and isinstance(c["filter"], list):
                walk_conditions(c["filter"])

    for rule in d.get("rules", []):
        walk_conditions(rule.get("when", []))
    for deny in d.get("deny", []):
        walk_conditions(deny.get("when", []))

    if bad_kinds:
        return False, list(bad_kinds)
    return True, []


def check_pir_binary(pir_text: str) -> tuple[bool, str]:
    """Validate with the compiled `pir check` binary (if available)."""
    if not os.path.exists(PIR_BIN):
        return True, "binary not available, skipped"

    with tempfile.NamedTemporaryFile(mode='w', suffix='.json', delete=False) as f:
        f.write(pir_text)
        f.flush()
        try:
            r = subprocess.run(
                [PIR_BIN, 'check', f.name],
                capture_output=True, text=True, timeout=5,
            )
            if r.returncode == 0:
                return True, ""
            return False, r.stderr.strip()[:200]
        except Exception as e:
            return False, str(e)[:200]
        finally:
            os.unlink(f.name)


def extract_package(pir_text: str) -> str:
    """Extract the package name from PolicyIR JSON."""
    try:
        return json.loads(pir_text).get("package", "")
    except json.JSONDecodeError:
        return ""


def similarity(a: str, b: str) -> float:
    """Character-level similarity (0.0 to 1.0)."""
    return SequenceMatcher(None, a.strip(), b.strip()).ratio()


# ── Test case loading ────────────────────────────────────────────────

def load_test_cases(path: str, category: str = None, limit: int = None):
    cases = []
    with open(path) as f:
        for line in f:
            line = line.strip()
            if not line:
                continue
            d = json.loads(line)
            user_content = d["messages"][1]["content"]
            expected_pir = d["messages"][2]["content"]

            # Extract package prefix as category
            pkg = json.loads(expected_pir).get("package", "")
            cat = pkg.split(".")[0] if pkg else "unknown"

            if category and not cat.startswith(category):
                continue

            cases.append({
                "user_prompt": user_content,
                "expected_pir": expected_pir,
                "category": cat,
                "package": pkg,
            })
            if limit and len(cases) >= limit:
                break
    return cases


# ── Main ─────────────────────────────────────────────────────────────

def main():
    parser = argparse.ArgumentParser(description="Test NL→PolicyIR model")
    parser.add_argument("--model", default="models/pir-compiler-merged",
                        help="Path to fine-tuned merged model")
    parser.add_argument("--test-file", default="pir/training/data/test_cases_pir.jsonl",
                        help="Test cases JSONL")
    parser.add_argument("--category", default=None,
                        help="Filter by package prefix (e.g. 'edge', 'archaeology')")
    parser.add_argument("--limit", type=int, default=None,
                        help="Max test cases to run")
    parser.add_argument("--verbose", action="store_true",
                        help="Print generated output for each case")
    args = parser.parse_args()

    # Load test cases
    cases = load_test_cases(args.test_file, args.category, args.limit)
    print(f"Loaded {len(cases)} test cases from {args.test_file}")
    if args.category:
        print(f"Filtered to prefix: {args.category}")

    # Load model
    print(f"\nLoading model from {args.model}...")
    tokenizer = AutoTokenizer.from_pretrained(args.model, trust_remote_code=True)
    if tokenizer.pad_token is None:
        tokenizer.pad_token = tokenizer.eos_token

    device = ("cuda" if torch.cuda.is_available()
              else "mps" if torch.backends.mps.is_available()
              else "cpu")
    dtype = (torch.bfloat16 if device == "cuda"
             else torch.float16 if device == "mps"
             else torch.float32)

    model = AutoModelForCausalLM.from_pretrained(
        args.model, torch_dtype=dtype, trust_remote_code=True,
    ).to(device)
    model.eval()
    print(f"Running on {device}\n")

    has_pir_bin = os.path.exists(PIR_BIN)
    if has_pir_bin:
        print(f"Using pir binary for validation: {PIR_BIN}\n")
    else:
        print("pir binary not found — skipping binary validation\n")

    # ── Run tests ──
    totals = {
        "count": 0, "json_valid": 0, "schema_valid": 0,
        "kinds_valid": 0, "binary_valid": 0,
        "package_match": 0, "sim_sum": 0.0,
    }
    by_category = {}
    failures = []

    for i, tc in enumerate(cases, 1):
        cat = tc["category"]
        if cat not in by_category:
            by_category[cat] = {
                "count": 0, "json_valid": 0, "schema_valid": 0,
                "kinds_valid": 0, "binary_valid": 0,
                "package_match": 0, "sim_sum": 0.0,
            }

        generated = generate_pir(model, tokenizer, tc["user_prompt"])

        # Evaluate
        json_ok, json_err = check_json_valid(generated)
        schema_ok, schema_err = check_pir_schema(generated) if json_ok else (False, "not JSON")
        kinds_ok, bad_kinds = check_condition_kinds(generated) if json_ok else (False, [])
        binary_ok, bin_err = check_pir_binary(generated) if (json_ok and has_pir_bin) else (json_ok, "")
        pkg_ok = extract_package(generated) == tc["package"]
        sim = similarity(tc["expected_pir"], generated)

        # Accumulate
        totals["count"] += 1
        by_category[cat]["count"] += 1
        totals["sim_sum"] += sim
        by_category[cat]["sim_sum"] += sim

        for key, ok in [("json_valid", json_ok), ("schema_valid", schema_ok),
                        ("kinds_valid", kinds_ok), ("binary_valid", binary_ok),
                        ("package_match", pkg_ok)]:
            if ok:
                totals[key] += 1
                by_category[cat][key] += 1

        # Print status
        j = "✓" if json_ok else "✗"
        s = "✓" if schema_ok else "✗"
        k = "✓" if kinds_ok else "✗"
        p = "✓" if pkg_ok else "✗"
        print(f"[{i:3d}/{len(cases)}] JSON:{j} Schema:{s} Kinds:{k} Pkg:{p} "
              f"Sim:{sim:.2f} | {tc['package']}")

        if not json_ok or not schema_ok or not kinds_ok:
            err_detail = json_err or schema_err or (f"bad kinds: {bad_kinds}" if bad_kinds else "")
            failures.append((i, tc["package"], err_detail, generated[:200]))
            if not args.verbose:
                print(f"         Error: {err_detail}")

        if args.verbose:
            print(f"         Generated: {generated[:300]}")
            print()

    # ── Summary ──
    t = totals["count"]
    print(f"\n{'='*70}")
    print(f"RESULTS: {t} test cases")
    print(f"{'='*70}")
    print(f"  JSON Valid:     {totals['json_valid']:4d}/{t} ({100*totals['json_valid']/t:.1f}%)")
    print(f"  Schema Valid:   {totals['schema_valid']:4d}/{t} ({100*totals['schema_valid']/t:.1f}%)")
    print(f"  Kinds Valid:    {totals['kinds_valid']:4d}/{t} ({100*totals['kinds_valid']/t:.1f}%)")
    if has_pir_bin:
        print(f"  Binary Valid:   {totals['binary_valid']:4d}/{t} ({100*totals['binary_valid']/t:.1f}%)")
    print(f"  Package Match:  {totals['package_match']:4d}/{t} ({100*totals['package_match']/t:.1f}%)")
    print(f"  Avg Similarity: {totals['sim_sum']/t:.3f}")

    # By category summary (grouped)
    cats_sorted = sorted(by_category.items(), key=lambda x: -x[1]["count"])
    print(f"\nTop categories:")
    for cat, m in cats_sorted[:15]:
        ct = m["count"]
        print(f"  {cat:30s} JSON {m['json_valid']:3d}/{ct} | "
              f"Schema {m['schema_valid']:3d}/{ct} | "
              f"Kinds {m['kinds_valid']:3d}/{ct} | "
              f"Pkg {m['package_match']:3d}/{ct} | "
              f"Sim {m['sim_sum']/ct:.3f}")

    # Write results JSON
    report = {
        "model": args.model,
        "test_file": args.test_file,
        "total": t,
        "json_valid": totals["json_valid"],
        "json_valid_pct": round(100 * totals["json_valid"] / t, 1),
        "schema_valid": totals["schema_valid"],
        "schema_valid_pct": round(100 * totals["schema_valid"] / t, 1),
        "kinds_valid": totals["kinds_valid"],
        "kinds_valid_pct": round(100 * totals["kinds_valid"] / t, 1),
        "binary_valid": totals["binary_valid"] if has_pir_bin else None,
        "package_match": totals["package_match"],
        "package_match_pct": round(100 * totals["package_match"] / t, 1),
        "avg_similarity": round(totals["sim_sum"] / t, 3),
        "failures": [
            {"index": idx, "package": pkg, "error": err}
            for idx, pkg, err, _ in failures[:50]
        ],
    }
    report_path = "pir/training/test_results.json"
    with open(report_path, 'w') as f:
        json.dump(report, f, indent=2)
    print(f"\nFull report saved to {report_path}")

    # Print first few failures for quick diagnosis
    if failures:
        print(f"\nFirst 5 failures:")
        for idx, pkg, err, preview in failures[:5]:
            print(f"  [{idx}] {pkg}: {err}")
            print(f"       Output: {preview}")


if __name__ == "__main__":
    main()
