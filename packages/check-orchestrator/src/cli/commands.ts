export interface PnpmCliCommand {
  readonly executable: string;
  readonly args: readonly string[];
}

export interface PnpmRunCommand extends PnpmCliCommand {
  readonly display: readonly string[];
}

interface PnpmCliCommandOptions {
  readonly platform?: NodeJS.Platform;
  readonly env?: NodeJS.ProcessEnv;
  readonly nodeExecutable?: string;
}

export function pnpmRunCommand(
  scriptName: string,
  extraArgs: readonly string[] = [],
  options: PnpmCliCommandOptions = {},
): PnpmRunCommand {
  const pnpmArgs = ["run", scriptName, ...(extraArgs.length > 0 ? ["--", ...extraArgs] : [])];
  return { ...pnpmCliCommand(pnpmArgs, options), display: ["pnpm", ...pnpmArgs] };
}

export function pnpmCliCommand(
  pnpmArgs: readonly string[],
  options: PnpmCliCommandOptions = {},
): PnpmCliCommand {
  const platform = options.platform ?? process.platform;
  const env = options.env ?? process.env;
  const nodeExecutable = options.nodeExecutable ?? process.execPath;
  const cliPath = env.npm_execpath;
  const windowsShim = platform === "win32" && /\.(?:cmd|bat)$/iu.test(cliPath ?? "");
  if (cliPath && !windowsShim) {
    // Standalone pnpm distributions are native executables, not Node scripts.
    const nodeScript = /\.(?:cjs|mjs|js)$/iu.test(cliPath);
    return {
      executable: nodeScript ? nodeExecutable : cliPath,
      args: nodeScript ? [cliPath, ...pnpmArgs] : pnpmArgs,
    };
  }

  if (platform === "win32") {
    return {
      executable: env.ComSpec ?? "cmd.exe",
      args: ["/d", "/s", "/c", "pnpm", ...pnpmArgs],
    };
  }

  return {
    executable: "pnpm",
    args: pnpmArgs,
  };
}
