#!/usr/bin/env bash
# End-to-end test for pir serve
# Run: bash tests/e2e_server.sh
set -euo pipefail
cd "$(dirname "$0")/.."

PORT=18090
URL="http://localhost:$PORT"
BIN="./target/release/pir"
PASS=0
FAIL=0
TESTS=0

green() { printf "\033[0;32m%s\033[0m\n" "$1"; }
red()   { printf "\033[0;31m%s\033[0m\n" "$1"; }

check() {
    local name="$1" expected="$2" actual="$3"
    TESTS=$((TESTS + 1))
    if echo "$actual" | grep -q "$expected"; then
        green "  ✓ $name"
        PASS=$((PASS + 1))
    else
        red "  ✗ $name — expected '$expected', got:"
        echo "    $actual"
        FAIL=$((FAIL + 1))
    fi
}

# Build
echo "Building release with actix..."
cargo build --release --features server-actix 2>&1 | tail -2

# Start server
echo ""
echo "Starting pir serve on port $PORT..."
$BIN serve fixtures/policy.json fixtures/auth.json --port $PORT &
SERVER_PID=$!
sleep 2

if ! kill -0 $SERVER_PID 2>/dev/null; then
    red "Server failed to start"
    exit 1
fi
green "Server running (PID $SERVER_PID)"

cleanup() {
    echo ""
    echo "Stopping server..."
    kill $SERVER_PID 2>/dev/null || true
    wait $SERVER_PID 2>/dev/null || true
}
trap cleanup EXIT

# ── Health ───────────────────────────────────────────────────────────────────

echo ""
echo "=== GET /health ==="
RESP=$(curl -s $URL/health)
check "status ok" '"status":"ok"' "$RESP"
check "2 policies loaded" '"policies_loaded":2' "$RESP"

# ── Policies ─────────────────────────────────────────────────────────────────

echo ""
echo "=== GET /v1/policies ==="
RESP=$(curl -s $URL/v1/policies)
check "shows expense.approval" 'expense.approval' "$RESP"
check "shows auth.api" 'auth.api' "$RESP"
check "count=2" '"count":2' "$RESP"

# ── Single eval ──────────────────────────────────────────────────────────────

echo ""
echo "=== POST /v1/eval — auto_approved ==="
RESP=$(curl -s -X POST $URL/v1/eval \
    -H 'Content-Type: application/json' \
    -d '{"package":"expense.approval","input":{"amount":50,"employee":{"active":true,"name":"Alice"},"category":"supplies"}}')
check "decision=auto_approved" '"decision":"auto_approved"' "$RESP"
check "denied=false" '"denied":false' "$RESP"
echo "  $RESP"

echo ""
echo "=== POST /v1/eval — manager_approved ==="
RESP=$(curl -s -X POST $URL/v1/eval \
    -H 'Content-Type: application/json' \
    -d '{"package":"expense.approval","input":{"amount":2500,"employee":{"active":true,"name":"Bob"},"category":"travel","approver":{"level":3}}}')
check "decision=manager_approved" '"decision":"manager_approved"' "$RESP"
echo "  $RESP"

echo ""
echo "=== POST /v1/eval — denied (inactive) ==="
RESP=$(curl -s -X POST $URL/v1/eval \
    -H 'Content-Type: application/json' \
    -d '{"package":"expense.approval","input":{"amount":50,"employee":{"active":false,"name":"Charlie"},"category":"supplies"}}')
check "denied=true" '"denied":true' "$RESP"
check "violation message" 'Charlie is inactive' "$RESP"
echo "  $RESP"

echo ""
echo "=== POST /v1/eval — default (no rule match) ==="
RESP=$(curl -s -X POST $URL/v1/eval \
    -H 'Content-Type: application/json' \
    -d '{"package":"expense.approval","input":{"amount":200,"employee":{"active":true,"name":"Dan"},"category":"food"}}')
check "decision=false" '"decision":false' "$RESP"
check "denied=false" '"denied":false' "$RESP"
echo "  $RESP"

