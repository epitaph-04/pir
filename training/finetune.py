"""Fine-tune Qwen3-1.7B on NL → PolicyIR using Unsloth.

Exports: merged HF model, GGUF (Q4_K_M for Ollama), and ONNX (for Rust/Go in-process inference).

Usage:
    python pir/training/finetune.py
    python pir/training/finetune.py --epochs 5 --lr 1e-4
    python pir/training/finetune.py --skip-onnx --skip-gguf   # training only

Requirements:
    pip install unsloth optimum onnx onnxruntime
"""

import argparse
import json
import os
import sys

from unsloth import FastLanguageModel, is_bfloat16_supported
from trl import SFTTrainer, SFTConfig
from datasets import Dataset


# ── Data loading ────────────────────────────────────────────────────

def load_jsonl(path: str) -> list[dict]:
    """Load a JSONL file of chat-format training examples."""
    examples = []
    with open(path) as f:
        for line in f:
            line = line.strip()
            if line:
                examples.append(json.loads(line))
    return examples


def split_data(examples: list[dict], val_ratio: float = 0.05):
    """Split into train/val. 5% held out for validation loss."""
    n_val = max(1, int(len(examples) * val_ratio))
    return examples[:-n_val], examples[-n_val:]


# ── ONNX export ─────────────────────────────────────────────────────

def export_onnx(merged_dir: str, onnx_dir: str):
    """Export merged model to ONNX format."""
    print(f"\nExporting ONNX to {onnx_dir}...")
    os.makedirs(onnx_dir, exist_ok=True)

    try:
        from optimum.onnxruntime import ORTModelForCausalLM
        from transformers import AutoTokenizer

        print("  Loading merged model for ONNX export...")
        model = ORTModelForCausalLM.from_pretrained(
            merged_dir,
            export=True,
            provider="CPUExecutionProvider",
        )
        tokenizer = AutoTokenizer.from_pretrained(merged_dir)
        model.save_pretrained(onnx_dir)
        tokenizer.save_pretrained(onnx_dir)
        print(f"  ✓ ONNX model saved to {onnx_dir}/")

    except ImportError:
        print("  optimum not installed, trying torch.onnx.export fallback...")
        import torch
        from transformers import AutoModelForCausalLM, AutoTokenizer

        model = AutoModelForCausalLM.from_pretrained(merged_dir, torch_dtype=torch.float32)
        tokenizer = AutoTokenizer.from_pretrained(merged_dir)
        model.eval()

        dummy = tokenizer("package test.example", return_tensors="pt")
        onnx_path = os.path.join(onnx_dir, "model.onnx")

        torch.onnx.export(
            model,
            (dummy["input_ids"], dummy["attention_mask"]),
            onnx_path,
            export_params=True,
            opset_version=17,
            input_names=["input_ids", "attention_mask"],
            output_names=["logits"],
            dynamic_axes={
                "input_ids": {0: "batch", 1: "seq_len"},
                "attention_mask": {0: "batch", 1: "seq_len"},
                "logits": {0: "batch", 1: "seq_len"},
            },
        )
        tokenizer.save_pretrained(onnx_dir)
        print(f"  ✓ ONNX exported to {onnx_path}")


# ── Main ─────────────────────────────────────────────────────────────

