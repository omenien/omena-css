// Explicit host opt-in. A wildcard type does not prove that a resource exists.
declare module "*" with { type: "bytes" } {
  const resource: Uint8Array;
  export default resource;
}
