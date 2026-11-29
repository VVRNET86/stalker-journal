"""Enforce a closed list of bundled binary assets and project-generated screenshots."""
import argparse
import hashlib
import json
import re
import subprocess
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
BINARY = re.compile(r"\.(png|jpe?g|gif|webp|bmp|dds|tga|ktx2?|ico|svg|sav|bak|pak|utoc|ucas|uasset|uexp|ubulk|mp[34]|wav|ogg|ttf|otf|woff2?|zip|exe|dll|gvas|7z|rar|locres)$", re.I)
DIRS = {"artifact-cache", "sample-extractions", "game-assets"}
ALLOWLIST = ROOT / "docs/asset-hashes.json"
ALLOWED = json.loads(ALLOWLIST.read_text())
STAGE = {
    "stalker-journal.exe", "WebView2Loader.dll",
    "licenses/THIRD_PARTY.txt", "licenses/DejaVu.txt",
}
ALLOWED_DIST = {"index.html"}
MAGIC = (b"\x89PNG\r\n\x1a\n", b"DDS ", b"\xabKTX", b"-==--==--==--==-", b"\xc1\x83\x2a\x9e", b"\xff\xd8\xff",
         b"GIF87a", b"GIF89a", b"GVAS", b"PK\x03\x04", b"OggS", b"MZ")

def suspicious(path):
    with path.open("rb") as handle:
        start = handle.read(4096)
    raw = start.lstrip(b"\xef\xbb\xbf \t\n\r")
    return start.startswith(MAGIC) or raw.startswith(b"<svg") or raw.startswith(b"<?xml") and b"<svg" in raw or start.startswith(b"RIFF") and start[8:12] in {b"WEBP", b"WAVE"}

GENERATED_DIST = re.compile(r"assets/index-[\w-]+\.(?:js|css)$")

def digest(path):
    with path.open("rb") as handle:
        return hashlib.file_digest(handle, "sha256").hexdigest()

def tracked():
    paths = subprocess.check_output(["git", "ls-files", "-z"], cwd=ROOT).decode().split("\0")
    for name in filter(None, paths):
        path = ROOT / name
        if path.is_symlink() or DIRS.intersection(Path(name).parts):
            raise SystemExit(f"Forbidden repository entry: {name}")
        if (BINARY.search(name) or suspicious(path)) and ALLOWED.get(name) != digest(path):
            raise SystemExit(f"Binary entry missing reviewed SHA-256: {name}")

def dist(folder):
    fonts = {Path(name).stem: sha for name, sha in ALLOWED.items() if name.startswith("frontend/src/fonts/")}
    for path in folder.rglob("*"):
        if path.is_dir():
            continue
        name = path.relative_to(folder).as_posix()
        if name in ALLOWED_DIST or GENERATED_DIST.fullmatch(name):
            continue
        if not (name.startswith("assets/") and path.suffix == ".ttf" and
                any(path.name.startswith(stem+"-") and digest(path)==sha for stem,sha in fonts.items())):
            raise SystemExit(f"Unexpected bundled frontend object: {name}")

def installer(file):
    listing = subprocess.check_output(["7z", "l", "-slt", str(file)], text=True, encoding="utf-8")
    files = listing.split("----------", 1)[-1]
    found = set()
    for entry in re.findall(r"^Path = (.+)$", files, re.M):
        name = entry.strip().replace("\\", "/")
        if name.startswith("$PLUGINSDIR/") and Path(name).name in {"System.dll","nsDialogs.dll","nsis_tauri_utils.dll","StartMenu.dll","modern-wizard.bmp","UserInfo.dll","LangDLL.dll"}:
            continue
        if name == "$TEMP/MicrosoftEdgeWebView2RuntimeInstaller.exe" or name == "$INSTDIR/uninstall.exe":
            continue
        if name not in STAGE:
            raise SystemExit(f"Unexpected installer entry: {name}")
        found.add(name)
    if "stalker-journal.exe" not in found:
        raise SystemExit("Application missing from NSIS")
    subprocess.run(["7z", "t", str(file)], check=True)

if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--dist", type=Path)
    parser.add_argument("--installer", type=Path)
    opt = parser.parse_args()
    tracked()
    if opt.dist:
        dist(opt.dist)
    if opt.installer:
        installer(opt.installer)
