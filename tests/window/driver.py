"""What the tests share: they start the real programs with folders of their own, and use the window as a player does,
over the debugging port of its browser part. `python run.py` starts this once for each test.

A test never touches the player's own profile, game or start list: every program gets `--home` and `--game` here.
"""

import base64
import json
import os
import random
import re
import shutil
import socket
import struct
import subprocess
import sys
import tempfile
import time
import traceback
import urllib.error
import urllib.request
from pathlib import Path
from time import sleep

import desktop

HERE = Path(__file__).parent
ROOT = HERE.parents[1]
PART = os.environ.get("VERSEBAND_TEST", "try")
# Never the player's own list of what starts with Windows.
os.environ["VERSEBAND_TEST_STARTUP"] = rf"Software\Verseband window test {os.getpid()}"
PICTURES = os.environ.get("VERSEBAND_TEST_PICTURES")
OLD = Path(os.environ.get("VERSEBAND_TEST_OLD") or "none")
OLD_WINDOW, OLD_SERVER = OLD / "verseband.exe", OLD / "verseband-server.exe"

PROGRAMS = os.environ.get("VERSEBAND_TEST_PROGRAMS")
built = lambda name, folder: (Path(PROGRAMS) if PROGRAMS else ROOT / folder) / name
WINDOW, TERMINAL = built("verseband.exe", "target/debug"), built("verseband-terminal.exe", "target/debug")
SERVER = built("verseband-server.exe", "server/target/debug")
version = lambda file: re.search(r'^version = "(.+?)"', (ROOT / file).read_text(encoding="utf-8"), re.M)[1]

T = Path(tempfile.mkdtemp(prefix=f"verseband-{PART}-"))
procs, pages, failed = [], [], []


# ---- ports


def is_free(port):
    with socket.socket() as s:
        try:
            s.bind(("127.0.0.1", port))
            return True
        except OSError:
            return False


def block(size, lowest=20000, end=48000):
    """The first of so many free ports in a row. Below those that Windows gives out by itself."""
    while True:
        first = random.randrange(lowest, end)
        if all(is_free(port) for port in range(first, first + size)):
            return first


free = lambda: block(1)
# From +10 on the port of the API of each window n, and +50 is one that a test changes to.
base = block(60)
# The game on this computer. +1, +2 and +40 are those of other players.
G = block(41)
# Below all others: after a restart the window has its servers in the order of their addresses, and this one stays first.
SP = block(1, 15000, 19999)


def api_port(n):
    return base + 10 + n


def next_ports():
    """Before a window opens again: the old port can be taken for a while."""
    global base
    base = block(60)


# ---- what a test says


def ok(what, yes, more=""):
    print(("PASS " if yes else "FAIL ") + what, "" if yes else more, flush=True)
    if not yes:
        failed.append(what)


def poll(is_so, seconds):
    end = time.time() + seconds
    while time.time() < end:
        if is_so():
            return True
        sleep(0.1)
    return False


# ---- the window


