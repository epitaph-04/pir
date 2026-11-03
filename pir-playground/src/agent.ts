import {
  getLlama,
  LlamaChatSession,
  type LlamaModel,
  type LlamaContext,
} from "node-llama-cpp";
import { config } from "./config";
import { log } from "./logger";
import { runPirCheck } from "./tools/pir-check";
import { runPirEval } from "./tools/pir-eval";
import { savePolicy } from "./tools/save-policy";

const SYSTEM_PROMPT = `You are a PolicyIR compiler. Convert natural language policies to PolicyIR JSON.

When given a policy, output the PolicyIR JSON.
When asked for test cases, output a JSON array with test_case, input, and result fields.
When asked to save, output SAVE: package.name`;

let model: LlamaModel | null = null;
let context: LlamaContext | null = null;
let currentPolicy: string | null = null;

async function ensureModel() {
  if (model && context) return { model, context };
  log.info({ modelPath: config.modelPath }, "Loading LLM model");
  const llama = await getLlama();
  model = await llama.loadModel({ modelPath: config.modelPath });
  context = await model.createContext({ contextSize: config.contextSize });
  log.info("Model loaded successfully");
  return { model, context };
}

/** Try JSON.parse. If it fails, try common fixes for model output quirks. */
function tryParseJson(text: string): any | null {
  const trimmed = text.trim();

  // Direct parse
  try { return JSON.parse(trimmed); } catch {}

  // Model outputs concatenated objects: {...},{...} — wrap in array
  if (trimmed.startsWith("{")) {
    try { return JSON.parse(`[${trimmed}]`); } catch {}
  }

  // Model adds extra trailing brackets — trim one char at a time
  let t = trimmed;
  while (t.length > 1 && (t.endsWith("}") || t.endsWith("]"))) {
    t = t.slice(0, -1);
    try { return JSON.parse(t); } catch {}
  }

  return null;
}

function isPolicyIR(obj: any): boolean {
  return obj && typeof obj === "object" && !Array.isArray(obj)
    && "package" in obj && ("rules" in obj || "deny" in obj);
}

function extractTestCases(data: any): Array<{ name: string; input: any; expected?: string }> {
  const items = Array.isArray(data) ? data : [data];
  return items
    .filter((tc: any) => tc.input)
    .map((tc: any, i: number) => ({
      name: tc.test_case || tc.name || `test_${i + 1}`,
      input: tc.input,
      expected: tc.result != null ? String(tc.result) : undefined,
    }));
}

function runTestCases(tests: Array<{ name: string; input: any; expected?: string }>): string {
  if (!currentPolicy) return "\n\n⚠️ No policy loaded. Compile a policy first.";

  const lines: string[] = ["", "---", "**Test Results:**", ""];
  let passed = 0, failed = 0;

  for (const tc of tests) {
    const inputJson = JSON.stringify(tc.input);
    log.info({ test: tc.name }, "Running test case");
    const result = runPirEval(currentPolicy, inputJson);

    if (result.error) {
      lines.push(`⚠️ **${tc.name}** — ERROR: ${result.error}`);
      failed++;
      continue;
    }

    const actual = result.denied ? "denied" : String(result.decision);
    let match = true;
    if (tc.expected) {
      const norm = (s: string) => s.toLowerCase().replace(/[_\s]/g, "");
      match = norm(actual) === norm(tc.expected) || norm(actual).includes(norm(tc.expected)) || norm(tc.expected).includes(norm(actual));
    }

    const status = result.denied ? "DENIED" : `decision: ${JSON.stringify(result.decision)}`;
    let line = `${match ? "✓" : "✗"} **${tc.name}** → ${status}`;
    if (result.violations.length) line += ` | violations: ${result.violations.join(", ")}`;
    if (tc.expected && !match) line += ` | expected: ${tc.expected}`;
    lines.push(line);
    match ? passed++ : failed++;
  }

  lines.push("", `**${passed} passed, ${failed} failed** out of ${tests.length} tests`);
  return lines.join("\n");
}

async function processSave(text: string): Promise<string> {
  if (!currentPolicy) return text;
  const m = text.match(/SAVE:\s*([a-zA-Z0-9._-]+)/);
  if (!m) return text;
  log.info({ name: m[1] }, "Saving policy");
  const result = await savePolicy(m[1], currentPolicy);
  return result.saved
    ? text + `\n\n✓ Policy saved to \`${result.path}\``
    : text + `\n\n✗ Save failed: ${result.error}`;
}

export interface AgentInstance {
  prompt: (message: string) => Promise<string>;
  reset: () => Promise<void>;
}

export async function createAgent(): Promise<AgentInstance> {
  const { context: ctx } = await ensureModel();
  let session = new LlamaChatSession({ contextSequence: ctx!.getSequence(), systemPrompt: SYSTEM_PROMPT });

  return {
    async prompt(message: string) {
      log.debug({ length: message.length }, "Prompt received");

      // If user asks for tests and we have a policy, inject the policy as context
      const isTestRequest = /test\s*case|generate.*test|test.*scenario/i.test(message);
      let enrichedMessage = message;
      if (isTestRequest && currentPolicy) {
        try {
          const policy = JSON.parse(currentPolicy);
          // Build a template showing the field structure
          const fields = new Set<string>();
          const collectFields = (conditions: any[]) => {
            for (const c of conditions) {
              if (c.field) fields.add(c.field.replace("input.", ""));
              if (c.when) collectFields(c.when);
              if (c.conditions) collectFields(c.conditions);
              if (c.where) collectFields(c.where);
              if (c.condition) collectFields([c.condition]);
            }
          };
          for (const r of policy.rules || []) collectFields(r.when || []);
          for (const d of policy.deny || []) collectFields(d.when || []);

          enrichedMessage = `Given this PolicyIR policy:
${currentPolicy}

The input fields are: ${[...fields].join(", ")}

Generate a JSON array of test cases. Each test case must have: test_case (name), input (nested object with the fields above), result (expected output: true/false or the value).

Example format:
[{"test_case":"name","input":{"user":{"role":"admin"},"token":{"scope":"read"}},"result":true}]

${message}`;
        } catch { /* use original message */ }
      }

      const raw = await session.prompt(enrichedMessage);
      let response = raw.replace(/<think>[\s\S]*?<\/think>/g, "").trim();

      const parsed = tryParseJson(response);
      if (parsed) {
        if (isPolicyIR(parsed)) {
          currentPolicy = JSON.stringify(parsed);
          log.info({ package: parsed.package }, "PolicyIR detected");
          const check = runPirCheck(currentPolicy);
          response += `\n\n---\n**Validation:** ${check.valid ? "✓ Valid" : "✗ Invalid"}\n${check.summary}`;
          if (check.errors.length) response += "\n" + check.errors.map((e: string) => `  ${e}`).join("\n");
        } else {
          const tests = extractTestCases(parsed);
          if (tests.length > 0) response += runTestCases(tests);
        }
      }

      response = await processSave(response);
      log.debug({ length: response.length }, "Response generated");
      return response;
    },

    async reset() {
      log.info("Resetting chat session");
      currentPolicy = null;
      session.dispose();
      session = new LlamaChatSession({ contextSequence: ctx!.getSequence(), systemPrompt: SYSTEM_PROMPT });
    },
  };
}
