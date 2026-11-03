# TypeScript AI Agent & Local LLM Research

> Research conducted September 2026. Sources linked inline per compliance requirements.

---

## 1. TypeScript AI Agent Frameworks with Tool Calling

### 1.1 Mastra (mastra.ai)

**What it is:** Mastra is a TypeScript-first framework for building AI agents and applications. It provides agents, workflows, memory, tool calling, MCP integration, and observability in one cohesive package. Backed by Y Combinator (W25). ([Source](https://mastra.ai/docs))

**Tool / MCP support:**
- Tools are defined with `createTool()` from `@mastra/core/tools`, using Zod schemas for input/output validation.
- Native MCP support — agents can load tools from remote MCP servers. Mastra connects to MCP servers via stdio, Streamable HTTP, or SSE transports.
- The framework auto-discovers MCP server tools and makes them available to agents alongside local tools.

```typescript
import { createTool } from '@mastra/core/tools';
import { z } from 'zod';

export const pirCheck = createTool({
  id: 'pir-check',
  description: 'Validate PolicyIR JSON against the PIR schema',
  inputSchema: z.object({ pir: z.string() }),
  outputSchema: z.object({ valid: z.boolean(), errors: z.array(z.string()) }),
  execute: async ({ pir }) => { /* ... */ },
});
```

**Local LLM support:**
- Mastra uses the Vercel AI SDK provider system under the hood, so it supports any AI SDK provider.
- Ollama integration via the `ollama-ai-provider` community package or the OpenAI-compatible endpoint (`http://localhost:11434/v1`).
- No direct GGUF/ONNX loading — relies on Ollama or a local server.

**Chat / conversation support:** Built-in agent loop with memory, multi-turn conversations, streaming, and tool execution. Agents have `generate()` and `stream()` methods.

**Install:**
```bash
npm create mastra@latest          # scaffold a project
npm install @mastra/core          # or add to existing project
```

**Maturity:**
- ~25,900 GitHub stars (as of mid-2026). ([Source](https://aiwiki.ai/wiki/mastra))
- ~1.1M+ weekly npm downloads across the @mastra scope.
- Very active — releases weekly. Latest core version: ~1.41.x.
- Production users include Replit, WorkOS, Fireworks.

---

### 1.2 Vercel AI SDK (ai / @ai-sdk)

**What it is:** The leading TypeScript toolkit for building AI-powered applications and agents. Originally focused on streaming chat UIs, it has evolved into a full agent platform. Created by Vercel (same team behind Next.js). ([Source](https://github.com/vercel/ai))

**Tool / MCP support:**
- Tools defined with `tool()` helper using Zod schemas. Passed to `generateText()`, `streamText()`, or `ToolLoopAgent`.
- MCP support via `@ai-sdk/mcp` package — `createMCPClient()` connects to MCP servers and returns tools compatible with the SDK.
- Supports strict tool calling mode for providers that support it.

```typescript
import { generateText, tool } from 'ai';
import { z } from 'zod';

const result = await generateText({
  model: ollama('qwen3:1.7b'),
  tools: {
    pirCheck: tool({
      description: 'Validate PolicyIR',
      inputSchema: z.object({ pir: z.string() }),
      execute: async ({ pir }) => { /* ... */ },
    }),
  },
  stopWhen: isStepCount(5),
  prompt: 'Compile this policy...',
});
```

**Local LLM support:**
- Ollama via community `ollama-ai-provider` package (wraps Ollama's native API).
- OpenAI-compatible provider pointed at `http://localhost:11434/v1` also works.
- Direct GGUF loading via `@lgrammel/llama-cpp-provider` — loads models into Node.js memory via native C++ bindings, no server needed. Supports tool calling and structured output. **macOS only currently.**

**Chat / conversation support:** `useChat()` React hook, `streamText()`, `generateText()`, `ToolLoopAgent` for autonomous multi-step agent loops. AI SDK v7 adds `WorkflowAgent` for durable execution.

**Install:**
```bash
npm install ai @ai-sdk/openai       # core + a provider
npm install @ai-sdk/mcp             # MCP support
npm install ollama-ai-provider      # Ollama provider (community)
```

**Maturity:**
- The most widely adopted TS AI SDK. 57M+ monthly npm downloads as of June 2026. ([Source](https://rywalker.com/research/vercel-ai-sdk))
- AI SDK v7 released June 25, 2026 — major release with ToolLoopAgent, WorkflowAgent, reasoning support.
- Extremely active development by Vercel.

---

### 1.3 LangChain.js (@langchain)

**What it is:** The JavaScript/TypeScript port of the popular Python LangChain framework. Provides standard interfaces for agents, models, chains, embeddings, vector stores, and third-party integrations. ([Source](https://github.com/langchain-ai/langchainjs))

**Tool / MCP support:**
- Tools defined with `tool()` helper or `DynamicStructuredTool` with Zod schemas.
- MCP via `@langchain/mcp-adapters` — `MCPAdapter` connects to MCP servers (stdio, HTTP, SSE) and converts MCP tools into LangChain-compatible tools.
- Tools passed to `createAgent()` for agent loops.

```typescript
import { MCPAdapter } from '@langchain/mcp-adapters';

const adapter = new MCPAdapter({
  pirServer: { command: 'node', args: ['pir-mcp-server.js'] },
});
const tools = await adapter.listTools();
const agent = createAgent({ llm: model, tools });
```

**Local LLM support:**
- Ollama via `@langchain/ollama` package — `ChatOllama` class supports tool calling, structured output, streaming.
- No direct GGUF/ONNX loading — relies on external servers.

**Chat / conversation support:** Chains, agents, `ConversationChain`, message history management. LangGraph for complex agent workflows.

**Install:**
```bash
npm install langchain @langchain/core @langchain/ollama
npm install @langchain/mcp-adapters   # MCP support
```

**Maturity:**
- ~18.3k GitHub stars (langchainjs repo).
- Mature ecosystem, extensive documentation.
- Very active — regular releases.
- Heavier dependency tree than alternatives. More abstractions/complexity.

---

### 1.4 ModelFusion (Deprecated → Merged into Vercel AI SDK)

**Status: Deprecated.** ModelFusion was an independent TypeScript AI library that joined Vercel in 2024 and has been integrated into the Vercel AI SDK since v3.1. The original `modelfusion` npm package is no longer maintained. ([Source](https://github.com/vercel/modelfusion))

The best parts (text generation, structured object generation, tool calls, Ollama integration) were absorbed into the AI SDK's core. **Do not use for new projects — use the Vercel AI SDK instead.**

---

### 1.5 Framework Comparison Table

| Feature | Mastra | Vercel AI SDK | LangChain.js |
|---|---|---|---|
| **Primary focus** | Full agent platform | AI toolkit / agent SDK | Agent chains / LLM apps |
| **Tool calling** | `createTool()` + Zod | `tool()` + Zod | `tool()` + Zod |
| **MCP support** | ✅ Native | ✅ `@ai-sdk/mcp` | ✅ `@langchain/mcp-adapters` |
| **Ollama support** | Via AI SDK providers | Via community provider | `@langchain/ollama` |
| **Direct GGUF loading** | ❌ (via providers) | ✅ `llama-cpp-provider` | ❌ |
| **Streaming** | ✅ | ✅ | ✅ |
| **Agent loop** | Built-in | `ToolLoopAgent` | `createAgent` / LangGraph |
| **Memory** | Built-in | External / manual | Built-in |
| **Observability** | Built-in (Studio) | Via providers | LangSmith |
| **Bundle size** | Medium | Small (core) | Large |
| **GitHub stars** | ~25.9k | ~15k+ (vercel/ai) | ~18.3k |
| **npm downloads/wk** | ~1.1M | ~57M/mo | ~2M+ |
| **TypeScript-first** | ✅ | ✅ | ✅ |

---

## 2. Local LLM Inference Libraries for TypeScript/Node.js

### 2.1 node-llama-cpp

**What it is:** Node.js bindings for llama.cpp that let you run GGUF models directly in-process. Provides a complete TypeScript API for model loading, text generation, function calling, structured output (JSON schema enforcement at the decoding level), and embeddings. ([Source](https://github.com/withcatai/node-llama-cpp))

**How to load a model:**
```typescript
import { getLlama, LlamaChatSession, defineChatSessionFunction } from 'node-llama-cpp';

const llama = await getLlama();
const model = await llama.loadModel({
  modelPath: './models/qwen3-1.7b.Q4_K_M.gguf',
});
const context = await model.createContext();
const session = new LlamaChatSession({
  contextSequence: context.getSequence(),
});
```

**How to run inference with function calling:**
```typescript
const functions = {
  pirCheck: defineChatSessionFunction({
    description: 'Validate PolicyIR JSON',
    params: {
      type: 'object',
      properties: { pir: { type: 'string' } },
    },
    async handler(params) {
      // validate PIR and return result
      return { valid: true, errors: [] };
    },
  }),
};

const response = await session.prompt('Check this policy...', { functions });
```

**Structured output:** Enforces JSON schema at the token generation level using grammar-based constrained decoding. The model is physically unable to produce invalid JSON.

**Key features:**
- Metal (macOS), CUDA (Linux/Windows), Vulkan GPU acceleration
- Pre-built binaries for macOS, Linux, Windows
- Automatic chat wrapper detection per model
- Built-in CLI for quick testing (`npx node-llama-cpp chat`)
- Function calling works even with models not fine-tuned for it (via custom chat wrappers)

**Install:**
```bash
npm install node-llama-cpp
```

**Maturity:**
- v3.21.x (latest release: September 2026). Very actively maintained.
- High star count, active community.
- The most mature Node.js GGUF runtime.

---

### 2.2 @lgrammel/llama-cpp-provider (AI SDK + llama.cpp)

**What it is:** A Vercel AI SDK provider that wraps node-llama-cpp, implementing the `LanguageModelV4` interface. Loads GGUF models directly into Node.js memory — no separate server needed. ([Source](https://github.com/lgrammel/llama-cpp-provider))

**How to use:**
```typescript
import { ToolLoopAgent } from 'ai';
import { llamaCpp } from '@lgrammel/llama-cpp-provider';

const model = llamaCpp({
  modelPath: './models/qwen3-1.7b.Q4_K_M.gguf',
  contextSize: 4096,
  gpuLayers: 99,
});

const agent = new ToolLoopAgent({
  model,
  instructions: 'You are a policy compiler.',
  // tools: { ... }
});
```

**Key features:**
- Tool calling, structured output, reasoning extraction
- Metal GPU acceleration on macOS
- Image inputs for multimodal models
- Memory safety checks

**Limitations:**
- **macOS only** (Apple Silicon + Intel)
- ESM only, Node.js >= 22
- Alpha/experimental status — APIs may change
- Requires CMake + Xcode Command Line Tools

**Install:**
```bash
xcode-select --install && brew install cmake
npm install @lgrammel/llama-cpp-provider
```

---

### 2.3 onnxruntime-node

**What it is:** The official ONNX Runtime package for Node.js. Runs ONNX models with optimized CPU/GPU inference. Primarily designed for traditional ML models (classification, embeddings, etc.), not for autoregressive LLM generation. ([Source](https://onnxruntime.ai/docs/get-started/with-javascript/node.html))

**How to load a model:**
```typescript
import * as ort from 'onnxruntime-node';

const session = await ort.InferenceSession.create('./model.onnx');
const feeds = { input_ids: new ort.Tensor('int64', inputIds, [1, seqLen]) };
const results = await session.run(feeds);
```

**For LLM inference:** You would need to implement the full autoregressive generation loop yourself — tokenization, KV-cache management, sampling, detokenization. There is no built-in chat/generation API. This is what the existing Go codebase in this project already does via CGo bindings.

**Key features:**
- CPU, CUDA, DirectML, CoreML execution providers
- Handles any ONNX model format
- Mature, backed by Microsoft

**Install:**
```bash
npm install onnxruntime-node
```

**Verdict for LLM use:** Possible but requires significant custom code for autoregressive generation. Not recommended when node-llama-cpp exists for GGUF, unless you specifically need ONNX format.

---

### 2.4 ollama npm package

**What it is:** The official JavaScript/TypeScript client library for the Ollama HTTP API. Communicates with a running Ollama server (`ollama serve`) to run inference. ([Source](https://docs.ollama.com/capabilities/tool-calling))

**How to use:**
```typescript
import { Ollama } from 'ollama';

const ollama = new Ollama({ host: 'http://localhost:11434' });

// Simple chat
const response = await ollama.chat({
  model: 'qwen3:1.7b',
  messages: [{ role: 'user', content: 'Hello' }],
});

// Tool calling
const response = await ollama.chat({
  model: 'qwen3:1.7b',
  messages: [{ role: 'user', content: 'Check this policy...' }],
  tools: [{
    type: 'function',
    function: {
      name: 'pir_check',
      description: 'Validate PolicyIR JSON',
      parameters: {
        type: 'object',
        properties: { pir: { type: 'string' } },
        required: ['pir'],
      },
    },
  }],
});

// Structured output with JSON schema
const response = await ollama.chat({
  model: 'qwen3:1.7b',
  messages: [...],
  format: { type: 'object', properties: { ... } }, // JSON Schema
});
```

**Key features:**
- Full tool calling support (single, parallel, multi-turn agent loops)
- Structured output via `format` parameter (JSON Schema)
- Streaming support
- Simple HTTP client — Ollama server handles all inference

**Requirement:** Ollama must be installed and running separately. Models loaded via `ollama pull` or custom Modelfiles.

**Install:**
```bash
npm install ollama
```

---

### 2.5 @mlc-ai/web-llm (WebLLM)

**What it is:** In-browser LLM inference engine using WebGPU for hardware acceleration. Everything runs client-side — no server needed. ([Source](https://github.com/mlc-ai/web-llm))

**Limitations for this project:**
- **Browser-only** — requires WebGPU (not available in Node.js)
- Uses MLC compiled models, not raw GGUF/ONNX
- Not suitable for a Node.js CLI/server tool calling agent

**Verdict:** Not applicable for our use case (Node.js CLI with GGUF models).

---

### 2.6 Inference Library Comparison

| Feature | node-llama-cpp | llama-cpp-provider | onnxruntime-node | ollama (npm) | web-llm |
|---|---|---|---|---|---|
| **Model format** | GGUF | GGUF (via node-llama-cpp) | ONNX | Any (via Ollama) | MLC compiled |
| **Runtime** | In-process (native) | In-process (native) | In-process (native) | HTTP to server | Browser (WebGPU) |
| **Node.js** | ✅ | ✅ (macOS only) | ✅ | ✅ | ❌ |
| **Tool calling** | ✅ (built-in) | ✅ (via AI SDK) | ❌ (manual) | ✅ (via Ollama) | Limited |
| **Structured output** | ✅ (grammar-level) | ✅ (via AI SDK) | ❌ (manual) | ✅ (JSON schema) | Limited |
| **GPU support** | Metal/CUDA/Vulkan | Metal | CUDA/DirectML/CoreML | Via Ollama | WebGPU |
| **Custom GGUF** | ✅ Direct path | ✅ Direct path | N/A | Via Modelfile | N/A |
| **Separate server** | ❌ Not needed | ❌ Not needed | ❌ Not needed | ✅ Required | ❌ Not needed |
| **Chat API** | ✅ LlamaChatSession | ✅ AI SDK API | ❌ Manual | ✅ Built-in | ✅ Built-in |

---

## 3. MCP (Model Context Protocol) Tool Integration

### 3.1 How MCP Tools Work

MCP is an open protocol (specification reached GA in July 2026) that standardizes how applications expose tools, resources, and prompts to language models. Key concepts: ([Source](https://modelcontextprotocol.io/specification/2025-06-18/server/tools))

- **Server** exposes tools via `tools/list` and `tools/call` JSON-RPC methods
- **Client** discovers available tools, presents them to the LLM, and routes tool calls back to the server
- **Tools** have a `name`, `description`, `inputSchema` (JSON Schema), and optional `outputSchema`
- **Transports:** stdio (local process), Streamable HTTP, SSE (legacy)

### 3.2 Defining Custom MCP Tools in TypeScript

Using the official `@modelcontextprotocol/sdk` package:

```typescript
import { McpServer } from '@modelcontextprotocol/sdk/server/mcp.js';
import { StdioServerTransport } from '@modelcontextprotocol/sdk/server/stdio.js';
import { z } from 'zod';

const server = new McpServer({
  name: 'pir-tools',
  version: '1.0.0',
});

// Define a tool
server.tool(
  'pir_check',
  'Validate PolicyIR JSON against the schema',
  { pir: z.string().describe('PolicyIR JSON string') },
  async ({ pir }) => {
    // Run validation logic
    const result = validatePIR(JSON.parse(pir));
    return {
      content: [{ type: 'text', text: JSON.stringify(result) }],
    };
  }
);

server.tool(
  'pir_eval',
  'Evaluate a PolicyIR policy against input data',
  {
    pir: z.string().describe('PolicyIR JSON'),
    input: z.string().describe('Input data JSON'),
  },
  async ({ pir, input }) => {
    const result = evaluatePIR(JSON.parse(pir), JSON.parse(input));
    return {
      content: [{ type: 'text', text: JSON.stringify(result) }],
    };
  }
);

server.tool(
  'save_policy',
  'Save a compiled policy to a .rego file',
  {
    filename: z.string(),
    content: z.string(),
  },
  async ({ filename, content }) => {
    await fs.writeFile(filename, content);
    return {
      content: [{ type: 'text', text: `Saved to ${filename}` }],
    };
  }
);

// Start server
const transport = new StdioServerTransport();
await server.connect(transport);
```

**Install:**
```bash
npm install @modelcontextprotocol/sdk
```

### 3.3 Framework MCP Support Matrix

| Framework | MCP Package | Client | Server | Native? |
|---|---|---|---|---|
| **Vercel AI SDK** | `@ai-sdk/mcp` | ✅ `createMCPClient()` | ❌ | ✅ First-party |
| **Mastra** | Built into `@mastra/core` | ✅ Agent-level config | ❌ | ✅ Native |
| **LangChain.js** | `@langchain/mcp-adapters` | ✅ `MCPAdapter` | ❌ | ✅ First-party |
| **MCP SDK** | `@modelcontextprotocol/sdk` | ✅ | ✅ | N/A (the protocol) |

All three major frameworks can **consume** MCP tools. To **define** MCP tools, use the official `@modelcontextprotocol/sdk` to create an MCP server, then connect any framework to it.

### 3.4 Architecture Pattern

```
┌─────────────────────────────────────────────────────┐
│  TypeScript Agent (Mastra / AI SDK / LangChain.js)  │
│                                                     │
│  Agent ←→ LLM (Ollama / node-llama-cpp)             │
│    │                                                │
│    └── MCP Client ←──stdio──→ MCP Server            │
│                              (pir-tools)            │
│                                │                    │
│                     ┌──────────┼──────────┐         │
│                     │          │          │         │
│                  pir_check  pir_eval  save_policy   │
└─────────────────────────────────────────────────────┘
```

---

## 4. Recommendation

### Requirements Recap
- Load a fine-tuned **Qwen3-1.7B GGUF** model for NL → PolicyIR compilation
- Chat interface with **tool calling**
- **MCP tools** for: `pir_check`, `pir_eval`, `save_policy`
- Must work **locally** (no cloud APIs)
- **TypeScript**

### Recommended Stack

#### Option A (Recommended): Vercel AI SDK + node-llama-cpp + MCP SDK

```
Framework:    Vercel AI SDK (ai v7)
Inference:    node-llama-cpp (direct GGUF loading, in-process)
  or via:     @lgrammel/llama-cpp-provider (AI SDK integration)
  fallback:   Ollama + ollama-ai-provider (if cross-platform needed)
MCP Server:   @modelcontextprotocol/sdk (for pir tools)
MCP Client:   @ai-sdk/mcp (to connect agent to pir tools)
```

**Why this combination:**

1. **node-llama-cpp is the best GGUF runtime for Node.js.** It loads your custom Qwen3-1.7B GGUF directly into memory, enforces JSON output schemas at the grammar level (critical for reliable PolicyIR generation), and has built-in function calling support. No external server needed.

2. **@lgrammel/llama-cpp-provider bridges node-llama-cpp to the AI SDK,** giving you `ToolLoopAgent` for the agent loop, tool calling, and structured output — all with a local GGUF model. One caveat: it's macOS-only and experimental.

3. **Vercel AI SDK is the most adopted and best-maintained toolkit.** 57M+ monthly downloads, active development, excellent TypeScript types. The `ToolLoopAgent` handles the full reason-act-observe loop. MCP support is built-in.

4. **MCP SDK for tool definitions** is the standard way to define tools. Your `pir_check`, `pir_eval`, and `save_policy` tools become a standalone MCP server that any MCP-compatible client can consume — not just your agent.

**Concrete architecture:**

```typescript
// 1. MCP Server (pir-mcp-server.ts) — standalone process
import { McpServer } from '@modelcontextprotocol/sdk/server/mcp.js';
// Define pir_check, pir_eval, save_policy tools

// 2. Agent (agent.ts)
import { ToolLoopAgent } from 'ai';
import { llamaCpp } from '@lgrammel/llama-cpp-provider';
import { createMCPClient } from '@ai-sdk/mcp';

const model = llamaCpp({
  modelPath: './models/qwen3-1.7b-pir-compiler.Q4_K_M.gguf',
  contextSize: 4096,
});

const mcpClient = await createMCPClient({
  transport: { type: 'stdio', command: 'node', args: ['pir-mcp-server.js'] },
});

const agent = new ToolLoopAgent({
  model,
  instructions: 'You compile natural language policies into PolicyIR...',
  tools: await mcpClient.tools(),
});

const result = await agent.generateText({
  prompt: 'Allow read access to /api/users for admin role',
});
```

#### Option B (Simpler, Cross-Platform): Vercel AI SDK + Ollama

If macOS-only is unacceptable or you want simpler setup:

```
Framework:    Vercel AI SDK (ai v7)
Inference:    Ollama (local server) + ollama-ai-provider
MCP Server:   @modelcontextprotocol/sdk
MCP Client:   @ai-sdk/mcp
```

**Trade-offs vs Option A:**
- ✅ Cross-platform (macOS, Linux, Windows)
- ✅ Simpler setup — no C++ compilation
- ✅ Ollama handles model management, GPU offloading
- ❌ Requires Ollama to be installed and running separately
- ❌ HTTP overhead (minor for this use case)
- ❌ Custom GGUF requires creating a Modelfile and `ollama create`
- ❌ Structured output less strict than grammar-level enforcement

#### Option C: Mastra (if you want a full platform)

If you want built-in memory, observability (Mastra Studio), and a complete agent platform:

```
Framework:    Mastra (@mastra/core)
Inference:    Ollama (via AI SDK ollama provider)
MCP Server:   @modelcontextprotocol/sdk
MCP Client:   Built into Mastra agents
```

**Trade-offs:**
- ✅ Most batteries-included option
- ✅ Mastra Studio for debugging agent behavior
- ✅ Built-in memory for multi-turn conversations
- ❌ Heavier dependency — may be overkill for a focused tool
- ❌ Still requires Ollama for local inference (same as Option B)
- ❌ Mastra is newer and the API surface is still evolving

### Final Verdict

**Go with Option A (AI SDK + node-llama-cpp + MCP SDK)** for the tightest integration:

| Requirement | Solution |
|---|---|
| Load fine-tuned Qwen3-1.7B GGUF | `node-llama-cpp` / `@lgrammel/llama-cpp-provider` |
| Chat with tool calling | `ToolLoopAgent` from AI SDK v7 |
| MCP tools (pir_check, pir_eval, save_policy) | `@modelcontextprotocol/sdk` server + `@ai-sdk/mcp` client |
| Local only, no cloud | ✅ Everything in-process or local stdio |
| TypeScript | ✅ Full TypeScript throughout |
| Structured PolicyIR output | Grammar-level JSON schema enforcement via node-llama-cpp |

The grammar-level structured output is the killer feature. When your fine-tuned model generates PolicyIR, node-llama-cpp can guarantee the output conforms to your JSON schema — the model literally cannot produce malformed PolicyIR. This is significantly more reliable than prompt-based or post-hoc validation approaches.

**If cross-platform is essential,** fall back to Option B (Ollama) for inference while keeping the same AI SDK + MCP architecture for the agent and tools layer.

---

## Appendix: Package Install Summary

```bash
# Core framework
npm install ai                           # Vercel AI SDK v7

# Local GGUF inference (Option A — macOS)
npm install node-llama-cpp               # Direct GGUF runtime
npm install @lgrammel/llama-cpp-provider # AI SDK bridge

# Local inference (Option B — cross-platform)
npm install ollama-ai-provider           # AI SDK Ollama provider

# MCP tools
npm install @modelcontextprotocol/sdk    # MCP server/client SDK
npm install @ai-sdk/mcp                  # AI SDK MCP client

# Schemas
npm install zod                          # Schema definitions
```