class Page:
    """The page in the window, over the DevTools protocol. The browser part picks the port and writes it into the file `told`."""

    def __init__(self, p, told, says):
        self.n, self.events, self.rest = 0, [], b""
        end = time.time() + 40
        while True:
            try:
                port = int(told.read_text().split()[0])
                found = json.load(urllib.request.urlopen(f"http://127.0.0.1:{port}/json", timeout=1))
                path = next(one for one in found if one["type"] == "page")["webSocketDebuggerUrl"].split(str(port), 1)[1]
                break
            except (OSError, StopIteration, ValueError, IndexError):
                assert p.poll() is None, f"the window ended by itself, with {p.returncode}: {says.read_text('utf-8', 'replace')}"
                assert time.time() < end, "the window did not open" if told.exists() else "the window did not open, or gave no debugging port"
                sleep(0.15)
        self.line = socket.create_connection(("127.0.0.1", port))
        key = base64.b64encode(os.urandom(16)).decode()
        lines = [f"GET {path} HTTP/1.1", f"Host: 127.0.0.1:{port}", "Upgrade: websocket", "Connection: Upgrade", f"Sec-WebSocket-Key: {key}"]
        self.line.sendall("\r\n".join([*lines, "Sec-WebSocket-Version: 13", "", ""]).encode())
        while b"\r\n\r\n" not in self.rest:
            self.rest += self.line.recv(4096)
        self.rest = self.rest.split(b"\r\n\r\n", 1)[1]
        self.call("Runtime.enable")
        self.call("Log.enable")
        self.call("Emulation.setFocusEmulationEnabled", enabled=True)
        # Windows Server has them off, and then the window shows none.
        self.call("Emulation.setEmulatedMedia", features=[{"name": "prefers-reduced-motion", "value": "no-preference"}])

    def take(self, n):
        while len(self.rest) < n:
            more = self.line.recv(65536)
            if not more:
                raise EOFError("the window has closed")
            self.rest += more
        out, self.rest = self.rest[:n], self.rest[n:]
        return out

    def answer(self):
        out = b""
        while True:
            head, size = self.take(2)
            size &= 127
            if size == 126:
                size = struct.unpack(">H", self.take(2))[0]
            elif size == 127:
                size = struct.unpack(">Q", self.take(8))[0]
            out += self.take(size)
            if head & 128:
                return json.loads(out)

    def call(self, method, **params):
        self.n += 1
        text, mask = json.dumps({"id": self.n, "method": method, "params": params}).encode(), os.urandom(4)
        size = len(text)
        length = bytes([128 | size]) if size < 126 else b"\xfe" + struct.pack(">H", size) if size < 65536 else b"\xff" + struct.pack(">Q", size)
        self.line.sendall(b"\x81" + length + mask + bytes(c ^ mask[i % 4] for i, c in enumerate(text)))
        while True:
            said = self.answer()
            if said.get("id") == self.n:
                return said.get("result", said)
            self.events.append(said)

    def js(self, code):
        said = self.call("Runtime.evaluate", expression=code, returnByValue=True, awaitPromise=True)
        if "exceptionDetails" in said:
            raise RuntimeError(said["exceptionDetails"]["exception"].get("description"))
        return said["result"].get("value")

    def until(self, code, seconds=8):
        end = time.time() + seconds
        while time.time() < end:
            if self.js(code):
                return True
            sleep(0.08)
        return False

    def at(self, sel):
        """The middle of this element. It comes into view first, if it is not there or something lies on it."""
        return self.js(
            f"""(() => {{
                const e = document.querySelector('{sel}'), middle = () => {{ const r = e.getBoundingClientRect(); return [r.x + r.width / 2, r.y + r.height / 2]; }};
                const r = e.getBoundingClientRect(), on = document.elementFromPoint(...middle());
                if (r.top < 0 || r.bottom > innerHeight || on && !e.contains(on) && !on.contains(e) && e.closest('#people')) e.scrollIntoView({{ block: 'center' }});
                return middle();
            }})()"""
        )

    def mouse(self, kind, sel):
        x, y = self.at(sel)
        self.call("Input.dispatchMouseEvent", type=kind, x=x, y=y, button="left", clickCount=1, buttons=1 if kind == "mousePressed" else 0)

    def click(self, sel):
        self.mouse("mousePressed", sel)
        self.mouse("mouseReleased", sel)

    def write(self, sel, text):
        self.js(f"document.querySelector('{sel}').focus()")
        self.js(f"document.querySelector('{sel}').select()")
        self.call("Input.insertText", text=text)

    def shot(self, name, **more):
        """A picture, only with --pictures."""
        if PICTURES:
            data = self.call("Page.captureScreenshot", format="png", **more)["data"]
            (Path(PICTURES) / f"{name}.png").write_bytes(base64.b64decode(data))

    def errors(self):
        for e in self.events:
            kind, said = e.get("method"), e.get("params", {})
            if kind == "Runtime.exceptionThrown" or kind == "Runtime.consoleAPICalled" and said["type"] == "error":
                yield json.dumps(said)[:300]
            elif kind == "Log.entryAdded" and said["entry"]["level"] != "verbose":
                yield json.dumps(said)[:300]


# ---- the programs

KEYS = {}
makes_own_key = False


