import { writeFile, mkdir } from "fs/promises";
import { join } from "path";
import { config } from "../config";

export interface SaveResult {
  saved: boolean;
  path: string;
  error?: string;
}

export async function savePolicy(name: string, pirJson: string): Promise<SaveResult> {
  try {
    await mkdir(config.policiesDir, { recursive: true });
    const safeName = name.replace(/[^a-zA-Z0-9._-]/g, "_");
    const filePath = join(config.policiesDir, `${safeName}.json`);
    const formatted = JSON.stringify(JSON.parse(pirJson), null, 2);
    await writeFile(filePath, formatted, "utf-8");
    return { saved: true, path: filePath };
  } catch (err: any) {
    return { saved: false, path: "", error: err.message };
  }
}