def main():
    parser = argparse.ArgumentParser(description="Fine-tune Qwen3-1.7B for NL→PolicyIR")
    parser.add_argument("--model", default="models/qwen3-1.7b",
                        help="Base model path")
    parser.add_argument("--data", default="pir/training/data/nl_to_pir.jsonl",
                        help="Training data JSONL")
    parser.add_argument("--output", default="models/pir-compiler",
                        help="Output directory prefix")
    parser.add_argument("--epochs", type=int, default=3)
    parser.add_argument("--lr", type=float, default=2e-4)
    parser.add_argument("--batch-size", type=int, default=2)
    parser.add_argument("--grad-accum", type=int, default=4)
    parser.add_argument("--max-seq-len", type=int, default=2048)
    parser.add_argument("--lora-rank", type=int, default=16)
    parser.add_argument("--lora-alpha", type=int, default=32)
    parser.add_argument("--skip-onnx", action="store_true", help="Skip ONNX export")
    parser.add_argument("--skip-gguf", action="store_true", help="Skip GGUF export")
    args = parser.parse_args()

    # ── Load data ──
    print(f"Loading training data from {args.data}...")
    examples = load_jsonl(args.data)
    train_examples, val_examples = split_data(examples)
    print(f"  Total: {len(examples)}, Train: {len(train_examples)}, Val: {len(val_examples)}")

    # ── Load model with Unsloth ──
    print(f"\nLoading {args.model} with Unsloth...")
    model, tokenizer = FastLanguageModel.from_pretrained(
        model_name=args.model,
        max_seq_length=args.max_seq_len,
        load_in_4bit=True,
        dtype=None,
    )

    # ── Apply LoRA ──
    print(f"Applying LoRA (rank={args.lora_rank}, alpha={args.lora_alpha})...")
    model = FastLanguageModel.get_peft_model(
        model,
        r=args.lora_rank,
        lora_alpha=args.lora_alpha,
        lora_dropout=0.05,
        target_modules=[
            "q_proj", "k_proj", "v_proj", "o_proj",
            "gate_proj", "up_proj", "down_proj",
        ],
        bias="none",
        use_gradient_checkpointing="unsloth",
        random_state=42,
    )

    # ── Format data with chat template ──
    def format_examples(exs):
        formatted = []
        for e in exs:
            text = tokenizer.apply_chat_template(
                e["messages"], tokenize=False, add_generation_prompt=False
            )
            formatted.append(text)
        return formatted

    train_dataset = Dataset.from_dict({"text": format_examples(train_examples)})
    val_dataset = Dataset.from_dict({"text": format_examples(val_examples)})

    # ── Train ──
    output_dir = args.output
    os.makedirs(output_dir, exist_ok=True)

    trainer = SFTTrainer(
        model=model,
        args=SFTConfig(
            output_dir=output_dir,
            num_train_epochs=args.epochs,
            per_device_train_batch_size=args.batch_size,
            gradient_accumulation_steps=args.grad_accum,
            learning_rate=args.lr,
            lr_scheduler_type="cosine",
            warmup_ratio=0.1,
            weight_decay=0.01,
            logging_steps=10,
            save_strategy="epoch",
            eval_strategy="epoch",
            load_best_model_at_end=True,
            metric_for_best_model="eval_loss",
            greater_is_better=False,
            max_seq_length=args.max_seq_len,
            bf16=is_bfloat16_supported(),
            fp16=not is_bfloat16_supported(),
            report_to="none",
            dataset_text_field="text",
            seed=42,
        ),
        train_dataset=train_dataset,
        eval_dataset=val_dataset,
        processing_class=tokenizer,
    )

    print(f"\nTraining for {args.epochs} epochs "
          f"(batch={args.batch_size}×{args.grad_accum}, lr={args.lr})...")
    trainer.train()

    # ── Save all formats ──────────────────────────────────────────

    # 1. LoRA adapter
    print(f"\n1. Saving LoRA adapter → {output_dir}")
    model.save_pretrained(output_dir)
    tokenizer.save_pretrained(output_dir)

    # 2. Merged HF model
    merged_dir = output_dir + "-merged"
    print(f"2. Saving merged model → {merged_dir}")
    model.save_pretrained_merged(merged_dir, tokenizer, save_method="merged_16bit")

    # 3. GGUF (for Ollama / llama.cpp)
    if not args.skip_gguf:
        gguf_dir = output_dir + "-gguf"
        print(f"3. Exporting GGUF (Q4_K_M) → {gguf_dir}")
        model.save_pretrained_gguf(gguf_dir, tokenizer, quantization_method="q4_k_m")
    else:
        print("3. GGUF export skipped")

    # 4. ONNX
    if not args.skip_onnx:
        onnx_dir = output_dir + "-onnx"
        export_onnx(merged_dir, onnx_dir)
    else:
        print("4. ONNX export skipped")

    # ── Summary ──
    print(f"\n{'='*60}")
    print(f"Training complete! Outputs:")
    print(f"  LoRA adapter:  {output_dir}")
    print(f"  Merged (HF):   {merged_dir}")
    if not args.skip_gguf:
        print(f"  GGUF (Ollama): {output_dir}-gguf")
    if not args.skip_onnx:
        print(f"  ONNX:          {output_dir}-onnx")
    print(f"{'='*60}")
    print(f"\nNext steps:")
    print(f"  Test:    python pir/training/test_model.py --model {merged_dir}")
    print(f"  Ollama:  ollama create pir-compiler -f {output_dir}-gguf/Modelfile")


if __name__ == "__main__":
    main()
