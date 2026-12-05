import type { InitializeResult } from "vscode-languageserver-protocol/node";

export const COMPLETION_TRIGGER_CHARACTERS = ["'", '"', "`", ",", ".", "$", "@", "-"] as const;

export function buildServerCapabilities(): InitializeResult["capabilities"] {
  return {
    textDocumentSync: 2,
    definitionProvider: true,
    hoverProvider: true,
    colorProvider: true,
    documentLinkProvider: { resolveProvider: false },
    workspaceSymbolProvider: true,
    completionProvider: {
      triggerCharacters: [...COMPLETION_TRIGGER_CHARACTERS],
      resolveProvider: false,
    },
    codeActionProvider: {
      codeActionKinds: ["quickfix", "refactor.extract", "refactor.inline"],
      resolveProvider: false,
    },
    referencesProvider: true,
    codeLensProvider: { resolveProvider: false },
    renameProvider: { prepareProvider: true },
    workspace: {
      workspaceFolders: {
        supported: true,
        changeNotifications: true,
      },
    },
  };
}
