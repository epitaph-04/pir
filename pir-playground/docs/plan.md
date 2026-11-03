# PolicyIR Playground — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Build a TypeScript chat application where users describe policies in natural language, compile them to PolicyIR via our fine-tuned LLM, verify/evaluate via MCP tools, generate test cases, and save validated policies.

**Architecture:** Vercel AI SDK v7 agent with `node-llama-cpp` loading our Qwen3-1.7B GGUF in-process. MCP server exposes `pir_check`, `pir_eval`, `save_policy` tools via stdio. Express serves a minimal chat UI. The agent loop: user describes policy → LLM compiles to PolicyIR → tool validates → user requests tests → LLM generates human-readable scenarios → user confirms → LLM converts to JSON inputs → tool evaluates each → results displayed → policy saved on success.

**Tech Stack:** TypeScript, Vercel AI SDK v7, node-llama-cpp, @modelcontextprotocol/sdk, @ai-sdk/mcp, Express, Zod

**Spec:** User requirement (conversation context)

## Global Constraints

- Node.js >= 22 (required by node-llama-cpp v3)
- TypeScript with ESM (`"type": "module"`)
- Project directory: `pir-playground/` (separate from `pir/`)
- PIR binary path: `../pir/target/release/pir` (relative from project root)
- GGUF model: `../models/pir-compiler-gguf/pir-compiler-merged.Q8_0.gguf`
- All tools execute `pir` binary as child process — no Rust FFI

---

## File Structure

```
pir-playground/
├── package.json
├── tsconfig.json
├── src/
│   ├── server.ts              # Express HTTP server + chat endpoint
│   ├── agent.ts               # AI SDK agent with tools and system prompt
│   ├── model.ts               # node-llama-cpp model loading
│   ├── mcp-server.ts          # MCP server: pir_check, pir_eval, save_policy
│   ├── mcp-client.ts          # MCP client connecting agent to tools
│   ├── tools/
│   │   ├── pir-check.ts       # pir check implementation (child_process)
│   │   ├── pir-eval.ts        # pir eval implementation (child_process)
│   │   └── save-policy.ts     # Write PolicyIR JSON to file
│   └── config.ts              # Paths, model config, constants
├── public/
│   └── index.html             # Chat UI (vanilla HTML/CSS/JS)
├── policies/                  # Saved policy files land here
└── docs/
    ├── plan.md
    └── RESEARCH.md
```

---

### Task 1: Project Scaffold + Config

**Files:**
- Create: `pir-playground/package.json`
- Create: `pir-playground/tsconfig.json`
- Create: `pir-playground/src/config.ts`

**Interfaces:**
- Produces: `PIR_BINARY_PATH`, `GGUF_MODEL_PATH`, `POLICIES_DIR`, `PORT` constants

- [ ] **Step 1: Create package.json**

```json
{
  "name": "pir-playground",
  "version": "1.0.0",
  "type": "module",
  "scripts": {
    "dev": "tsx watch src/server.ts",
    "build": "tsc",
    "start": "node dist/server.js",
    "mcp-server": "tsx src/mcp-server.ts"
  },
  "dependencies": {
    "ai": "^7.0.0",
    "node-llama-cpp": "^3.0.0",
    "@ai-sdk/mcp": "^0.1.0",
    "@modelcontextprotocol/sdk": "^1.0.0",
    "express": "^4.21.0",
    "zod": "^3.23.0"
  },
  "devDependencies": {
    "@types/express": "^4.17.21",
    "@types/node": "^22.0.0",
    "tsx": "^4.19.0",
    "typescript": "^5.6.0"
  }
}
```

- [ ] **Step 2: Create tsconfig.json**

```json
{
  "compilerOptions": {
    "target": "ES2022",
    "module": "ESNext",
    "moduleResolution": "bundler",
    "outDir": "dist",
    "rootDir": "src",
    "strict": true,
    "esModuleInterop": true,
    "resolveJsonModule": true,
    "declaration": true,
    "sourceMap": true,
    "skipLibCheck": true
  },
  "include": ["src"]
}
```