def no_keys():
    """The test makes the key for the API itself, in the window."""
    global makes_own_key
    makes_own_key = True


def key_for(home):
    """Without a key of its own, the API of a new folder stays closed."""
    if makes_own_key or str(home) in KEYS:
        return
    said = subprocess.run([TERMINAL, "--home", home, "passphrase"], capture_output=True, text=True, stdin=subprocess.DEVNULL).stdout
    if key := re.search(r"^[\w-]{43}$", said, re.M):
        KEYS[str(home)] = key[0]


def read_api(home, path="/v1/contacts"):
    """What other programs read from this window."""
    told = json.loads((T / home / "api.json").read_text())
    address = next(value for value in told.values() if isinstance(value, str) and value.startswith("http"))
    request = urllib.request.Request(re.match(r"http://[^/]+", address)[0] + path, headers={"Authorization": "Bearer " + KEYS[str(T / home)]})
    return json.load(urllib.request.urlopen(request, timeout=5))


JOIN = (
    lambda shard: f"<2026-01-01T10:01:00.000Z> [Notice] <Join PU> address[192.0.2.1] port[64300] shard[{shard}] locationId[-1] "
    "[Team_GameServices][GIM][Matchmaking]\r\n"
)


def game_folder(at, log):
    """A game with telemetry on, a made-up passphrase and this log."""
    settings = at / "user/client/0/Profiles/default"
    settings.mkdir(parents=True)
    lines = ' <Attr name="GameTelemetryEnabled" value="1"/>\r\n <Attr name="GameTelemetryPassphrase" value="made-up"/>\r\n'
    (settings / "attributes.xml").write_text(f"<Attributes>\r\n{lines}</Attributes>\r\n")
    (at / "Game.log").write_bytes(log.encode())


def win(n, home=None, line=None, gport=None, program=None, more=(), env={}):
    """The window of player n, with its size set, so that the screen of this computer does not matter."""
    folder, home = T / f"g{n}", T / (home or f"h{n}")
    if not folder.exists():
        game_folder(folder, JOIN("made_up_1") if line is None else line)
    key_for(home)
    # The browser part of the window before ends a little later. The new one would join it, or read its port.
    browser = home / "window/EBWebView"
    poll(lambda: not (browser / "lockfile").exists(), 10)
    (browser / "DevToolsActivePort").unlink(missing_ok=True)
    env = {**os.environ, "WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS": desktop.BROWSER, **env}
    options = ["--no-update-check", "--home", home, *([] if "--no-api" in more else ["--api-port", api_port(n)]), "--game", folder, "--game-port", gport or G, *more]
    says = T / f"window{n}.txt"
    with open(says, "wb") as out:
        p = subprocess.Popen([str(one) for one in (program or WINDOW, *options)], env=env, stderr=out)
    procs.append(p)
    a = Page(p, browser / "DevToolsActivePort", says)
    assert a.until("document.readyState==='complete'&&typeof s!=='undefined'&&!!Sound.takes.slam", 20), "the page did not load"
    sleep(0.3)
    size(a, 860, 870)
    a.p, a.g = p, folder
    pages.append(a)
    return a


def size(a, width, height):
    a.call("Emulation.setDeviceMetricsOverride", width=width, height=height, deviceScaleFactor=1, mobile=False)


def server(home, port, program=None):
    """A server and its code."""
    command = [str(one) for one in (program or SERVER, "--listen", f"127.0.0.1:{port}", "--home", home, "--no-update-check")]
    p = subprocess.Popen(command, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, encoding="utf-8")
    procs.append(p)
    said = ""
    while "Ctrl+C stops" not in said:
        line = p.stdout.readline()
        assert line, "the server ended: " + said
        said += line
    sleep(0.5)
    return p, re.search(r"tps[23]\.[\w-]+", said)[0]


scene_name = f"scene-{PART}.txt"


def use(name):
    """The scene for the next game that starts, and for `scene`."""
    global scene_name
    scene_name = name


def scene_file():
    return scene_name


def scene(what):
    (T / scene_name).write_text(what, encoding="utf-8")


