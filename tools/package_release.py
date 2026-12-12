"""Package the portable Windows release of Bamboo Fist and verify the result.

Usage (from the repository root, after `cargo build --profile dist --target x86_64-pc-windows-gnu`):
    python3 tools/package_release.py [--out release]

Produces:
    <out>/BambooFist-Windows-x64.zip   the playable game: BambooFist.exe, Play.bat, assets/, LICENSES/, README.md
    <out>/BambooFist-project-source.zip  the whole project as committed (git archive of HEAD)

The game ZIP is then extracted into a fresh temporary folder and checked: every file Play.bat
requires is present, every asset matches LICENSES/asset_manifest.json byte for byte, Play.bat has
CRLF line endings and the exe is a PE32+ image. A failed check exits with code 1.
"""

import argparse
import hashlib
import json
import os
import shutil
import subprocess
import sys
import tempfile
import zipfile

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
EXE = os.path.join(ROOT, "game/target/x86_64-pc-windows-gnu/dist/bamboo_fist.exe")
TOP = "BambooFist"  # folder name inside the ZIP


def sha256(path):
    h = hashlib.sha256()
    with open(path, "rb") as f:
        for block in iter(lambda: f.read(1 << 20), b""):
            h.update(block)
    return h.hexdigest()


def stage(build):
    """Lay the release folder out in <build>/BambooFist."""
    dst = os.path.join(build, TOP)
    shutil.rmtree(dst, ignore_errors=True)
    os.makedirs(dst)
    shutil.copy2(EXE, os.path.join(dst, "BambooFist.exe"))
    bat = open(os.path.join(ROOT, "game/dist_files/Play.bat"), "rb").read().replace(b"\r\n", b"\n")
    open(os.path.join(dst, "Play.bat"), "wb").write(bat.replace(b"\n", b"\r\n"))
    shutil.copy2(os.path.join(ROOT, "README.md"), os.path.join(dst, "README.md"))
    shutil.copytree(os.path.join(ROOT, "game/assets"), os.path.join(dst, "assets"))
    shutil.copytree(os.path.join(ROOT, "LICENSES"), os.path.join(dst, "LICENSES"))
    return dst


def write_zip(folder, zpath):
    if os.path.exists(zpath):
        os.remove(zpath)
    base = os.path.dirname(folder)
    with zipfile.ZipFile(zpath, "w", zipfile.ZIP_DEFLATED, compresslevel=9) as z:
        for dp, dns, fs in os.walk(folder):
            dns.sort()
            for f in sorted(fs):
                p = os.path.join(dp, f)
                z.write(p, os.path.relpath(p, base).replace(os.sep, "/"))


def required_from_bat():
    """The asset paths Play.bat checks before launching."""
    out = []
    for line in open(os.path.join(ROOT, "game/dist_files/Play.bat"), encoding="utf-8"):
        s = line.strip()
        if s.startswith('"assets\\'):
            out.append(s.strip('"').replace("\\", "/"))
    return out


def verify(zpath):
    errors = []
    tmp = tempfile.mkdtemp(prefix="bf_verify_")
    try:
        with zipfile.ZipFile(zpath) as z:
            bad = z.testzip()
            if bad:
                errors.append(f"corrupt member in zip: {bad}")
            z.extractall(tmp)
        root = os.path.join(tmp, TOP)
        for rel in ["BambooFist.exe", "Play.bat", "README.md", "LICENSES/ASSET_MANIFEST.md"] + required_from_bat():
            if not os.path.isfile(os.path.join(root, rel)):
                errors.append(f"missing: {rel}")
        with open(os.path.join(root, "BambooFist.exe"), "rb") as f:
            head = f.read(4096)
        pe = int.from_bytes(head[0x3C:0x40], "little")
        if head[:2] != b"MZ" or head[pe:pe + 4] != b"PE\0\0" or head[pe + 24:pe + 26] != b"\x0b\x02":
            errors.append("BambooFist.exe is not a PE32+ executable")
        bat = open(os.path.join(root, "Play.bat"), "rb").read()
        if bat.count(b"\n") != bat.count(b"\r\n"):
            errors.append("Play.bat does not use CRLF line endings throughout")
        manifest = json.load(open(os.path.join(root, "LICENSES/asset_manifest.json")))
        listed = set()
        for row in manifest["files"]:
            listed.add(row["file"])
            p = os.path.join(root, row["file"])
            if not os.path.isfile(p):
                errors.append(f"manifest file missing: {row['file']}")
            elif sha256(p) != row["sha256"]:
                errors.append(f"hash mismatch: {row['file']}")
        on_disk = set()
        for dp, _, fs in os.walk(os.path.join(root, "assets")):
            for f in fs:
                on_disk.add(os.path.relpath(os.path.join(dp, f), root).replace(os.sep, "/"))
        for extra in sorted(on_disk - listed):
            errors.append(f"asset not in licence manifest: {extra}")
        n_files = sum(len(fs) for _, _, fs in os.walk(root))
        size = sum(os.path.getsize(os.path.join(dp, f)) for dp, _, fs in os.walk(root) for f in fs)
        return errors, n_files, size, len(manifest["files"])
    finally:
        shutil.rmtree(tmp, ignore_errors=True)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--out", default="release")
    args = ap.parse_args()
    out = os.path.join(ROOT, args.out)
    os.makedirs(out, exist_ok=True)
    if not os.path.isfile(EXE):
        sys.exit(f"build the exe first: {EXE} not found")

    build = os.path.join(ROOT, "dist/build")
    os.makedirs(build, exist_ok=True)
    folder = stage(build)
    game_zip = os.path.join(out, "BambooFist-Windows-x64.zip")
    write_zip(folder, game_zip)
    errors, n_files, size, n_manifest = verify(game_zip)
    print(f"{os.path.relpath(game_zip, ROOT)}: {os.path.getsize(game_zip) / 1e6:.1f} MB zipped, "
          f"{n_files} files / {size / 1e6:.1f} MB extracted, {n_manifest} assets checked against the manifest")
    print(f"  BambooFist.exe sha256 {sha256(EXE)}")

    src_zip = os.path.join(out, "BambooFist-project-source.zip")
    subprocess.run(["git", "-C", ROOT, "archive", "--format=zip", "-9", "--prefix=BambooFist-project/",
                    "-o", src_zip, "HEAD", "--", ".", f":(exclude){args.out}"], check=True)
    with zipfile.ZipFile(src_zip) as z:
        names = z.namelist()
    print(f"{os.path.relpath(src_zip, ROOT)}: {os.path.getsize(src_zip) / 1e6:.1f} MB, {len(names)} entries (git HEAD)")

    if errors:
        print("VERIFY FAILED:")
        for e in errors:
            print("  -", e)
        sys.exit(1)
    print("verify: OK")


if __name__ == "__main__":
    main()
