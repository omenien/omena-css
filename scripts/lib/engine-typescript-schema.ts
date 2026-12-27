import { strict as assert } from "node:assert";
import { isDeepStrictEqual } from "node:util";
import fs from "node:fs";
import path from "node:path";
import { compile, type JSONSchema } from "json-schema-to-typescript";

// TypeSpec spells a sealed object as unevaluatedProperties: {not: {}}.
// json2ts 17 reads that schema as an open dictionary. Normalize only this
// exact seal in memory, leaving the wire schemas and typed maps intact.
export function typescriptSchemaRenderer(schemaDir: string) {
  const root = fs.realpathSync(schemaDir);
  const read = (url: string): JSONSchema => {
    assert.equal(path.dirname(url), root, "reference outside emitted schema directory");
    assert.match(path.basename(url), /^[A-Za-z][A-Za-z0-9]*\.json$/u);
    const schema = JSON.parse(fs.readFileSync(url, "utf8"));
    if (isDeepStrictEqual(schema.unevaluatedProperties, { not: {} })) {
      schema.unevaluatedProperties = false;
    }
    return schema;
  };
  return (file: string) =>
    compile(read(path.join(root, file)), file, {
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
}
