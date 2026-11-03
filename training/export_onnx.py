"""Export fine-tuned PIR model to ONNX format for high-performance inference.

ONNX models can be loaded by:
  - Rust (via ort / onnxruntime crate)
  - Go (via onnxruntime-go)
  - Python (via onnxruntime)
  - C++ (via onnxruntime C API)

Usage:
    python pir/training/export_onnx.py
    python pir/training/export_onnx.py --model models/pir-compiler-merged --output models/pir-compiler-onnx

Requirements:
    pip install optimum[onnxruntime] onnx onnxruntime
"""

import argparse
import os
import sys


def export_with_optimum(model_dir: str, output_dir: str):
    """Export using Hugging Face Optimum (preferred — handles KV cache, attention, etc.)."""
    from optimum.onnxruntime import ORTModelForCausalLM
    from transformers import AutoTokenizer

    print(f"  Loading model from {model_dir}...")
    model = ORTModelForCausalLM.from_pretrained(
        model_dir,
        export=True,
        provider="CPUExecutionProvider",
    )
    tokenizer = AutoTokenizer.from_pretrained(model_dir)

    print(f"  Saving ONNX model to {output_dir}/...")
    model.save_pretrained(output_dir)
    tokenizer.save_pretrained(output_dir)
    print(f"  ✓ ONNX model saved ({len(os.listdir(output_dir))} files)")


def export_with_torch(model_dir: str, output_dir: str):
    """Fallback: export using torch.onnx.export."""
    import torch
    from transformers import AutoModelForCausalLM, AutoTokenizer

    print(f"  Loading model from {model_dir}...")
    model = AutoModelForCausalLM.from_pretrained(model_dir, torch_dtype=torch.float32)
    tokenizer = AutoTokenizer.from_pretrained(model_dir)
    model.eval()

    # Create dummy input
    dummy = tokenizer(
        "Package: test.example\n\nPolicy: Allow access when the role is admin.",
        return_tensors="pt",
    )
    input_ids = dummy["input_ids"]
    attention_mask = dummy["attention_mask"]

    onnx_path = os.path.join(output_dir, "model.onnx")
    print(f"  Exporting to {onnx_path}...")

    torch.onnx.export(
        model,
        (input_ids, attention_mask),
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
    tokenizer.save_pretrained(output_dir)
    print(f"  ✓ ONNX exported to {onnx_path}")

    # Verify
    try:
        import onnx
        onnx_model = onnx.load(onnx_path)
        onnx.checker.check_model(onnx_model)
        print(f"  ✓ ONNX model verification passed")
    except ImportError:
        print(f"  ⚠ onnx package not installed, skipping verification")
    except Exception as e:
        print(f"  ⚠ ONNX verification warning: {e}")


def main():
    parser = argparse.ArgumentParser(description="Export PIR model to ONNX")
    parser.add_argument("--model", default="models/pir-compiler-merged",
                        help="Path to merged HF model")
    parser.add_argument("--output", default="models/pir-compiler-onnx",
                        help="Output directory for ONNX files")
    parser.add_argument("--method", default="auto",
                        choices=["auto", "optimum", "torch"],
                        help="Export method (auto tries optimum first)")
    args = parser.parse_args()

    os.makedirs(args.output, exist_ok=True)

    print(f"Exporting {args.model} → ONNX")
    print(f"Output: {args.output}")

    if args.method == "torch":
        export_with_torch(args.model, args.output)
    elif args.method == "optimum":
        export_with_optimum(args.model, args.output)
    else:
        # Auto: try optimum first, fall back to torch
        try:
            print("\nMethod: optimum (preferred)")
            export_with_optimum(args.model, args.output)
        except ImportError:
            print("  optimum not installed, falling back to torch.onnx.export")
            print("\nMethod: torch.onnx.export (fallback)")
            export_with_torch(args.model, args.output)
        except Exception as e:
            print(f"  optimum export failed: {e}")
            print("\nMethod: torch.onnx.export (fallback)")
            export_with_torch(args.model, args.output)

    # Summary
    total_size = sum(
        os.path.getsize(os.path.join(args.output, f))
        for f in os.listdir(args.output)
        if os.path.isfile(os.path.join(args.output, f))
    )
    print(f"\n{'='*50}")
    print(f"ONNX export complete!")
    print(f"  Directory: {args.output}/")
    print(f"  Total size: {total_size / 1e6:.1f} MB")
    print(f"{'='*50}")
    print(f"\nUsage in Rust:")
    print(f"  let session = ort::Session::builder()?")
    print(f'      .with_model_from_file("{args.output}/model.onnx")?;')
    print(f"\nUsage in Python:")
    print(f"  import onnxruntime as ort")
    print(f'  session = ort.InferenceSession("{args.output}/model.onnx")')


if __name__ == "__main__":
    main()
