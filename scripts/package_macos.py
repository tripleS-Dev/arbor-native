"""Build, test and package a single-architecture ARBOR.app on a Mac."""
from __future__ import annotations

import argparse
import json
import os
from pathlib import Path
import plistlib
import shutil
import subprocess
import sys
import tempfile

from package_windows import DIST, ROOT, check_cli, collect_notices, graph, hash_file

MIN_OS = "12.0"


def run(*args):
    subprocess.run(args, cwd=ROOT, check=True)


def info_plist(version):
    return {
        "CFBundleIdentifier": "kr.arbor.NativeEditor",
        "CFBundleName": "ARBOR",
        "CFBundleExecutable": "ARBOR",
        "CFBundleIconFile": "ARBOR.icns",
        "CFBundlePackageType": "APPL",
        "CFBundleInfoDictionaryVersion": "6.0",
        "CFBundleShortVersionString": version,
        "CFBundleVersion": version,
        "CFBundleDevelopmentRegion": "ko",
        "CFBundleLocalizations": ["ko"],
        "LSMinimumSystemVersion": MIN_OS,
        "LSApplicationCategoryType": "public.app-category.education",
        "NSHighResolutionCapable": True,
        "NSSupportsAutomaticGraphicsSwitching": True,
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--test-gui", action="store_true", help="Check Metal rendering in a desktop session")
    args = parser.parse_args()
    if sys.platform != "darwin":
        raise SystemExit("Run on macOS with Xcode Command Line Tools installed.")
    triple = subprocess.check_output(["rustc", "--print", "host-tuple"], text=True).strip()
    arch = {"aarch64-apple-darwin": "arm64", "x86_64-apple-darwin": "x86_64"}.get(triple)
    if not arch:
        raise SystemExit(f"Unsupported Rust host: {triple}")
    os.environ["MACOSX_DEPLOYMENT_TARGET"] = MIN_OS
    flags = ["--release", "--locked", "--target", triple]
    run("cargo", "build", *flags, "--bins", "--example", "macos_icon")
    run("cargo", "test", *flags, "--lib", "--bins", "--tests")
    metadata = json.loads(subprocess.check_output(
        ["cargo", "metadata", "--locked", "--no-deps", "--format-version", "1"], cwd=ROOT))
    version = next(p["version"] for p in metadata["packages"] if p["name"] == "arbor-native")
    release = Path(metadata["target_directory"]) / triple / "release"
    _, packages = graph(triple)
    DIST.mkdir(exist_ok=True)
    name = f"ARBOR-{version}-macOS-{arch}.dmg"
    with tempfile.TemporaryDirectory(dir=DIST) as tmp:
        work = Path(tmp)
        volume = work / "volume"
        app = volume / "ARBOR.app"
        contents = app / "Contents"
        binaries = contents / "MacOS"
        resources = contents / "Resources"
        binaries.mkdir(parents=True)
        resources.mkdir()
        cli = binaries / "arbor-cli"
        shutil.copy2(release / "arbor-native", binaries / "ARBOR")
        shutil.copy2(release / "arbor-cli", cli)
        (contents / "Info.plist").write_bytes(plistlib.dumps(info_plist(version)))
        run("plutil", "-lint", contents / "Info.plist")
        iconset = work / "ARBOR.iconset"
        run(release / "examples" / "macos_icon", iconset)
        run("iconutil", "-c", "icns", iconset, "-o", resources / "ARBOR.icns")
        collect_notices(resources / "licenses", packages, f"macOS {arch}")
        # Ad hoc signatures for local builds. Sign nested code before sealing the bundle.
        for item in (cli, app):
            run("codesign", "--force", "--sign", "-", item)
        run("codesign", "--verify", "--deep", "--strict", app)
        check_cli(cli)
        if args.test_gui:
            qa = work / "qa"
            subprocess.run([binaries / "ARBOR", "--qa", qa, "editor"], check=True, timeout=90)
            if (qa / "gui.log").exists():
                raise RuntimeError((qa / "gui.log").read_text(encoding="utf-8"))
            if not (qa / "renderer.txt").read_text(encoding="utf-8").startswith("Metal "):
                raise RuntimeError("Expected the Metal renderer")
            run("sips", "-g", "pixelWidth", "-g", "pixelHeight", qa / "editor.png")
        (volume / "Applications").symlink_to("/Applications")
        run("hdiutil", "create", "-volname", "ARBOR", "-srcfolder", volume,
            "-format", "UDZO", "-fs", "HFS+", work / name)
        run("hdiutil", "verify", work / name)
        os.replace(work / name, DIST / name)
    checksum = hash_file(DIST / name)
    (DIST / (name + ".sha256")).write_text(f"{checksum}  {name}\n", encoding="ascii")
    print(f"{DIST / name}\nSHA-256 {checksum}")


if __name__ == "__main__":
    main()
