import { pir_eval } from "pir-wasm";

export interface EvalResult {
  decision: unknown;
  denied: boolean;
  violations: string[];
  error?: string;
}

export function runPirEval(pirJson: string, inputJson: string): EvalResult {
  const raw = pir_eval(pirJson, inputJson);
  const result = JSON.parse(raw);

  if (result.error) {
    return { decision: null, denied: false, violations: [], error: result.error };
  }

  return result;
}
