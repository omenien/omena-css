"""Build the exact TLC revision used for the Tide replay, outside the checkout."""
from hashlib import sha256
from pathlib import Path
from subprocess import run
import argparse
import os
import tempfile
import zipfile

REV = "26dcc43cbc0e548681f88be15b128929cda2c706"
SOURCE = "3879e6868d409935773256d45c07313b951983666275d99f57d62df316440438"
ANT = {
    "ant": "763acda4a69588c9ea8817a952851ff0c2fc4bffa1d081c2565dc407f29d5794",
    "ant-launcher": "5c8551990307a032336d98ddaed549a39a689f07d4d4c6b950601bf22b3d6a1b",
}


def verify(file, expected):
    actual = sha256(file.read_bytes()).hexdigest()
    if actual != expected:
        raise ValueError(f"{file.name} digest mismatch: {actual}, expected {expected}")


def fetch(directory, name, url, digest):
    file = directory / name
    if not file.exists():
        run(["curl", "-fsSL", "--retry", "3", "--proto", "=https",
             "--proto-redir", "=https", "-o", file, url], check=True)
    verify(file, digest)
    return file


def normalize(source, target):
    # Ant stamps timestamps, an ambient user and a sibling jar classpath.
    # Keep all code and resources. Use fixed metadata and no external jars.
    manifest = "META-INF/MANIFEST.MF"
    with zipfile.ZipFile(source) as src, zipfile.ZipFile(target, "x") as dst:
        names = [item.filename for item in src.infolist() if not item.is_dir()]
        if len(set(names)) != len(names) or manifest not in names:
            raise ValueError("unexpected duplicate or missing jar entry")
        dst.writestr(zipfile.ZipInfo(manifest), (
            "Manifest-Version: 1.0\r\nMain-Class: tlc2.TLC\r\n"
            "Implementation-Title: TLA+ Tools\r\n"
            # Preserve the release identity used by TLCGlobals.Version.
            "Build-TimeStamp: 2026-12-26T22:04:36.325Z\r\n"
            "X-Git-Commits-Count: 9132\r\n"
            f"X-Git-Revision: {REV}\r\nX-Git-ShortRevision: {REV[:7]}\r\n\r\n"
        ).encode())
        for name in sorted(set(names) - {manifest}):
            dst.writestr(zipfile.ZipInfo(name), src.read(name))


def build(output, cache):
    archive = fetch(cache, "src.tar.gz",
                    f"https://codeload.github.com/tlaplus/tlaplus/tar.gz/{REV}", SOURCE)
    cp = os.pathsep.join(str(fetch(cache, name + ".jar",
        f"https://repo.maven.apache.org/maven2/org/apache/ant/{name}/1.10.15/{name}-1.10.15.jar",
        digest)) for name, digest in ANT.items())
    with tempfile.TemporaryDirectory(prefix="tide-tlc-") as tmp:
        package = "tlatools/org.lamport.tlatools"
        run(["tar", "xzf", archive, "-C", tmp, "--strip-components=1",
             f"tlaplus-{REV}/{package}"], check=True)
        project = Path(tmp) / package
        java = Path(os.environ["JAVA_HOME"]) / "bin" / "java"
        run([java, "-cp", cp, "org.apache.tools.ant.Main", "-f", "customBuild.xml",
             "compile", "compile-test", "dist"], cwd=project, check=True)
        temp = Path(tmp) / "tla2tools.jar"
        normalize(project / "dist/tla2tools.jar", temp)
        verify(temp, Path(__file__).with_name("tla2tools-rebuilt.sha256").read_text().strip())
        with output.open("xb") as dest:
            dest.write(temp.read_bytes())


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("output", type=Path)
    parser.add_argument("--cache", type=Path)
    args = parser.parse_args()
    with tempfile.TemporaryDirectory(prefix="tide-inputs-") as tmp:
        build(args.output, (args.cache or Path(tmp)).resolve())