- [ ] **Step 3: Create src/config.ts**

```typescript
import path from "node:path";
import { fileURLToPath } from "node:url";

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const PROJECT_ROOT = path.resolve(__dirname, "..");
const REPO_ROOT = path.resolve(PROJECT_ROOT, "..");

export const config = {
  port: parseInt(process.env.PORT ?? "3000", 10),
  pirBinary: process.env.PIR_BIN ?? path.join(REPO_ROOT, "pir", "target", "release", "pir"),
  modelPath: process.env.MODEL_PATH ?? path.join(REPO_ROOT, "models", "pir-compiler-gguf", "pir-compiler-merged.Q8_0.gguf"),
  policiesDir: process.env.POLICIES_DIR ?? path.join(PROJECT_ROOT, "policies"),
  contextSize: 4096,
  gpuLayers: 99,
} as const;
```

- [ ] **Step 4: Install dependencies**

```bash
cd pir-playground && npm install
```

- [ ] **Step 5: Create policies directory**

```bash
mkdir -p pir-playground/policies
```

---

### Task 2: MCP Tool Implementations

**Files:**
- Create: `pir-playground/src/tools/pir-check.ts`
- Create: `pir-playground/src/tools/pir-eval.ts`
- Create: `pir-playground/src/tools/save-policy.ts`

**Interfaces:**
- Consumes: `config.pirBinary`, `config.policiesDir` from Task 1
- Produces: `runPirCheck(pirJson: string)`, `runPirEval(pirJson: string, inputJson: string)`, `savePolicy(name: string, pirJson: string)` functions

- [ ] **Step 1: Create pir-check.ts**

```typescript
import { execFile } from "node:child_process";
import { promisify } from "node:util";
import { writeFile, unlink } from "node:fs/promises";
import { tmpdir } from "node:os";
import path from "node:path";
import { config } from "../config.js";

const execFileAsync = promisify(execFile);

export interface CheckResult {
  valid: boolean;
  summary: string;
  errors: string[];
}

export async function runPirCheck(pirJson: string): Promise<CheckResult> {
  const tmpPath = path.join(tmpdir(), `pir-check-${Date.now()}.json`);
  try {
    await writeFile(tmpPath, pirJson, "utf-8");
    const { stdout, stderr } = await execFileAsync(config.pirBinary, ["check", tmpPath], {
      timeout: 5000,
    });
    return { valid: true, summary: stdout.trim(), errors: [] };
  } catch (err: any) {
    const stderr = err.stderr ?? err.message ?? String(err);
    return {
      valid: false,
      summary: "Validation failed",
      errors: stderr.split("\n").filter((l: string) => l.trim()),
    };
  } finally {
    await unlink(tmpPath).catch(() => {});
  }
}
```

- [ ] **Step 2: Create pir-eval.ts**

```typescript
import { execFile } from "node:child_process";
import { promisify } from "node:util";
import { writeFile, unlink } from "node:fs/promises";
import { tmpdir } from "node:os";
import path from "node:path";
import { config } from "../config.js";

const execFileAsync = promisify(execFile);

export interface EvalResult {
  decision: unknown;
  denied: boolean;
  violations: string[];
  eval_ns: number;
  error?: string;
}

export async function runPirEval(pirJson: string, inputJson: string): Promise<EvalResult> {
  const policyPath = path.join(tmpdir(), `pir-eval-policy-${Date.now()}.json`);
  try {
    await writeFile(policyPath, pirJson, "utf-8");
    const { stdout } = await execFileAsync(config.pirBinary, ["eval", policyPath, inputJson], {
      timeout: 5000,
    });
    return JSON.parse(stdout);
  } catch (err: any) {
    const stderr = err.stderr ?? err.message ?? String(err);
    return {
      decision: null,
      denied: false,
      violations: [],
      eval_ns: 0,
      error: stderr.trim(),
    };
  } finally {
    await unlink(policyPath).catch(() => {});
  }
}
```

