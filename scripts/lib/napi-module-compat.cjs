// Appended to the generated loader. Keep serialized callers on the same
// versioned operations. No component of the raw native addon reparses JSON.
function optionalModuleInput(text) {
  return text == null || text.trim() === "" ? undefined : JSON.parse(text);
}
module.exports.readBundlerSourceRequestsJson = function (text) {
  return JSON.stringify(nativeBinding.readBundlerSourceRequests(JSON.parse(text)));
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
    nativeBinding.buildTargetWithPasses(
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
  Object.defineProperty(nativeBinding.Workspace.prototype, operation + "Json", {
    configurable: true,
    writable: true,
    value(text) {
      return JSON.stringify(this[operation](JSON.parse(text)));
    },
  });
}
