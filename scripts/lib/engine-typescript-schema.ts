import { strict as assert } from "node:assert";
import { isDeepStrictEqual } from "node:util";
import fs from "node:fs";
import path from "node:path";
import { compile, type JSONSchema } from "json-schema-to-typescript";

// TypeSpec spells a sealed object as unevaluatedProperties: {not: {}}.
// json2ts 17 reads that schema as an open dictionary. Normalize only this
// exact seal in memory, leaving the wire schemas and typed maps intact.
function normalizeSeals(node: unknown): void {
  if (!node || typeof node !== "object") return;
  if (Array.isArray(node)) {
    node.forEach(normalizeSeals);
    return;
  }
  const schema = node as Record<string, unknown>;
  if (isDeepStrictEqual(schema.unevaluatedProperties, { not: {} })) {
    schema.unevaluatedProperties = false;
  }
  // Visit schemas, never literal data under default, const, examples or enum.
  for (const key of [
    "properties",
    "patternProperties",
    "$defs",
    "definitions",
    "dependentSchemas",
    "dependencies",
  ]) {
    const map = schema[key];
    if (map && typeof map === "object") Object.values(map).forEach(normalizeSeals);
  }
  for (const key of [
    "items",
    "prefixItems",
    "additionalItems",
    "contains",
    "unevaluatedItems",
    "additionalProperties",
    "unevaluatedProperties",
    "propertyNames",
    "oneOf",
    "anyOf",
    "allOf",
    "not",
    "if",
    "then",
    "else",
    "contentSchema",
  ]) {
    normalizeSeals(schema[key]);
  }
}

export function typescriptSchemaRenderer(schemaDir: string) {
  const root = fs.realpathSync(schemaDir);
  const read = (url: string): JSONSchema => {
    assert.equal(path.dirname(url), root, "reference outside emitted schema directory");
    assert.match(path.basename(url), /^[A-Za-z][A-Za-z0-9]*\.json$/u);
    const schema = JSON.parse(fs.readFileSync(url, "utf8"));
    normalizeSeals(schema);
    return schema;
  };
  return (file: string, inline?: JSONSchema) => {
    const input = inline ? structuredClone(inline) : read(path.join(root, file));
    if (inline) normalizeSeals(input);
    return compile(input, file, {
      cwd: root,
      additionalProperties: false,
      unknownAny: false,
      $refOptions: {
        resolve: {
          file: false,
          http: false,
          emitted: {
            order: 1,
            canRead: () => true,
            read: ({ url }: { url: string }) => JSON.stringify(read(url)),
          },
        },
      },
    });
  };
}
