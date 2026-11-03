import { pir_check } from "pir-wasm";

export interface CheckResult {
  valid: boolean;
  package?: string;
  rules?: number;
  deny?: number;
  conditions?: number;
  warnings: string[];
  errors: string[];
  summary: string;
}

export function runPirCheck(pirJson: string): CheckResult {
  const raw = pir_check(pirJson);
  const result = JSON.parse(raw);

  if (result.error) {
    return { valid: false, warnings: [], errors: [result.error], summary: result.error };
  }

  const summary = result.valid
    ? `✓ package: ${result.package}, rules: ${result.rules} allow / ${result.deny} deny, conditions: ${result.conditions}`
    : `✗ ${result.errors.join("; ")}`;

  return { ...result, summary };
}
