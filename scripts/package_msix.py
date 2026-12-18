"""Package the locked Windows build with the Windows SDK. Never sign or install."""
import argparse
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import tempfile
from xml.dom import minidom
import zipfile

from package_windows import ROOT, DIST, check_cli, collect_notices, digest, graph, hash_file


def sdk_dir():
    base = Path(os.environ["ProgramFiles(x86)"]) / "Windows Kits/10/bin"
    versions = sorted((p for p in base.glob("10.0.*") if re.fullmatch(r"10\.0\.\d+\.\d+", p.name)),
                      key=lambda p: tuple(map(int, p.name.split("."))), reverse=True)
    for folder in versions:
        if all((folder / "x64" / tool).is_file() for tool in ("makeappx.exe", "makepri.exe")):
            return folder / "x64"
    raise SystemExit("Install Windows 11 SDK (MakeAppx and MakePRI).")


def manifest(identity, version):
    doc = minidom.parse(str(ROOT / "packaging/AppxManifest.xml"))
    package = doc.getElementsByTagName("Identity")[0]
    if identity:
        data = json.loads(identity.read_text(encoding="utf-8-sig"))
        for key in ("Name", "Publisher", "DisplayName", "PublisherDisplayName"):
            value = data.get(key)
            if not isinstance(value, str) or not value.strip() or value != value.strip():
                raise SystemExit(f"Provide the Partner Center value for {key}.")
        if data["Name"] == package.getAttribute("Name") or data["Publisher"] == package.getAttribute("Publisher"):
            raise SystemExit("Preview identity cannot be submitted to the Store.")
        if not data["Publisher"].startswith("CN="):
            raise SystemExit("Publisher must be the complete Partner Center distinguished name.")
        for key in ("Name", "Publisher"):
            package.setAttribute(key, data[key])
        for key in ("DisplayName", "PublisherDisplayName"):
            doc.getElementsByTagName(key)[0].firstChild.data = data[key]
        doc.getElementsByTagName("uap:VisualElements")[0].setAttribute("DisplayName", data["DisplayName"])
    version = version or package.getAttribute("Version")
    if (not re.fullmatch(r"[1-9][0-9]{0,4}\.(?:0|[1-9][0-9]{0,4})\.(?:0|[1-9][0-9]{0,4})\.0", version)
            or any(int(n) > 65535 for n in version.split("."))):
        raise SystemExit("Expected a Store version like 1.0.0.0 (major > 0, revision 0).")
    package.setAttribute("Version", version)
    return doc.toxml(encoding="utf-8"), version


def verify(path, stage):
    expected = {p.relative_to(stage).as_posix(): p for p in stage.rglob("*") if p.is_file()}
    with zipfile.ZipFile(path) as archive:
        names = archive.namelist()
        if len(set(names)) != len(names) or set(names) != expected.keys() | {"AppxBlockMap.xml", "[Content_Types].xml"}:
            raise RuntimeError(f"Unexpected MSIX contents: {names}")
        for name, source in expected.items():
            with archive.open(name) as stream:
                if digest(stream) != hash_file(source):
                    raise RuntimeError(f"MSIX verification failed: {name}")


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--identity", type=Path)
    parser.add_argument("--version")
    args = parser.parse_args()
    xml, version = manifest(args.identity, args.version)
    sdk = sdk_dir()
    release, packages = graph()
    check_cli(release / 'arbor-cli.exe')
    mode = "Store" if args.identity else "Preview"
    output = DIST / "msix" / f"ARBOR-{mode}-{version}-x64.msix"
    output.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=output.parent) as tmp:
        work = Path(tmp)
        stage = work / "package"
        stage.mkdir()
        (stage / "AppxManifest.xml").write_bytes(xml)
        subprocess.run([release / "examples/msix_assets.exe", stage / "Assets"], check=True)
        config = work / "config.xml"
        subprocess.run([sdk / "makepri.exe", "createconfig", "/cf", config, "/dq", "ko-KR_scale-100",
                        "/pv", "10.0.0", "/o"], check=True)
        # Keep every scale in the single MSIX instead of generating resource packs.
        pri = minidom.parse(str(config))
        for node in pri.getElementsByTagName("packaging"):
            node.parentNode.removeChild(node)
        config.write_bytes(pri.toxml(encoding="utf-8"))
        subprocess.run([sdk / "makepri.exe", "new", "/pr", stage, "/cf", config,
                        "/of", work / "resources.pri", "/o"], check=True)
        shutil.move(work / "resources.pri", stage / "resources.pri")
        shutil.copyfile(release / "arbor-native.exe", stage / "ARBOR.exe")
        shutil.copyfile(release / "arbor-cli.exe", stage / "arbor-cli.exe")
        collect_notices(stage / "licenses", packages)
        package = work / output.name
        subprocess.run([sdk / "makeappx.exe", "pack", "/d", stage, "/p", package, "/o"], check=True)
        verify(package, stage)
        checksum = hash_file(package)
        os.replace(package, output)
        output.with_suffix(".msix.sha256").write_text(f"{checksum}  {output.name}\n", encoding="ascii")
        print(f"Verified unsigned {mode} package: {output}\nSHA-256 {checksum}")


if __name__ == "__main__":
    main()
