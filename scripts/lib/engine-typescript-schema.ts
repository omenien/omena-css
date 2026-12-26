import { execFileSync } from "node:child_process";
import { isDeepStrictEqual } from "node:util";
import fs from "node:fs";
import path from "node:path";

// TypeSpec spells a sealed object as unevaluatedProperties: {not: {}}.
// json2ts 17 treats that schema as an open dictionary. Use the equivalent
// boolean false in its input only. Keep the original schemas for wire consumers.
export function typescriptSchemaRenderer(schemaDir: string, repoRoot: string) {
  const input = fs.mkdtempSync(path.join(path.dirname(schemaDir), "typescript-"));
  for (const file of fs.readdirSync(schemaDir)) {
    if (!file.endsWith(".json")) continue;
    const schema: unknown = JSON.parse(fs.readFileSync(path.join(schemaDir, file), "utf8"));
    if (
      schema &&
      typeof schema === "object" &&
      "unevaluatedProperties" in schema &&
      isDeepStrictEqual(schema.unevaluatedProperties, { not: {} })
    ) {
      schema.unevaluatedProperties = false;
    }
    fs.writeFileSync(path.join(input, file), JSON.stringify(schema));
  }
  return (file: string): string =>
    execFileSync(
      "pnpm",
      [
        "exec",
        "json2ts",
        "-i",
        path.join(input, file),
        "--cwd",
        input,
        "--unknownAny",
        "false",
        "--no-additionalProperties",
      ],
      { cwd: repoRoot, encoding: "utf8", maxBuffer: 64 * 1024 * 1024 },
    );
}