- [ ] **Step 3: Create save-policy.ts**

```typescript
import { writeFile, mkdir } from "node:fs/promises";
import path from "node:path";
import { config } from "../config.js";

export interface SaveResult {
  saved: boolean;
  path: string;
  error?: string;
}

export async function savePolicy(name: string, pirJson: string): Promise<SaveResult> {
  try {
    await mkdir(config.policiesDir, { recursive: true });
    const safeName = name.replace(/[^a-zA-Z0-9._-]/g, "_");
    const filePath = path.join(config.policiesDir, `${safeName}.json`);
    // Pretty-print for readability
    const formatted = JSON.stringify(JSON.parse(pirJson), null, 2);
    await writeFile(filePath, formatted, "utf-8");
    return { saved: true, path: filePath };
  } catch (err: any) {
    return { saved: false, path: "", error: err.message };
  }
}
```

---

### Task 3: MCP Server

**Files:**
- Create: `pir-playground/src/mcp-server.ts`

**Interfaces:**
- Consumes: `runPirCheck`, `runPirEval`, `savePolicy` from Task 2
- Produces: Standalone MCP server process (stdio transport) exposing 3 tools

- [ ] **Step 1: Create mcp-server.ts**

```typescript
import { McpServer } from "@modelcontextprotocol/sdk/server/mcp.js";
import { StdioServerTransport } from "@modelcontextprotocol/sdk/server/stdio.js";
import { z } from "zod";
import { runPirCheck } from "./tools/pir-check.js";
import { runPirEval } from "./tools/pir-eval.js";
import { savePolicy } from "./tools/save-policy.js";

const server = new McpServer({
  name: "pir-tools",
  version: "1.0.0",
});

server.tool(
  "pir_check",
  "Validate a PolicyIR JSON document. Checks JSON syntax, schema structure (package, default, rules, deny), condition kinds, and detects overlapping rules that could produce conflicting values. Run this after compiling a policy to ensure it is correct before evaluation.",
  { policy_json: z.string().describe("The PolicyIR JSON string to validate") },
  async ({ policy_json }) => {
    const result = await runPirCheck(policy_json);
    return {
      content: [{ type: "text", text: JSON.stringify(result, null, 2) }],
    };
  }
);

server.tool(
  "pir_eval",
  "Evaluate a PolicyIR policy against a single input and return the decision. The input must be a JSON object. Returns the decision value (boolean, number, or string), whether the request was denied, violation messages, and evaluation time in nanoseconds.",
  {
    policy_json: z.string().describe("The PolicyIR JSON string"),
    input_json: z.string().describe("The input data as a JSON string"),
  },
  async ({ policy_json, input_json }) => {
    const result = await runPirEval(policy_json, input_json);
    return {
      content: [{ type: "text", text: JSON.stringify(result, null, 2) }],
    };
  }
);

server.tool(
  "save_policy",
  "Save a validated PolicyIR policy to a JSON file in the policies directory. Use the package name as the filename. Only save policies that have passed pir_check validation and all test cases.",
  {
    name: z.string().describe("Filename (without extension) — use the package name"),
    policy_json: z.string().describe("The PolicyIR JSON string to save"),
  },
  async ({ name, policy_json }) => {
    const result = await savePolicy(name, policy_json);
    return {
      content: [{ type: "text", text: JSON.stringify(result, null, 2) }],
    };
  }
);

async function main() {
  const transport = new StdioServerTransport();
  await server.connect(transport);
}

main().catch(console.error);
```

- [ ] **Step 2: Verify MCP server starts**

```bash
cd pir-playground && echo '{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2024-11-05","capabilities":{},"clientInfo":{"name":"test","version":"1.0"}}}' | npx tsx src/mcp-server.ts
```

Should return a JSON-RPC response with server capabilities.

---

