// Explicit host opt-in. A wildcard type does not prove that a resource exists.
declare module "*" with { type: "css" } {
  const resource: CSSStyleSheet;
  export default resource;
}
