#!/usr/bin/env bash
# ──────────────────────────────────────────────────────────────────
# Full PIR training + export + testing pipeline
#
# Run:
#   nohup bash pir/training/train_and_test.sh > pir/training/train.log 2>&1 &
#   tail -f pir/training/train.log
#
# This script:
#   1. Fine-tunes Qwen3-1.7B on NL→PolicyIR (10K examples)
#   2. Exports merged HF model
#   3. Exports GGUF (Q4_K_M) for Ollama
#   4. Exports ONNX for Rust/Go inference
#   5. Tests against 200 unseen test cases
# ──────────────────────────────────────────────────────────────────
set -euo pipefail
cd "$(dirname "$0")/../.."

# Activate venv if available
if [ -f .venv/bin/activate ]; then
    source .venv/bin/activate
fi

unset HF_HUB_ENABLE_HF_TRANSFER 2>/dev/null || true
export HF_XET_HIGH_PERFORMANCE=1
export PYTHONUNBUFFERED=1

echo "════════════════════════════════════════════════════════════"
echo "  PolicyIR Model Training Pipeline"
echo "════════════════════════════════════════════════════════════"
echo ""

# ── Step 1: Train ────────────────────────────────────────────────
echo "=== STEP 1: TRAINING START — $(date) ==="
echo ""

python3 -u pir/training/finetune.py \
  --model models/qwen3-1.7b \
  --data pir/training/data/nl_to_pir.jsonl \
  --output models/pir-compiler \
  --epochs 3 \
  --lr 2e-4 \
  --batch-size 2 \
  --grad-accum 4 \
  --max-seq-len 2048 \
  --lora-rank 16 \
  --lora-alpha 32 \
  --skip-onnx

echo ""
echo "=== STEP 1: TRAINING COMPLETE — $(date) ==="
echo ""

# ── Step 2: Export GGUF ──────────────────────────────────────────
echo "=== STEP 2: GGUF EXPORT START — $(date) ==="
echo ""

# GGUF is already exported by finetune.py, but if you need
# additional quantizations:
# python3 -u pir/training/export_gguf.py \
#   --model models/pir-compiler-merged \
#   --output models/pir-compiler-gguf \
#   --quantize Q4_K_M

echo "  GGUF already exported by training step"
echo ""
echo "=== STEP 2: GGUF EXPORT COMPLETE — $(date) ==="
echo ""

# ── Step 3: Export ONNX ──────────────────────────────────────────
echo "=== STEP 3: ONNX EXPORT START — $(date) ==="
echo ""

python3 -u pir/training/export_onnx.py \
  --model models/pir-compiler-merged \
  --output models/pir-compiler-onnx

echo ""
echo "=== STEP 3: ONNX EXPORT COMPLETE — $(date) ==="
echo ""

# ── Step 4: Test ─────────────────────────────────────────────────
echo "=== STEP 4: TESTING START — $(date) ==="
echo ""

python3 -u pir/training/test_model.py \
  --model models/pir-compiler-merged \
  --test-file pir/training/data/test_cases_pir.jsonl

echo ""
echo "=== STEP 4: TESTING COMPLETE — $(date) ==="
echo ""

# ── Summary ──────────────────────────────────────────────────────
echo "════════════════════════════════════════════════════════════"
echo "  Pipeline Complete — $(date)"
echo "════════════════════════════════════════════════════════════"
echo ""
echo "Outputs:"
echo "  LoRA adapter:   models/pir-compiler/"
echo "  Merged model:   models/pir-compiler-merged/"
echo "  GGUF (Ollama):  models/pir-compiler-gguf/"
echo "  ONNX:           models/pir-compiler-onnx/"
echo "  Test results:   pir/training/test_results.json"
echo ""
echo "Deploy:"
echo "  Ollama:  ollama create pir-compiler -f models/pir-compiler-gguf/Modelfile"
echo "  Test:    python pir/training/test_model.py --model models/pir-compiler-merged --limit 10 --verbose"
echo ""