echo ""
echo "=== POST /v1/eval — auth admin allowed ==="
RESP=$(curl -s -X POST $URL/v1/eval \
    -H 'Content-Type: application/json' \
    -d '{"package":"auth.api","input":{"user":{"role":"admin","active":true,"suspended":false,"name":"Eve"},"method":"POST"}}')
check "decision=true" '"decision":true' "$RESP"
echo "  $RESP"

echo ""
echo "=== POST /v1/eval — developer GET ==="
RESP=$(curl -s -X POST $URL/v1/eval \
    -H 'Content-Type: application/json' \
    -d '{"package":"auth.api","input":{"user":{"role":"developer","active":true,"suspended":false,"name":"Frank"},"method":"GET"}}')
check "decision=true" '"decision":true' "$RESP"
echo "  $RESP"

echo ""
echo "=== POST /v1/eval — developer POST (default deny) ==="
RESP=$(curl -s -X POST $URL/v1/eval \
    -H 'Content-Type: application/json' \
    -d '{"package":"auth.api","input":{"user":{"role":"developer","active":true,"suspended":false,"name":"Grace"},"method":"POST"}}')
check "decision=false" '"decision":false' "$RESP"
echo "  $RESP"

echo ""
echo "=== POST /v1/eval — suspended override ==="
RESP=$(curl -s -X POST $URL/v1/eval \
    -H 'Content-Type: application/json' \
    -d '{"package":"auth.api","input":{"user":{"role":"admin","active":true,"suspended":true,"name":"Hank"},"method":"POST"}}')
check "denied=true" '"denied":true' "$RESP"
check "violation Hank" 'Hank is suspended' "$RESP"
echo "  $RESP"

echo ""
echo "=== POST /v1/eval — unknown package ==="
RESP=$(curl -s -X POST $URL/v1/eval \
    -H 'Content-Type: application/json' \
    -d '{"package":"nonexistent.pkg","input":{}}')
check "error for unknown package" '"error"' "$RESP"
echo "  $RESP"

# ── Batch eval ───────────────────────────────────────────────────────────────

echo ""
echo "=== POST /v1/eval?batch=true — 1000 inputs ==="
PAYLOAD=$(python3 -c "
import json
inputs = []
for i in range(1000):
    inputs.append({
        'amount': i * 5,
        'employee': {'active': i % 20 != 0, 'name': f'user_{i}'},
        'category': ['travel', 'equipment', 'food', 'training'][i % 4],
        'approver': {'level': (i % 5) + 1}
    })
print(json.dumps({'package': 'expense.approval', 'inputs': inputs}))
")
RESP=$(curl -s -X POST "$URL/v1/eval?batch=true" \
    -H 'Content-Type: application/json' \
    -d "$PAYLOAD")
check "batch total=1000" '"total":1000' "$RESP"
check "batch has allowed" '"allowed"' "$RESP"
check "batch has denied" '"denied"' "$RESP"
check "batch has elapsed_ms" 'elapsed_ms' "$RESP"
echo "  $RESP"

echo ""
echo "=== POST /v1/eval?batch=true — 5000 auth inputs ==="
PAYLOAD=$(python3 -c "
import json
roles = ['admin', 'developer', 'viewer', 'sre']
inputs = []
for i in range(5000):
    inputs.append({
        'user': {'role': roles[i % 4], 'active': True, 'suspended': i % 100 == 0, 'name': f'u{i}'},
        'method': ['GET', 'POST'][i % 2]
    })
print(json.dumps({'package': 'auth.api', 'inputs': inputs}))
")
RESP=$(curl -s -X POST "$URL/v1/eval?batch=true" \
    -H 'Content-Type: application/json' \
    -d "$PAYLOAD")
check "batch total=5000" '"total":5000' "$RESP"
check "batch has avg_ns" 'avg_ns' "$RESP"
echo "  $RESP"

# ── Summary ──────────────────────────────────────────────────────────────────

echo ""
echo "============================================================"
if [ $FAIL -eq 0 ]; then
    green "ALL $TESTS TESTS PASSED"
else
    red "$FAIL/$TESTS TESTS FAILED"
fi
echo "============================================================"
exit $FAIL
