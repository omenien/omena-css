// Consumer-side expectations. Keep these independent of the package writer.
export const PLATFORM_PACKAGES = [
  {
    name: "@omena/napi-linux-x64-gnu",
    dir: "napi-linux-x64-gnu",
    nodeFile: "index.linux-x64-gnu.node",
    os: ["linux"],
    cpu: ["x64"],
    libc: ["glibc"],
  },
  {
    name: "@omena/napi-linux-arm64-gnu",
    dir: "napi-linux-arm64-gnu",
    nodeFile: "index.linux-arm64-gnu.node",
    os: ["linux"],
    cpu: ["arm64"],
    libc: ["glibc"],
  },
  {
    name: "@omena/napi-darwin-x64",
    dir: "napi-darwin-x64",
    nodeFile: "index.darwin-x64.node",
    os: ["darwin"],
    cpu: ["x64"],
  },
  {
    name: "@omena/napi-darwin-arm64",
    dir: "napi-darwin-arm64",
    nodeFile: "index.darwin-arm64.node",
    os: ["darwin"],
    cpu: ["arm64"],
  },
  {
    name: "@omena/napi-win32-x64-msvc",
    dir: "napi-win32-x64-msvc",
    nodeFile: "index.win32-x64-msvc.node",
    os: ["win32"],
    cpu: ["x64"],
  },
];

export function currentPlatformPackage(platform = process.platform, arch = process.arch) {
  const matches = PLATFORM_PACKAGES.filter(
    (entry) => entry.os.includes(platform) && entry.cpu.includes(arch),
  );
  if (matches.length !== 1)
    throw new Error(`No unique @omena/napi package mapping for ${platform}-${arch}`);
  return matches[0];
}
