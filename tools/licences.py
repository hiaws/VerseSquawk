"""Makes src/licences.txt: our own licence and those of everything that is built into the programs.

    python tools/licences.py          writes it
    python tools/licences.py --check  fails if it is out of date

The text is the same on every system: it has the libraries of the Windows and of the Linux programs.
"""
import json, pathlib, subprocess, sys

ROOT = pathlib.Path(__file__).resolve().parents[1]
FILE = ROOT / "src" / "licences.txt"
WINDOWS, LINUX = "x86_64-pc-windows-msvc", "x86_64-unknown-linux-gnu"
# What a release has. There is no window for Linux.
BUILDS = [
    ("Cargo.toml", WINDOWS, []),
    ("board/Cargo.toml", WINDOWS, []),
    ("server/Cargo.toml", WINDOWS, []),
    ("Cargo.toml", LINUX, ["--no-default-features", "--features", "friends,remote-servers"]),
    ("server/Cargo.toml", LINUX, []),
]
OURS = [
    ("VerseSquawk", "LICENSE"),
    ("Parts of the telemetry and settings readers, from The Star Parable", "LICENSE-star-parable"),
    ("The Oxanium font", "src/window/oxanium-licence.txt"),
]
NAMES = ("LICENSE", "LICENCE", "COPYING", "NOTICE", "UNLICENSE")


def libraries(manifest, target, features):
    """What this package is built with. What only its tests use is not in it."""
    command = ["cargo", "metadata", "--format-version", "1", "--locked", "--filter-platform", target, "--manifest-path", str(ROOT / manifest), *features]
    data = json.loads(subprocess.run(command, stdout=subprocess.PIPE, encoding="utf-8", check=True).stdout)
    needs = {node["id"]: [d["pkg"] for d in node["deps"] if any(kind["kind"] != "dev" for kind in d["dep_kinds"])] for node in data["resolve"]["nodes"]}
    found, left = set(), [data["resolve"]["root"]]
    while left:
        one = left.pop()
        if one not in found:
            found.add(one)
            left += needs[one]
    return [p for p in data["packages"] if p["id"] in found and p["source"]]


def read(file):
    return "\n".join(line.rstrip() for line in file.read_text(encoding="utf-8", errors="replace").splitlines()).strip("\n")


crates = {(p["name"], p["version"]): p for build in BUILDS for p in libraries(*build)}
texts = {}
for (name, version), p in sorted(crates.items()):
    folder = pathlib.Path(p["manifest_path"]).parent
    for f in sorted(folder.iterdir(), key=lambda f: f.name):
        if f.is_file() and f.name.upper().startswith(NAMES):
            text = read(f)
            # The same words with other line breaks count as the same.
            texts.setdefault(" ".join(text.split()), (text, []))[1].append(f"{name} {version}")

line = "=" * 78
out = ["VerseSquawk, its font, and the libraries that are built into its programs.", ""]
for title, file in OURS:
    out += [line, title, line, "", read(ROOT / file), ""]
out += [line, "Libraries", line, ""]
out += [f"  {name} {version}: {p['license'] or 'see its files'}, {p['repository'] or 'https://crates.io/crates/' + name}" for (name, version), p in sorted(crates.items())]
for text, names in sorted(texts.values(), key=lambda item: item[1]):
    out += ["", line, ", ".join(dict.fromkeys(names)), line, "", text]
result = "\n".join(out) + "\n"

if "--check" in sys.argv:
    if not FILE.is_file() or FILE.read_text(encoding="utf-8") != result:
        sys.exit("src/licences.txt is out of date. Run: python tools/licences.py")
else:
    FILE.write_text(result, encoding="utf-8", newline="\n")
    print(f"{FILE}: {len(crates)} libraries, {len(texts)} texts, {len(result) >> 10} KB")
