"""Create a self-contained Windows release from an explicit file list.

No document library, diagnostic log or private environment file is packaged.
Only Python's standard library and Cargo metadata from the local build are used.
"""
from __future__ import annotations

import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import zipfile

ROOT = Path(__file__).resolve().parents[1]
DIST = ROOT / "dist"
ARCHIVE = "ARBOR-Native-Windows-x64.zip"
TRIPLE = "x86_64-pc-windows-msvc"
DOCS = [
    "README.md",
    "docs/MCP.md",
    "docs/ARBOR_V3.md",
    "docs/ARBOR_FULL_COLUMN.md",
    "examples/math-v3.arbor",
    "examples/math-v3.arbor.pdf",
    "docs/MSIX.md",
    "docs/검증.md",
    "docs/외부 구성 요소.md",
    "docs/screens/editor.png",
    "docs/screens/fit.png",
    "docs/screens/question.png",
    "docs/screens/equation.png",
    "docs/screens/figure.png",
    "docs/screens/dark.png",
]
NOTICES = {
    "Arita.txt": "templates/fonts/Arita-NOTICE.txt",
    "Pretendard.txt": "ui/pretendard-LICENSE.txt",
    "Lucide.txt": "ui/lucide-react-LICENSE",
    "NotoSansCJKkr.txt": "templates/fonts/NotoSans-LICENSE",
}
MIT_TERMS = """Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE."""


def graph(triple=TRIPLE):
    command = ["cargo", "metadata", "--locked", "--offline", "--format-version", "1",
               "--filter-platform", triple]
    meta = json.loads(subprocess.check_output(command, cwd=ROOT))
    nodes = {n["id"]: n for n in meta["resolve"]["nodes"]}
    pending = [meta["resolve"]["root"]]
    reachable = set()
    while pending:
        key = pending.pop()
        if key in reachable:
            continue
        reachable.add(key)
        for edge in nodes[key]["deps"]:
            if any(k["kind"] is None for k in edge["dep_kinds"]):
                pending.append(edge["pkg"])
    packages = [p for p in meta["packages"] if p["id"] in reachable and p["source"]]
    return Path(meta["target_directory"]) / "release", packages


def collect_notices(target, packages, platform="Windows x64"):
    target.mkdir(parents=True, exist_ok=True)
    for name, source in NOTICES.items():
        shutil.copyfile(ROOT / "assets" / source, target / name)
    # Keep supplier statements verbatim, even when many crates share the same
    # license text. Several workspace crates only ship a manifest SPDX entry.
    blocks = {}
    lines = [f"Rust dependencies, {platform}", "name\tversion\tlicense\trepository\tauthors"]
    for p in sorted(packages, key=lambda k: (k["name"], k["version"])):
        name = p["name"]
        caption = name + " " + p["version"]
        authors = ", ".join(p["authors"])
        lines.append("\t".join([name, p["version"], p["license"] or "", p["repository"] or "", authors]))
        root = Path(p["manifest_path"]).parent
        files = {f for f in root.iterdir() if f.is_file() and
                 f.name.lower().startswith(("license", "licence", "unlicense", "notice", "copyright", "copying"))}
        if p["license_file"]:
            f = root / p["license_file"]
            if f.is_file():
                files.add(f)
        for subdirectory in ("licenses", "LICENSES"):
            if (root / subdirectory).is_dir():
                files.update(f for f in (root / subdirectory).rglob("*") if f.is_file())
        if name == "epaint_default_fonts":
            files.update(root.rglob("*.txt"))
        if not files and p["license"] == "MIT":
            blocks.setdefault(f"Copyright (c) {authors}\n\n{MIT_TERMS}", []).append(caption + " / MIT")
        for file in sorted(files):
            data = file.read_text(encoding="utf-8-sig", errors="replace").strip()
            if data:
                blocks.setdefault(data, []).append(caption + " / " + file.relative_to(root).as_posix())
    (target / "rust-packages.tsv").write_text("\n".join(lines) + "\n", encoding="utf-8")
    with (target / "rust-notices.txt").open("w", encoding="utf-8", newline="\n") as f:
        for content, ids in blocks.items():
            f.write("=" * 80 + "\n")
            f.write("\n".join(ids) + "\n\n" + content + "\n\n")
    return [*NOTICES, "rust-packages.tsv", "rust-notices.txt"]


