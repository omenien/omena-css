#!/usr/bin/env bash
# Print the active extension version from package.json.
# The legacy TypeScript LSP server has been retired; Rust omena-lsp-server
# versions are synchronized via Cargo workspace metadata.
set -euo pipefail

cd "$(dirname "$0")/.."
VERSION=$(node -p "require('./package.json').version")

echo "Extension version: $VERSION"
