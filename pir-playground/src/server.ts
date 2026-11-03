import { Hono } from "hono";
import { serveStatic } from "hono/bun";
import { config } from "./config";
import { log } from "./logger";
import { createAgent, type AgentInstance } from "./agent";

const app = new Hono();

let agent: AgentInstance | null = null;
let loading = false;

async function getAgent(): Promise<AgentInstance> {
  if (agent) return agent;
  if (loading) {
    while (!agent) await new Promise((r) => setTimeout(r, 500));
    return agent!;
  }
  loading = true;
  agent = await createAgent();
  loading = false;
  return agent;
}

app.post("/api/chat", async (c) => {
  const body = await c.req.json<{ message?: string }>();
  if (!body.message) return c.json({ error: "message is required" }, 400);

  try {
    const a = await getAgent();
    const response = await a.prompt(body.message);
    return c.json({ response });
  } catch (err: any) {
    log.error({ err }, "Chat request failed");
    return c.json({ error: err.message ?? "Internal error" }, 500);
  }
});

app.post("/api/reset", async (c) => {
  if (agent) await agent.reset();
  return c.json({ status: "ok" });
});

app.get("/api/health", (c) => {
  return c.json({
    status: agent ? "ready" : "loading",
    model: config.modelPath,
  });
});

app.use("/*", serveStatic({ root: "./public" }));

log.info({ port: config.port, model: config.modelPath }, "Starting PolicyIR Playground");

getAgent()
  .then(() => log.info("Agent ready"))
  .catch((err) => log.fatal({ err }, "Failed to load agent"));

export default {
  port: config.port,
  fetch: app.fetch,
};
