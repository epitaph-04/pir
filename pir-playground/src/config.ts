import { join, resolve, dirname } from "path";
import { fileURLToPath } from "url";

const __dirname = dirname(fileURLToPath(import.meta.url));
const PROJECT_ROOT = resolve(__dirname, "..");
const REPO_ROOT = resolve(PROJECT_ROOT, "..");

export const config = {
  port: parseInt(process.env.PORT ?? "3000", 10),
  modelPath: process.env.MODEL_PATH ?? join(REPO_ROOT, "models", "pir-compiler-gguf", "pir-compiler-merged.Q8_0.gguf"),
  policiesDir: process.env.POLICIES_DIR ?? join(PROJECT_ROOT, "policies"),
  contextSize: 4096,
} as const;
