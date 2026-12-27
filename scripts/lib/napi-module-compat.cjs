// Appended to the generated loader. Keep serialized callers on the same
// versioned operations. No component of the raw native addon reparses JSON.
// A local addon, an explicit override and a platform package must all
// agree with the loader. A manifest can outlive the file it described.
if (module.exports.nativePackageVersion?.() !== require("./package.json").version) {
  throw new Error("Omena native binary version mismatch");
}
function optionalModuleInput(text) {
  return text == null || text.trim() === "" ? undefined : JSON.parse(text);
}
module.exports.readBundlerSourceRequestsJson = function (text) {
  return JSON.stringify(module.exports.readBundlerSourceRequests(JSON.parse(text)));
};
module.exports.buildTargetWithPassesJson = function (
  path,
  sources,
  target,
  options,
  passes,
  context,
  manifests,
) {
  return JSON.stringify(
    module.exports.buildTargetWithPasses(
      path,
      JSON.parse(sources),
      target,
      optionalModuleInput(options),
      passes,
      optionalModuleInput(context),
      optionalModuleInput(manifests),
    ),
  );
};
for (const operation of ["planModule", "replaceModuleInputs", "queryEntryModule"]) {
  Object.defineProperty(module.exports.Workspace.prototype, operation + "Json", {
    configurable: true,
    writable: true,
    value(text) {
      return JSON.stringify(this[operation](JSON.parse(text)));
    },
  });
}