### Task 4: Model Loading + Agent

**Files:**
- Create: `pir-playground/src/model.ts`
- Create: `pir-playground/src/agent.ts`

**Interfaces:**
- Consumes: `config.modelPath`, `config.contextSize`, `config.gpuLayers` from Task 1
- Produces: `createAgent()` function returning an agent that can generate responses with tool calling

- [ ] **Step 1: Create model.ts**

```typescript
import { getLlama, LlamaModel, LlamaContext } from "node-llama-cpp";
import { config } from "./config.js";

let llamaInstance: Awaited<ReturnType<typeof getLlama>> | null = null;
let modelInstance: LlamaModel | null = null;

export async function loadModel() {
  if (modelInstance) return modelInstance;

  console.log(`Loading GGUF model from ${config.modelPath}...`);
  const llama = await getLlama();
  llamaInstance = llama;

  modelInstance = await llama.loadModel({ modelPath: config.modelPath });
  console.log(`✓ Model loaded (context: ${config.contextSize})`);
  return modelInstance;
}

export async function createContext() {
  const model = await loadModel();
  return model.createContext({ contextSize: config.contextSize });
}

export { llamaInstance, modelInstance };
```

- [ ] **Step 2: Create agent.ts**

```typescript
import { LlamaChatSession } from "node-llama-cpp";
import { createContext } from "./model.js";
import { runPirCheck } from "./tools/pir-check.js";
import { runPirEval } from "./tools/pir-eval.js";
import { savePolicy } from "./tools/save-policy.js";
import { defineChatSessionFunction } from "node-llama-cpp";

const SYSTEM_PROMPT = `You are a PolicyIR assistant. You help users create, validate, test, and deploy access control policies.

Your workflow:
1. User describes a policy in natural language
2. You compile it to PolicyIR JSON format (package, default, rules, deny)
3. You call pir_check to validate the compiled PolicyIR
4. If the user asks for test cases, you first describe them in plain English for the user to review
5. Once the user confirms, you convert each test to a JSON input object
6. You call pir_eval for each test case with the policy and input
7. You examine results against expected outcomes
8. Once all tests pass, you call save_policy to save the policy file

PolicyIR format:
- package: dotted name (e.g. "auth.rbac")
- default: the fallback value when no rule matches (false, 0, "default", etc.)
- rules: array of {when: [conditions...], value?: override_value}
- deny: array of {when: [conditions...], msg: "violation message"}
- Condition kinds: compare, in, not_in, not, any, all, aggregate, nested, field_compare, exists
- Operators: eq, neq, gt, gte, lt, lte, contains, starts_with, ends_with, matches
- All fields must start with "input."

Always output PolicyIR as compact JSON on one line when calling tools.
When showing PolicyIR to the user, use pretty-printed format for readability.`;

export async function createAgent() {
  const context = await createContext();
  const session = new LlamaChatSession({
    contextSequence: context.getSequence(),
    systemPrompt: SYSTEM_PROMPT,
  });

  const functions = {
    pir_check: defineChatSessionFunction({
      description: "Validate a PolicyIR JSON document for correctness",
      params: {
        type: "object",
        properties: {
          policy_json: { type: "string", description: "PolicyIR JSON string to validate" },
        },
        required: ["policy_json"],
      },
      async handler({ policy_json }) {
        const result = await runPirCheck(policy_json);
        return JSON.stringify(result);
      },
    }),

    pir_eval: defineChatSessionFunction({
      description: "Evaluate a PolicyIR policy against input data and return the decision",
      params: {
        type: "object",
        properties: {
          policy_json: { type: "string", description: "PolicyIR JSON string" },
          input_json: { type: "string", description: "Input data as JSON string" },
        },
        required: ["policy_json", "input_json"],
      },
      async handler({ policy_json, input_json }) {
        const result = await runPirEval(policy_json, input_json);
        return JSON.stringify(result);
      },
    }),

    save_policy: defineChatSessionFunction({
      description: "Save a validated PolicyIR policy to a file",
      params: {
        type: "object",
        properties: {
          name: { type: "string", description: "Filename based on package name" },
          policy_json: { type: "string", description: "PolicyIR JSON to save" },
        },
        required: ["name", "policy_json"],
      },
      async handler({ name, policy_json }) {
        const result = await savePolicy(name, policy_json);
        return JSON.stringify(result);
      },
    }),
  };

  return { session, functions };
}
```