def digest(source):
    h = hashlib.sha256()
    for buf in iter(lambda: source.read(1024 * 1024), b""):
        h.update(buf)
    return h.hexdigest()


def hash_file(p):
    with p.open("rb") as f:
        return digest(f)


def atomic_copy(source, target):
    target.parent.mkdir(exist_ok=True, parents=True)
    if target.is_file() and hash_file(source) == hash_file(target):
        return
    with tempfile.NamedTemporaryFile(dir=target.parent, delete=False) as f:
        tmp = Path(f.name)
        with source.open("rb") as data:
            shutil.copyfileobj(data, f, length=1024 * 1024)
    try:
        os.replace(tmp, target)
    finally:
        tmp.unlink(missing_ok=True)


def check_cli(cli):
    # Exercise both container types before publishing any portable files.
    samples = [ROOT / "examples/math-v3.arbor", ROOT / "examples/math-v3.arbor.pdf"]
    lines = subprocess.check_output([cli, "check", *samples], cwd=ROOT).splitlines()
    reports = [json.loads(line) for line in lines]
    if len(reports) != len(samples) or not all(
            r.get("ok") and r.get("schema_version") == 3 for r in reports):
        raise RuntimeError("The CLI failed the ARBOR v3 ZIP/PDF check")


def main():
    release, packages = graph()
    if "--notices-only" in sys.argv:
        collect_notices(ROOT / "qa-output" / "licenses", packages)
        print(f"Collected notices for {len(packages)} Rust packages")
        return
    files = {path: ROOT / path for path in DOCS}
    files.update({"ARBOR.exe": release / "arbor-native.exe", "arbor-cli.exe": release / "arbor-cli.exe"})
    for source in files.values():
        if not source.is_file():
            raise SystemExit(f"Missing {source}")
    check_cli(files["arbor-cli.exe"])
    DIST.mkdir(exist_ok=True)
    with tempfile.TemporaryDirectory(dir=DIST) as work:
        stage = Path(work)
        for name in collect_notices(stage / "licenses", packages):
            files["licenses/" + name] = stage / "licenses" / name
        hashes = {name: hash_file(src) for name, src in sorted(files.items())}
        checksum = stage / "SHA256SUMS.txt"
        checksum.write_text("".join(f"{h}  {n}\n" for n, h in hashes.items()), encoding="utf-8")
        files[checksum.name] = checksum
        hashes[checksum.name] = hash_file(checksum)
        with zipfile.ZipFile(stage / ARCHIVE, "w", compression=zipfile.ZIP_DEFLATED, compresslevel=6) as z:
            for name, source in sorted(files.items()):
                z.write(source, arcname=name)
        with zipfile.ZipFile(stage / ARCHIVE, "r") as z:
            if set(z.namelist()) != files.keys():
                raise RuntimeError("Unexpected archive entries")
            for name, h in hashes.items():
                with z.open(name) as f:
                    if digest(f) != h:
                        raise RuntimeError(f"Archive verification failed for {name}")
        for name, source in files.items():
            atomic_copy(source, DIST / name)
            if hash_file(DIST / name) != hashes[name]:
                raise RuntimeError(f"Copy verification failed for {name}")
        os.replace(stage / ARCHIVE, DIST / ARCHIVE)
    h = hash_file(DIST / ARCHIVE)
    (DIST / (ARCHIVE + ".sha256")).write_text(f"{h}  {ARCHIVE}\n", encoding="ascii")
    print(f"{DIST / ARCHIVE}\n{len(files)} files verified, {len(packages)} Rust dependencies, SHA-256 {h}")


if __name__ == "__main__":
    main()
