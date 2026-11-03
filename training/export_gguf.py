"""Export fine-tuned PIR model to GGUF format for Ollama / llama.cpp deployment.

Usage:
    python pir/training/export_gguf.py
    python pir/training/export_gguf.py --model models/pir-compiler-merged --quantize Q8_0

After export:
    ollama create pir-compiler -f models/pir-compiler-gguf/Modelfile
    ollama run pir-compiler
"""

import argparse
import os
import subprocess
import sys


def main():
    parser = argparse.ArgumentParser(description="Export PIR model to GGUF")
    parser.add_argument("--model", default="models/pir-compiler-merged",
                        help="Path to merged HF model")
    parser.add_argument("--output", default="models/pir-compiler-gguf",
                        help="Output directory for GGUF files")
    parser.add_argument("--quantize", default="Q4_K_M",
                        choices=["Q4_K_M", "Q4_K_S", "Q5_K_M", "Q8_0", "F16"],
                        help="Quantization type")
    args = parser.parse_args()

    os.makedirs(args.output, exist_ok=True)
    gguf_file = os.path.join(args.output, f"pir-compiler-{args.quantize.lower()}.gguf")

    print(f"Converting {args.model} → GGUF ({args.quantize})")
    print(f"Output: {gguf_file}")

    # Method 1: Use Unsloth (if model was trained with it)
    try:
        print("\nTrying Unsloth export...")
        from unsloth import FastLanguageModel

        model, tokenizer = FastLanguageModel.from_pretrained(
            model_name=args.model,
            max_seq_length=2048,
            load_in_4bit=False,
            dtype=None,
        )
        model.save_pretrained_gguf(
            args.output, tokenizer,
            quantization_method=args.quantize.lower().replace("-", "_"),
        )
        print(f"✓ GGUF exported via Unsloth to {args.output}/")

    except Exception as e:
        print(f"  Unsloth export failed: {e}")

        # Method 2: Use llama.cpp convert script
        llama_convert = os.path.expanduser("~/llama.cpp/convert_hf_to_gguf.py")
        if os.path.exists(llama_convert):
            print("\nUsing llama.cpp converter...")
            subprocess.run([
                sys.executable, llama_convert,
                args.model,
                "--outfile", gguf_file,
                "--outtype", args.quantize.lower(),
            ], check=True)
            print(f"✓ GGUF exported via llama.cpp to {gguf_file}")
        else:
            # Method 3: Use transformers
            print("\nTrying transformers GGUF export...")
            from transformers import AutoModelForCausalLM, AutoTokenizer

            model = AutoModelForCausalLM.from_pretrained(args.model, trust_remote_code=True)
            tokenizer = AutoTokenizer.from_pretrained(args.model, trust_remote_code=True)
            model.save_pretrained(args.output, gguf_file=os.path.basename(gguf_file))
            tokenizer.save_pretrained(args.output)
            print(f"✓ GGUF exported to {args.output}/")

    # Create Modelfile for Ollama
    modelfile_path = os.path.join(args.output, "Modelfile")

    # Find the actual GGUF file
    gguf_files = [f for f in os.listdir(args.output) if f.endswith(".gguf")]
    if gguf_files:
        gguf_abs = os.path.abspath(os.path.join(args.output, gguf_files[0]))
    else:
        gguf_abs = os.path.abspath(gguf_file)

    with open(modelfile_path, "w") as f:
        f.write(f"""FROM {gguf_abs}

SYSTEM \"\"\"You are a PolicyIR compiler. Convert the natural language policy to valid PolicyIR JSON. Write clean, minimal JSON.\"\"\"

PARAMETER temperature 0.1
PARAMETER top_p 0.95
PARAMETER num_predict 512
""")

    print(f"\n✓ Modelfile created at {modelfile_path}")
    print(f"\nDeploy with Ollama:")
    print(f"  ollama create pir-compiler -f {modelfile_path}")
    print(f"  ollama run pir-compiler")


if __name__ == "__main__":
    main()