---

### Task 5: Express Server + Chat API

**Files:**
- Create: `pir-playground/src/server.ts`

**Interfaces:**
- Consumes: `createAgent()` from Task 4, `config.port` from Task 1
- Produces: HTTP endpoints: `POST /api/chat`, `GET /`

- [ ] **Step 1: Create server.ts**

```typescript
import express from "express";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { config } from "./config.js";
import { createAgent } from "./agent.js";

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const app = express();

app.use(express.json({ limit: "1mb" }));
app.use(express.static(path.join(__dirname, "..", "public")));

// Load agent at startup
let agentPromise: ReturnType<typeof createAgent> | null = null;

async function getAgent() {
  if (!agentPromise) {
    agentPromise = createAgent();
  }
  return agentPromise;
}

// Chat endpoint
app.post("/api/chat", async (req, res) => {
  try {
    const { message } = req.body;
    if (!message || typeof message !== "string") {
      res.status(400).json({ error: "message is required" });
      return;
    }

    const { session, functions } = await getAgent();
    const response = await session.prompt(message, { functions });

    res.json({ response });
  } catch (err: any) {
    console.error("Chat error:", err);
    res.status(500).json({ error: err.message ?? "Internal error" });
  }
});

// Health check
app.get("/api/health", async (_req, res) => {
  const { session } = await getAgent();
  res.json({ status: "ok", model: config.modelPath });
});

// Start
app.listen(config.port, () => {
  console.log(`\n🚀 PolicyIR Playground running at http://localhost:${config.port}`);
  console.log(`   Model: ${config.modelPath}`);
  console.log(`   PIR binary: ${config.pirBinary}\n`);

  // Eagerly load model
  getAgent().then(() => console.log("✓ Agent ready")).catch(console.error);
});
```

---

### Task 6: Chat UI

**Files:**
- Create: `pir-playground/public/index.html`

**Interfaces:**
- Consumes: `POST /api/chat` from Task 5

- [ ] **Step 1: Create index.html**

A single-file chat UI with:
- Message input + send button
- Chat history display (user messages right-aligned, assistant left-aligned)
- PolicyIR JSON blocks syntax-highlighted
- Tool call indicators (shows when pir_check/pir_eval/save_policy are called)
- Loading spinner during inference
- Auto-scroll to bottom
- Mobile-responsive
- Dark theme

The HTML file should include embedded CSS and JS (no build step needed). The JS sends `POST /api/chat` with `{message}` and displays the `{response}`. Markdown-like formatting for code blocks.

---

### Task 7: Integration Test + Run

- [ ] **Step 1: Build and verify TypeScript compiles**

```bash
cd pir-playground && npx tsc --noEmit
```

- [ ] **Step 2: Start the server**

```bash
cd pir-playground && npm run dev
```

- [ ] **Step 3: Test the full flow via curl**

```bash
# Compile a policy
curl -s http://localhost:3000/api/chat -H 'Content-Type: application/json' \
  -d '{"message": "Package: auth.login\n\nPolicy: Allow login only when the user account is active and the password attempt count is less than 5. Deny if the account is locked."}' | jq .

# Ask for tests
curl -s http://localhost:3000/api/chat -H 'Content-Type: application/json' \
  -d '{"message": "Generate test cases for this policy"}' | jq .

# Confirm and run
curl -s http://localhost:3000/api/chat -H 'Content-Type: application/json' \
  -d '{"message": "Yes, run them"}' | jq .
```

---
