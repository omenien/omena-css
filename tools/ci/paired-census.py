"""Run the same census with one or two lanes on an isolated Linux runner."""
import hashlib
import json
import os
from pathlib import Path
import re
import resource
import shutil
import subprocess
import tempfile
import time


def require(ok, reason):
    if not ok:
        raise ValueError(reason)


def observed_output(command):
    """Compare actual assertions, diagnostics (including all spans) and doctest failures."""
    stdout, stderr = command["stdout"], command["stderr"]
    if command["argv"][0] != "cargo":
        # The executor has already replaced worker-specific paths.
        return stdout, stderr
    # Ignore Cargo progress, never a diagnostic. Parallel builds can emit the
    # waiting notice even with identical rustc output and return code.
    messages = sorted(line for line in stderr.splitlines()
                      if not re.match(r"^ +(Checking|Compiling|Blocking|Finished|Downloading|Downloaded|Updating) ", line)
                      and line != "warning: build failed, waiting for other jobs to finish...")
    if "--message-format=json" in command["argv"]:
        # Artifact and build-script records include target paths and freshness.
        # Preserve multiplicity, children, source, spans, error codes and text.
        diagnostics = []
        for event in map(json.loads, stdout.splitlines()):
            if event["reason"] not in {"compiler-artifact", "build-script-executed"}:
                diagnostics.append(json.dumps(event, sort_keys=True))
        return sorted(diagnostics), messages
    require(command["argv"][1] == "test", "unrecognized Cargo stream")
    return sorted(re.sub(r"(?<= )\d+(?:\.\d+)?s(?=;|$)", "<duration>", line)
                  if line.startswith(("test result: ", "all doctests ran ")) else line
                  for line in stdout.splitlines()), messages


def semantic(value):
    # Keep input membership, population, argv, compiler, exit and exact
    # diagnostics checked by the executor. Archive the raw streams separately.
    if isinstance(value, dict):
        return {k: semantic(v) for k, v in value.items() if k not in {
            "executionId", "timing", "wallMs", "measurement", "stdout", "stderr"
        }}
    return [semantic(x) for x in value] if isinstance(value, list) else value


def compare(receipt, head, lanes, seen):
    require(receipt["product"] == "rust.census-instrument-s0-receipt" and
            receipt["prepared"]["head"] == head, "unexpected checkout")
    meter = receipt["measurement"]
    require(meter["jobs"] == lanes, "unexpected scheduling")
    controls, rows = receipt["controls"], receipt["rows"]
    n = receipt["bindingRowCount"]
    require(n >= 25 and len(controls) >= 59 and len(rows) == 2 * n and
            receipt["cleanReplayCount"] == receipt["executedRowCount"] == n and
            receipt["executionReceiptCount"] == len(rows), "incomplete census")
    keys = [(c["id"], 0) for c in controls] + [(r["rowId"], r["replay"]) for r in rows]
    phases = [(p["id"], p["replay"]) for p in meter["phases"]]
    require(len(set(keys)) == len(keys) and sorted(keys) == sorted(phases), "phase coverage")
    ids = {r["rowId"] for r in rows}
    require(len(ids) == n and all((k, j) in keys for k in ids for j in (1, 2)), "replay coverage")
    require(len(meter["commands"]) >= 150, "missing commands")
    for command in meter["commands"]:
        key = command["executionId"]
        require(key and key not in seen and command["maxRssBytes"] > 0 and
                command["cpuSeconds"] >= 0, "duplicate or unmeasured command")
        seen.add(key)
    precision = receipt["authorityValidation"]["precision"]["command"]
    for stream in ("stdout", "stderr"):
        require(hashlib.sha256(precision[stream].encode()).hexdigest() == precision[stream + "Sha256"],
                "precision preflight output mismatch")
    projection = semantic(receipt)
    projection["observations"] = [observed_output(row["command"]) for row in controls + rows]
    return hashlib.sha256(json.dumps(projection, sort_keys=True).encode()).hexdigest()


def linux_sample():
    mem = {k: int(v.split()[0]) * 1024 for k, v in
           (line.split(":") for line in Path("/proc/meminfo").read_text().splitlines())}
    swap = {k: int(v) for k, v in (line.split() for line in
            Path("/proc/vmstat").read_text().splitlines()) if k in {"pswpin", "pswpout"}}
    # Sample the entire process group, including grandchildren and compilers.
    rss = {}
    for stat in Path("/proc").glob("[0-9]*/stat"):
        try:
            fields = stat.read_text().rsplit(")", 1)[1].split()
            group = int(fields[2])
            rss[group] = rss.get(group, 0) + int(fields[21]) * os.sysconf("SC_PAGE_SIZE")
        except (OSError, IndexError):
            continue
    return mem, swap, rss