def fake(port, seconds=150):
    """Starts the stand-in game, see game.py."""
    p = subprocess.Popen([sys.executable, HERE / "game.py", T, str(port), str(seconds), scene_name], stdout=subprocess.PIPE)
    p.game = port
    procs.append(p)
    assert p.stdout.readline().strip() == b"up", "the stand-in game did not start"
    return p


def stopgame(port):
    for p in procs:
        if getattr(p, "game", None) == port:
            p.kill()
            p.wait()


# ---- what players do

CUT = "DRAK_Cutlass_Black|Cutlass Black|made_up_1"
MENU = "<2026-01-01T10:00:00.000Z> Requesting game mode Frontend_Main/SC_Frontend\r\n"
KNOW = ((0, "Bobby", 1), (1, "Adele", 0))
CONSENT = "I consent to the risk and allow remote control of my game"
LEAVE = "shut();leaveSquad();render()"
# The table under Outgoing.
cell = lambda row, col: f"#rows .grid:nth-child({row}) > :nth-child({col + 1})"
says = lambda a, row, col: a.js(f"document.querySelector('{cell(row, col)}').textContent")
state = lambda a, at: a.js(f"NETS.map(n=>sites[{at}].cols[n].state).join()")
see = lambda p: p.js("JSON.stringify(s.contacts.map(m=>[m.name,m.callsign,m.handle,m.friend_name,m.nets.join('+'),m.lost]))")
LIST = lambda p, net: p.js(f"JSON.stringify(inColumn('{net}').map(m=>[m.name,m.handle,m.callsign,m.lost]))")


def words(p):
    """All that matters for finding out why something failed."""
    return p.js(
        "['title','detail','fire','squad-says'].map(id=>$(id).textContent).join(' | ')+' | '"
        "+NETS.map(n=>n+':'+cols[n].state+','+cols[n].terms+','+cols[n].run+','+cols[n].problem+','+cols[n].again).join(' ')"
    )


def know(*pairs, ports=None):
    """Friends before the windows open: who (0, 1, 2) knows whom, and under which name. With the terminal, since the
    window has no codes. Returns what gives the code of somebody."""
    codes = {}

    def term(n, *more):
        folder, home = T / f"g{n}", T / f"h{n}"
        if not folder.exists():
            game_folder(folder, JOIN("made_up_1"))
        key_for(home)
        port = (ports or {}).get(n, G)
        command = [str(one) for one in (TERMINAL, "--home", home, "--game", folder, "--game-port", port, *more)]
        r = subprocess.run(command, capture_output=True, text=True, stdin=subprocess.DEVNULL)
        return r.stdout + r.stderr

    code = lambda n: codes.get(n) or codes.setdefault(n, re.search(r"tpf1\.[\w-]+", term(n, "id"))[0])
    for who, name, whom in pairs:
        said = term(who, "friends", "add", name, code(whom))
        ok("knows " + name, "is added" in said, said[-300:])
    return code


def setup(a, name, code):
    """The first page: callsign and server."""
    a.until("s.screen==='first'")
    a.write("#callsign", name)
    a.write("#code", code)
    a.click("#go-on")
    a.until("s.next")
    a.click("#go-on")
    return a.until("s.screen==='home'&&cols.stations.terms!==null&&s.now&&s.now.game", 8)


def tap(a, at, right):
    """Under Remote control: this right for the action with this number."""
    a.js(f"document.querySelector('[data-right=\\'{at} {right}\\']').click()")


def hold(a, seconds=1.5, sel="#fire"):
    """The key fills in 1.2 s, or in 2.6. A busy computer draws that late, so nobody lets go shortly before it is full."""
    fills = f"parseFloat(document.querySelector('{sel}')?.style.getPropertyValue('--p'))>0"
    a.mouse("mousePressed", sel)
    if seconds >= 1.2:
        # Empty is also what it is before the first picture, and that can take longer than the whole hold.
        a.until(fills, 3)
    sleep(seconds)
    if seconds >= 1.2:
        a.until(f"!({fills})", 3)
    a.mouse("mouseReleased", sel if a.js(f"!!document.querySelector('{sel}')") else "#name")
    sleep(0.75)


