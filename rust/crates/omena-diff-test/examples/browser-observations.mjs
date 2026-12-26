// Run an offline page with a fresh profile. Do not use the user's profile,
// page content, extensions or server. Return only the page's measured result.
import { mkdtempSync, writeFileSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { spawnSync } from "node:child_process";
import { pathToFileURL } from "node:url";

export function browser(fn, payload) {
  const dir = mkdtempSync(join(tmpdir(), "omena-observation-"));
  try {
    const file = join(dir, "observations.html");
    const invoke =
      "(" + fn.toString() + ")(" + JSON.stringify(payload).replaceAll("<", "\\u003c") + ")";
    writeFileSync(
      file,
      "<!doctype html><meta charset=utf-8><meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'none'; script-src 'unsafe-inline'; style-src 'unsafe-inline'\"><body><script>try {const value=" +
        invoke +
        '; document.body.innerHTML="<pre id=out>"+btoa(unescape(encodeURIComponent(JSON.stringify(value))))+"</pre>";}catch(e){document.body.textContent=String(e.stack)}</script>',
    );
    const proc = spawnSync(
      process.env.CHROME_BIN ?? "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
      [
        "--headless=new",
        "--disable-gpu",
        "--disable-dev-shm-usage",
        "--disable-background-networking",
        "--disable-extensions",
        "--disable-sync",
        "--no-first-run",
        "--no-default-browser-check",
        "--user-data-dir=" + dir,
        "--dump-dom",
        pathToFileURL(file).href,
      ],
      { encoding: "utf8", timeout: 180000, maxBuffer: 32 << 20 },
    );
    const found = proc.stdout?.match(/<pre id="out">([A-Za-z0-9+/=]+)<\/pre>/u);
    if (proc.status !== 0 || !found)
      throw new Error(
        String(proc.error ?? proc.status) +
          " " +
          proc.stderr?.slice(-300) +
          " " +
          proc.stdout?.slice(-600),
      );
    return JSON.parse(Buffer.from(found[1], "base64").toString("utf8"));
  } finally {
    rmSync(dir, { force: true, recursive: true });
  }
}