def measure(root, path, lanes, entry):
    # Each pair has a new Cargo target with the same absolute path. A cache
    # hit elsewhere on the machine is not a cold compilation measurement.
    env = dict(os.environ, CARGO_TARGET_DIR=str(root / "target"), RUSTC_WRAPPER="",
               RUSTC_WORKSPACE_WRAPPER="", CARGO_INCREMENTAL="0")
    cmd = ["node", "--import", "tsx", "scripts/check-rust-census-instrument-s0.ts",
           "--jobs", str(lanes), "--write", str(path)]
    mem, start_swap, _ = linux_sample()
    entry.update(memory=mem["MemTotal"], available=mem["MemAvailable"], peakRss=0,
                 minDisk=shutil.disk_usage(root).free, samples=0, swapBefore=start_swap)
    before = resource.getrusage(resource.RUSAGE_CHILDREN)
    start = time.monotonic()
    with subprocess.Popen(cmd, env=env, start_new_session=True) as process:
        while process.poll() is None:
            mem, _, rss = linux_sample()
            entry.update(samples=entry["samples"] + 1,
                         peakRss=max(entry["peakRss"], rss.get(process.pid, 0)),
                         minDisk=min(entry["minDisk"], shutil.disk_usage(root).free))
            time.sleep(0.4)
    after = resource.getrusage(resource.RUSAGE_CHILDREN)
    entry.update(exit=process.returncode, wall=time.monotonic() - start,
                 cpu=after.ru_utime + after.ru_stime - before.ru_utime - before.ru_stime,
                 swapAfter=linux_sample()[1])
    require(process.returncode == 0, "census execution failed")
    require(entry["samples"] > 1 and entry["peakRss"] > 0 and entry["cpu"] > 0, "no resource data")


def main():
    head = subprocess.check_output(["git", "rev-parse", "HEAD"], text=True).strip()
    hosted = os.environ.get("GITHUB_ACTIONS") == "true"
    if hosted:
        require(head == os.getenv("GITHUB_SHA"), "unexpected workflow checkout")
        require(all(os.getenv(key) for key in ("GITHUB_RUN_ID", "GITHUB_RUN_ATTEMPT", "ImageVersion")),
                "incomplete hosted runner identity")
    result = dict(head=head, hosted=hosted, run=os.getenv("GITHUB_RUN_ID") if hosted else None,
                  attempt=os.getenv("GITHUB_RUN_ATTEMPT") if hosted else None,
                  image=os.getenv("ImageVersion") if hosted else os.uname().release,
                  cpus=len(os.sched_getaffinity(0)), samples=[])
    output = Path(".omena-ci")
    output.mkdir(exist_ok=True)
    seen = set()
    with tempfile.TemporaryDirectory(prefix="census-pair-") as private:
        root = Path(private)
        # The first invocation of the precision checker otherwise also fetches
        # transitive metadata. Keep the registry warm for *all* schedules.
        # No compilation or Cargo target reuse is permitted in this step.
        start = time.monotonic()
        metadata = subprocess.run(
            ["cargo", "metadata", "--locked", "--all-features", "--format-version", "1",
             "--manifest-path", "rust/Cargo.toml"],
            env=dict(os.environ, CARGO_TARGET_DIR=str(root / "target")),
            check=True, stdout=subprocess.PIPE,
        )
        result["metadata"] = dict(wall=time.monotonic() - start,
                                  sha256=hashlib.sha256(metadata.stdout).hexdigest())
        del metadata
        for lanes in (1, 2):
            for state in ("cold", "warm"):
                entry = dict(state=state, lanes=lanes)
                result["samples"].append(entry)
                name = output / f"paired-{lanes}-{state}.json"
                try:
                    require((root / "target").exists() == (state == "warm"), "wrong cache state")
                    require(not name.exists(), "previous receipt exists")
                    measure(root, name, lanes, entry)
                    entry["semantic"] = compare(json.loads(name.read_bytes()), head, lanes, seen)
                    require(entry["semantic"] == result["samples"][0]["semantic"], "census drift")
                    print(json.dumps(entry), flush=True)
                finally:
                    (output / "paired-measurements.json").write_text(json.dumps(result, indent=2))
            shutil.rmtree(root / "target")
    # The measured concurrent run already exercised the entire scheduled suite.
    # Preserve the canonical receipt only after all four checks agreed.
    with (output / "census-instrument-receipt.json").open("xb") as receipt:
        receipt.write((output / "paired-2-warm.json").read_bytes())


if __name__ == "__main__":
    main()
