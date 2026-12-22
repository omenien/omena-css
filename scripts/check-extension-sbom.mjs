import assert from "node:assert/strict";
import { readFileSync } from "node:fs";

const read = (file) => JSON.parse(readFileSync(file, "utf8"));
const root = read(new URL("../package.json", import.meta.url));
const client = read(new URL("../client/package.json", import.meta.url));
const packageName = (c) => (c.group ? `${c.group}/${c.name}` : c.name);

function inventory(file, manifest) {
  const { bomFormat, metadata, components, dependencies } = read(file);
  assert.equal(bomFormat, "CycloneDX");
  assert.equal(packageName(metadata.component), manifest.name);
  assert.equal(metadata.component.version, manifest.version);
  assert.ok(
    metadata.tools.components.some(
      (tool) => `${tool.name}@${tool.version}` === root.packageManager,
    ),
    "Unexpected SBOM generator",
  );
  assert.ok(components.length > 0, "Empty SBOM");
  const byRef = new Map([metadata.component, ...components].map((c) => [c["bom-ref"], c]));
  const edges = new Map(dependencies.map(({ ref, dependsOn }) => [ref, dependsOn ?? []]));
  assert.equal(byRef.size, components.length + 1, "Duplicate component reference");
  assert.equal(edges.size, dependencies.length, "Duplicate dependency reference");
  assert.equal(edges.size, byRef.size, "Incomplete dependency graph");
  const origin = metadata.component["bom-ref"];
  const visited = new Set([origin]);
  for (const ref of visited) {
    assert.ok(ref && byRef.has(ref) && edges.has(ref), `Unknown SBOM reference: ${ref}`);
    for (const child of edges.get(ref)) visited.add(child);
  }
  assert.equal(visited.size, byRef.size, "Unreachable SBOM components");
  const direct = new Set(edges.get(origin).map((ref) => packageName(byRef.get(ref))));
  for (const name of Object.keys(manifest.dependencies ?? {})) {
    assert.ok(direct.has(name), `Missing dependency of ${manifest.name}: ${name}`);
  }
  console.log(`${manifest.name} JavaScript inventory: ${components.length} components`);
  return components;
}

const workspace = inventory(process.argv[2], root);
const production = inventory(process.argv[3], client);
const installed = new Set(workspace.filter((c) => c.scope !== "excluded").map((c) => c.purl));
for (const component of production) {
  assert.notEqual(component.scope, "excluded", "Development dependency in client inventory");
  assert.ok(
    component.purl && installed.has(component.purl),
    `Missing runtime package: ${component.purl}`,
  );
}
