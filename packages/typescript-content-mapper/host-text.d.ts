// Explicit host opt-in. A wildcard type does not prove that a resource exists.
declare module "*" with { type: "text" } {
  const resource: string;
  export default resource;
}