def press(a, sel):
    a.js(f"document.querySelector('{sel}').scrollIntoView({{block:'nearest'}})")
    sleep(0.1)
    a.click(sel)


def add(a, code, name=""):
    """One server more."""
    a.js("$('site').value='add';$('site').onchange()")
    sleep(0.2)
    a.write("#code", code)
    if name:
        a.write("#new-name", name)
    a.click("#go-on")
    a.until("s.next")
    a.click("#go-on")
    return a.until("s.screen==='home'&&cols.stations.terms!==null&&s.saidBad===false", 6)


def go(a, nth):
    """Shows another server."""
    a.js(f"$('site').value='{nth}';$('site').onchange()")
    sleep(0.85)


def two_games(ha="Ada_L", hb="Bob_B", first=None, second=None, friends=()):
    """Two players, each with a game of their own. `say` changes what the game of one of them says."""
    ports = {"a": G + 1, "b": G + 2}
    say = lambda who, handle, ship=CUT: (T / f"scene-{PART}-{who}.txt").write_text(ship + "||" + handle, encoding="utf-8")
    for who, handle in (("a", ha), ("b", hb)):
        say(who, handle)
        use(f"scene-{PART}-{who}.txt")
        fake(ports[who], 170)
    if friends:
        know(*friends, ports={0: ports["a"], 1: ports["b"]})
    a, b = win(0, gport=ports["a"], program=first), win(1, gport=ports["b"], program=second)
    setup(a, "Ada", SC)
    setup(b, "Bob", SC)
    return a, b, say


def together_(a, b):
    """Ada makes a squad, and Bob comes in with her invite."""
    a.click("#new-squad")
    a.until("cols.tacnet.terms!==null")
    a.until("cols.iff.terms!==null", 4)
    hold(a)
    a.until("cols.tacnet.state==='live'", 8)
    a.until("!!s.door", 6)
    b.write("#squad-code", a.js("s.door.invite"))
    b.click("#join button")
    b.until("cols.tacnet.terms!==null", 6)
    hold(b)
    return a.until("inColumn('tacnet').length===1", 12) and b.until("inColumn('tacnet').length===1", 8)


def SET(call, what):
    """Sets the status."""
    intent = json.dumps({"call": call, "activity": what}) if call or what else "null"
    return f"s.intent={intent};tell('status',{{intent:s.intent??{{}}}});render()"


def show_(p):
    """A minimized window back on the screen, without the keyboard."""
    import taskbar

    taskbar.restore(p.p.pid)
    sleep(0.5)


def listen():
    """Counts how often the icon of a window blinks on the taskbar."""
    with open(T / "taskbar.txt", "w") as out:
        procs.append(subprocess.Popen([sys.executable, HERE / "taskbar.py", "120"], stdout=out))
    poll(lambda: "ready" in (T / "taskbar.txt").read_text(), 5)
    return lambda p: sum(line.split()[1:] == [str(p.p.pid)] for line in (T / "taskbar.txt").read_text().splitlines())


# ---- one test


def run(test):
    """Starts a game and a server, and then the test. True if all was as it should be."""
    global game, srv, SC
    try:
        scene(CUT)
        game = fake(G, 160)
        srv, SC = server(T / "srv", SP, OLD_SERVER if getattr(test, "on_old_server", False) else None)
        # Each module has its own names, and they came in before these were known.
        for one in sys.modules.values():
            if Path(getattr(one, "__file__", None) or ".").parent == HERE:
                one.game, one.srv, one.SC, one.G, one.SP = game, srv, SC, G, SP
        test()
    except Exception:
        traceback.print_exc()
        failed.append("stopped by an error")
    for a in pages:
        try:
            a.js("1")
        except (OSError, EOFError):
            pass  # the test has closed it
        bad = list(a.errors())
        ok("no page errors", not bad, str(bad[:3]))
    for p in procs:
        try:
            p.kill()
        except OSError:
            pass
    # The browser part of a window ends a little later, and holds its files until then.
    end = time.time() + 10
    while T.exists() and time.time() < end:
        sleep(0.3)
        shutil.rmtree(T, ignore_errors=True)
    return not failed
