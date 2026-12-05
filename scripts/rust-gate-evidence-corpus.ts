export interface RustGateEvidenceEntry {
  readonly label: string;
  readonly argv: readonly string[];
  readonly variants?: readonly string[];
}

export interface RustGateEvidenceVariant {
  readonly label: string;
  readonly env?: Readonly<Record<string, string>>;
}

export const RUST_GATE_EVIDENCE_VARIANTS: readonly RustGateEvidenceVariant[] = [
  {
    label: "tsgo",
    env: {
      OMENA_TYPE_FACT_BACKEND: "tsgo",
      OMENA_TYPECHECK_VARIANT: "tsgo",
    },
  },
] as const;

export const RUST_GATE_EVIDENCE_CORPUS: readonly RustGateEvidenceEntry[] = [
  {
    label: "core-build",
    argv: ["omena-check", "run", "core/build"],
    variants: ["tsgo"],
  },
  {
    label: "lsp-server-smoke",
    argv: ["check:lsp-server-smoke"],
    variants: ["tsgo"],
  },
  {
    label: "eslint-plugin-smoke",
    argv: ["check:eslint-plugin-smoke"],
    variants: ["tsgo"],
  },
  {
    label: "stylelint-plugin-smoke",
    argv: ["check:stylelint-plugin-smoke"],
    variants: ["tsgo"],
  },
  {
    label: "backend-typecheck-smoke",
    argv: ["check:backend-typecheck-smoke"],
    variants: ["tsgo"],
  },
] as const;
