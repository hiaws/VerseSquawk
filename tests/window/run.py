"""Tests the window with the real programs, as a player uses it. Only the game is played by the test.

    python tests/window/run.py                     all of them, about five minutes
    python tests/window/run.py uplink wing         only these
    python tests/window/run.py --list              what there is

It needs Windows with WebView2, and the package in requirements.txt. Nearly all of it is on a desktop of its own: you see and
hear nothing, and can go on with what you do. The player's own profile and game are left alone.

Two tests watch the taskbar, which only the desktop that you see has. They come last, together, and for less than a minute
their windows come in front of yours. --unseen leaves them out. With administrator rights the window does not open on a
desktop of its own, so then it needs --visible, which has all of them in front of you.
"""

import argparse
import importlib
import os
import subprocess
import sys
import tempfile
import time
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

import desktop

HERE = Path(__file__).parent
ROOT = HERE.parents[1]
MODULES = ("basics", "friends", "squads", "servers", "programs", "hands", "older", "tongue")
# Not a test, though it looks like one: what tests share has a name that ends with "_", or is one of these.
SHARED = {"pair", "openrisk", "takerisk", "pickone", "join"}
# Only the desktop that is seen has a taskbar.
TASKBAR = {"blink", "calls"}
# Longer than this is broken.
LIMIT = 240


def tests():
    import ast

    for module in MODULES:
        for one in ast.parse((HERE / f"{module}.py").read_text(encoding="utf-8")).body:
            if isinstance(one, ast.FunctionDef) and not one.name.endswith("_") and one.name not in SHARED:
                yield one.name, module, (ast.get_docstring(one) or "").replace("\n", " ")


def alone(name, module, where, out):
    """In a process of its own: one test."""
    sys.stdout = sys.stderr = open(out, "w", encoding="utf-8", errors="replace", buffering=1)
    if desktop.current() != where:
        sys.exit(f"This is on {desktop.current()} and not on {where}.")
    import driver

    sys.exit(0 if driver.run(getattr(importlib.import_module(module), name)) else 1)


def start(name, module, options, where):
    env = {**os.environ, "VERSEBAND_TEST": name, "PYTHONIOENCODING": "utf-8"}
    if options.old:
        env["VERSEBAND_TEST_OLD"] = str(options.old.resolve())
    if options.programs:
        env["VERSEBAND_TEST_PROGRAMS"] = str(options.programs.resolve())
    if options.pictures:
        options.pictures.mkdir(parents=True, exist_ok=True)
        env["VERSEBAND_TEST_PICTURES"] = str(options.pictures.resolve())
    began = time.monotonic()
    with tempfile.TemporaryDirectory(prefix="verseband-says-", ignore_cleanup_errors=True) as folder:
        out = Path(folder) / "says.txt"
        p = desktop.Process([sys.executable, __file__, "--alone", name, module, where, str(out)], env, where)
        code = p.wait(LIMIT)
        if code is None:
            # With all that it has started.
            subprocess.run(["taskkill", "/F", "/T", "/PID", str(p.pid)], capture_output=True)
            p.wait(10)
        said = out.read_bytes().decode("utf-8", "replace") if out.exists() else "It did not start."
    return code == 0, said + ("\nIt took too long." if code is None else ""), time.monotonic() - began


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("names", nargs="*", metavar="TEST")
    ap.add_argument("--list", action="store_true", help="only say what there is")
    ap.add_argument("--jobs", type=int, default=max(1, min(4, (os.cpu_count() or 4) // 4)), help="so many side by side, here %(default)s")
    ap.add_argument("--pictures", type=Path, metavar="FOLDER", help="save pictures of the window there")
    ap.add_argument("--old", type=Path, metavar="FOLDER", help="with the three programs of the released 0.9.0: also the tests with these")
    ap.add_argument("--unseen", action="store_true", help="without the two tests at the end that you see")
    ap.add_argument("--visible", action="store_true", help="all on the desktop that you see: for a computer where nobody works")
    ap.add_argument("--programs", type=Path, metavar="FOLDER", help="test the four programs in there, such as a release, and build none")
    ap.add_argument("--no-build", action="store_true", help="take the programs as they were built last")
    ap.add_argument("--verbose", action="store_true", help="show all that the tests say")
    options = ap.parse_args()

    known = {name: (module, about) for name, module, about in tests()}
    if options.list:
        for name, (module, about) in known.items():
            print(f"{module:9} {name:10} {about}")
        return 0
    if wrong := [name for name in options.names if name not in known]:
        ap.error(f"there is no {', '.join(wrong)}, see --list")
    names = options.names or [name for name, (module, _) in known.items() if module != "older" or options.old]
    if options.programs and "startup" in names:
        # Only a program for tests keeps to a list of its own. A release would write into the one of the player.
        if options.names:
            ap.error("startup: not with --programs, it would change what Windows starts on this computer")
        names.remove("startup")
        print("Without startup: a release would change what Windows starts on this computer.", flush=True)
    seen = [name for name in names if name in TASKBAR and not options.unseen]
    unseen = [name for name in names if name not in TASKBAR]
    names = unseen + seen
    if old := [name for name in names if known[name][0] == "older" and not options.old]:
        ap.error(f"{', '.join(old)}: only with --old FOLDER")
    if not desktop.takes_it():
        ap.error("start it without administrator rights. With these it needs a policy, see window.yml")
    if desktop.is_admin() and not options.visible:
        ap.error("start it without administrator rights, or with --visible")
    if not options.no_build and not options.programs:
        for more in (["--bins", "--example", "verseband-panel"], ["--manifest-path", "server/Cargo.toml"]):
            if subprocess.run(["cargo", "build", "--locked", *more], cwd=ROOT).returncode:
                return 1

    hidden = desktop.current() if options.visible else f"verseband-tests-{os.getpid()}"
    if not options.visible:
        desktop.create(hidden)
    began, bad = time.monotonic(), []
    for group, where in ((unseen, hidden), (seen, desktop.current())):
        if group is seen and seen:
            print(f"Now {' and '.join(seen)}, which you see: their windows come in front for less than a minute.", flush=True)
        with ThreadPoolExecutor(max(2, options.jobs) if group is seen else options.jobs) as pool:
            runs = [(name, pool.submit(start, name, known[name][0], options, where)) for name in group]
            for name, run in runs:
                good, said, took = run.result()
                lines = said.splitlines()
                print(f"{'ok  ' if good else 'FAIL'} {name:10} {sum(line.startswith('PASS') for line in lines):3} checks, {took:3.0f} s", flush=True)
                if not good:
                    bad.append(name)
                if options.verbose or not good:
                    print("\n".join("       " + line[:600] for line in lines if options.verbose or not line.startswith("PASS")), flush=True)
    print(f"\n{len(names) - len(bad)} of {len(names)} tests passed in {time.monotonic() - began:.0f} s." + (f" Not: {' '.join(bad)}" if bad else ""))
    return bool(bad)


if __name__ == "__main__":
    if sys.argv[1:2] == ["--alone"]:
        alone(*sys.argv[2:6])
    sys.exit(main())
