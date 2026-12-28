"""Collects the licences of all libraries that are built into the programs, for the release.

    python tools/licences.py THIRD-PARTY-LICENCES.txt Cargo.toml board/Cargo.toml
"""
import json, pathlib, subprocess, sys

HOST = next(l.split(": ")[1] for l in subprocess.run(["rustc", "-vV"], capture_output=True, text=True, check=True).stdout.splitlines() if l.startswith("host"))
crates = {}
for manifest in sys.argv[2:]:
    data = json.loads(subprocess.run(["cargo", "metadata", "--format-version", "1", "--locked", "--filter-platform", HOST, "--manifest-path", manifest], capture_output=True, encoding="utf-8", check=True).stdout)
    crates.update({(p["name"], p["version"]): p for p in data["packages"] if p["source"]})
texts = {}
for (name, version), p in sorted(crates.items()):
    folder = pathlib.Path(p["manifest_path"]).parent
    files = sorted(f for f in folder.iterdir() if f.is_file() and f.name.upper().startswith(("LICENSE", "LICENCE", "COPYING", "NOTICE", "UNLICENSE")))
    for f in files:
        texts.setdefault(f.read_text(encoding="utf-8", errors="replace").strip().replace("\r\n", "\n"), []).append(f"{name} {version}")
sys.stdout = open(sys.argv[1], "w", encoding="utf-8", newline="\n")
print("VerseSquawk is built with these libraries:\n")
for (name, version), p in sorted(crates.items()):
    print(f"  {name} {version}: {p['license'] or 'see its files'}, {p['repository'] or 'https://crates.io/crates/' + name}")
for text, names in sorted(texts.items(), key=lambda item: item[1]):
    print(f"\n{'=' * 78}\n{', '.join(dict.fromkeys(names))}\n{'=' * 78}\n\n{text}")
