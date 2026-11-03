"""Validate a JSONL batch of NL→PolicyIR training examples.

For each line, extracts the assistant content (PolicyIR JSON), parses it,
and checks it's valid by deserializing + compiling with our Rust binary.

Usage:
    python3 pir/training/validate_batch.py <batch.jsonl> [output.jsonl]
"""
import json
import subprocess
import tempfile
import os
import sys

PIR_BIN = os.path.join(os.path.dirname(__file__), "..", "target", "release", "pir")

def validate_pir(pir_json_str):
    """Validate PolicyIR JSON using `pir check`."""
    with tempfile.NamedTemporaryFile(mode='w', suffix='.json', delete=False) as f:
        f.write(pir_json_str)
        f.flush()
        try:
            r = subprocess.run(
                [PIR_BIN, 'check', f.name],
                capture_output=True, text=True, timeout=5
            )
            return r.returncode == 0, r.stderr.strip()[:200] if r.returncode != 0 else ""
        except Exception as e:
            return False, str(e)[:200]
        finally:
            os.unlink(f.name)


def validate_json_only(pir_json_str):
    """Fallback: just validate it's parseable JSON with required fields."""
    try:
        d = json.loads(pir_json_str)
        assert "package" in d, "missing 'package'"
        assert "default" in d, "missing 'default'"
        assert "rules" in d, "missing 'rules'"
        assert isinstance(d["rules"], list), "'rules' must be array"
        for rule in d["rules"]:
            assert "when" in rule, "rule missing 'when'"
            assert isinstance(rule["when"], list), "'when' must be array"
        return True, ""
    except Exception as e:
        return False, str(e)[:200]


def main():
    batch_file = sys.argv[1]
    output_file = sys.argv[2] if len(sys.argv) > 2 else "pir/training/data/nl_to_pir.jsonl"

    # Check if pir binary exists
    use_pir = os.path.exists(PIR_BIN)
    if use_pir:
        print(f"Using pir binary: {PIR_BIN}")
    else:
        print(f"pir binary not found at {PIR_BIN}, using JSON-only validation")

    valid = 0
    invalid = 0
    errors = []

    with open(batch_file) as f:
        lines = [l for l in f if l.strip()]

    valid_lines = []
    for i, line in enumerate(lines, 1):
        try:
            d = json.loads(line)
            pir_json = d['messages'][2]['content']

            if use_pir:
                ok, err = validate_pir(pir_json)
            else:
                ok, err = validate_json_only(pir_json)

            if ok:
                valid += 1
                valid_lines.append(line.strip())
            else:
                invalid += 1
                errors.append(f"  Line {i}: {err}")
        except Exception as e:
            invalid += 1
            errors.append(f"  Line {i}: parse error: {e}")

    with open(output_file, 'a') as f:
        for line in valid_lines:
            f.write(line + '\n')

    print(f"Batch: {valid + invalid} total | {valid} valid | {invalid} invalid → appended to {output_file}")
    if errors:
        for e in errors[:10]:
            print(e)


if __name__ == "__main__":
    main()
