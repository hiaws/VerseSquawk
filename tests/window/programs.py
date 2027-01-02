from driver import *


def api():
    """The API and MCP: the key is made and shown once, and what is asked in between gets an answer."""
    no_keys()
    port = api_port(0)

    def rpc(key, method, params=None, port=port, **h):
        q = urllib.request.Request(
            f"http://127.0.0.1:{port}/mcp",
            data=json.dumps({"jsonrpc": "2.0", "id": 1, "method": method, "params": params or {}}).encode(),
            headers={"Authorization": "Bearer " + key, "Content-Type": "application/json", "Accept": "application/json, text/event-stream", **h},
        )
        try:
            return json.load(urllib.request.urlopen(q, timeout=5))
        except urllib.error.HTTPError as e:
            return e.code
        except OSError:
            return "closed"

    def tool(key, name, /, **a):
        r = rpc(key, "tools/call", {"name": name, "arguments": a})
        return json.loads(r["result"]["content"][0]["text"]) if isinstance(r, dict) else r

    a = win(0)
    setup(a, "Ada", SC)
    sleep(0.4)
    H = T / "h0"
    print("  ", a.js("$('api-says').textContent"))
    a.shot("api-1-none")
    ok("nobody gets in without a key", rpc("x", "ping") == 401 and a.js("$('fresh').hidden&&$('api-key').textContent==='Make a key'"))
    a.click("#api-key")
    ok(
        "key",
        a.until("shown.value.length===43&&!$('fresh').hidden&&set.api.open", 5),
        a.js("JSON.stringify(set.api.problem??set)+$('api-says').textContent"),
    )
    k = a.js("shown.value")
    sleep(0.3)
    a.shot("api-2-fresh")
    print("  ", a.js("$('api-says').textContent"))
    ok("open without the uplink", tool(k, "list_people").get("count") == 0 and (H / "api.json").exists() and not a.js("on()"))
    ok("others stay out", rpc("x", "ping") == 401 and rpc(k, "ping", Origin="http://127.0.0.1") == 403)
    a.js("copy=(b,t)=>{window.copied=t}")
    a.click("#copy-claude")
    ok("the command for Claude Code", "claude mcp add" in a.js("copied") and str(port) in a.js("copied"))
    a.click("#copy-desktop")
    desk = json.loads(a.js("copied"))["mcpServers"]["verseband"]
    a.click("#api-copy")
    ok("address", a.js("copied") == f"http://127.0.0.1:{port}")
    env = {**os.environ, **desk["env"]}
    talk = "\n".join(
        json.dumps({"jsonrpc": "2.0", "id": i, "method": m, "params": p})
        for i, (m, p) in enumerate([("initialize", {"protocolVersion": "2025-11-25"}), ("tools/call", {"name": "uplink_status"})])
    )
    x = subprocess.run([desk["command"], *desk["args"]], input=talk, capture_output=True, text=True, env=env, timeout=20).stdout.splitlines()
    ok("the command answers", len(x) == 2 and "not on air" in x[1], str(x)[:300])
    hold(a)
    a.until("cols.stations.state==='live'", 8)
    sleep(0.5)
    st = tool(k, "uplink_status")
    ok("status on air", st["strangers"]["uplink"] == "on air" and st["others_see_of_the_player"]["name"] == "Ada", str(st))
    a.shot("api-3-air")
    b = win(1)
    setup(b, "Bob", SC)
    hold(b)
    b.until("cols.stations.state==='live'", 8)
    ok("Bob is there", poll(lambda: tool(k, "list_people", group="strangers").get("count") == 1, 6), str(tool(k, "list_people")))
    print("  ", tool(k, "get_person", name="bo"))
    a.click("#fresh-done")
    ok("hidden after Done", a.js("shown.value===''&&$('fresh').hidden"))
    a.click("#fire")
    a.until("!on()", 5)
    sleep(0.5)
    ok("still open after Stop", tool(k, "list_people").get("count") == 0)
    a.click("#api-key")
    sleep(0.6)
    ok("asks first", a.js("$('api-key').textContent==='Really new?'&&shown.value===''"))
    a.shot("api-4-sure")
    a.click("#api-key")
    a.until("shown.value.length===43", 4)
    k2 = a.js("shown.value")
    ok("the old key ends", k2 != k and rpc(k, "ping") == 401 and "result" in rpc(k2, "ping"))
    a.click("#gear")
    sleep(0.3)
    ok("not in the settings", a.js("shown.value===''"))
    a.click('[data-page="programs"]')
    sleep(0.3)
    a.shot("api-5-settings")
    a.js("programs.api.id='pa';apiDoor.key.click()")
    a.write("#pa input", str(port + 40))
    a.js("apiDoor.more.querySelector('button').click()")
    ok(
        "another port",
        a.until(f"set.api.open&&set.api.port==={port + 40}", 5) and rpc(k2, "ping", port=port + 40) != "closed" and rpc(k2, "ping") == "closed",
        a.js("JSON.stringify(set.api)"),
    )
    a.click('[data-page="dev"]')
    a.js("demo.id='show-them'")
    press(a, "#show-them")
    a.until("s.demo", 5)
    r = json.loads(rpc(k2, "tools/call", {"name": "who_needs_help"}, port=port + 40)["result"]["content"][0]["text"])
    ok("the demo for the AI", "made-up" in r.get("note", ""), str(r)[:300])
    print("  ", str(r)[:300])
    a.click("#to-home")
    sleep(0.4)
    size(a, 800, 600)
    a.click("#api-key")
    sleep(0.6)
    a.click("#api-key")
    a.until("shown.value", 4)
    sleep(0.3)
    a.shot("api-6-small")
    a.click("#close")
    ok("closed with the window", poll(lambda: not (H / "api.json").exists(), 6))


def control():
    """Another program switches the nets, the status and the window, as far as the player lets it."""
    import urllib.error

    C = free()
    key = [""]
    no_keys()

    def ask(path="", body=None):
        q = urllib.request.Request(
            f"http://127.0.0.1:{C}/v1/control{path}",
            data=None if body is None else json.dumps(body).encode(),
            headers={"Authorization": "Bearer " + key[0], **({"Content-Type": "application/json"} if body is not None else {})},
        )
        try:
            return json.load(urllib.request.urlopen(q, timeout=5))
        except urllib.error.HTTPError as e:
            return {"status": e.code, **json.loads(e.read() or b"{}")}

    def push(net, do, secs=2.7, mid=None):
        a = ask("/hold", {"net": net, "do": do})
        if "hold" not in a:
            return a["error"]
        sleep(secs / 2)
        mid and mid()
        sleep(secs / 2)
        r = ask(f"/hold/{a['hold']}/finish", {})
        return r.get("error", "ok")

    a = win(0)
    setup(a, "Ada", SC)
    a.click("#gear")
    a.click('[data-page="programs"]')
    a.js("programs.control.id='pc'")
    a.js("controlDoor.key.click()")
    a.js("controlDoor.port.value=''")
    a.write("#pc input", str(C))
    a.js("controlDoor.more.querySelector('button').click()")
    ok("control is open", a.until(f"control.open&&control.port==={C}", 5), a.js("JSON.stringify(control)"))
    sleep(0.3)
    key[0] = a.js("shown.value")
    ok("key shown once", len(key[0]) == 43 and a.js("s.screen==='home'"))
    a.shot("deck-1-key")
    a.click("#gear")
    ok("not again", a.js("shown.value===''&&$('fresh').hidden"))
    a.click("#to-home")
    ok("nothing before the player", push("stations", "connect") == "not_granted")
    a.shot("deck-2-foot")
    hold(a)
    ok("on", a.until("cols.stations.state==='live'", 8), words(a))
    ok("lent", a.until("cols.stations.grant==='given'", 3), a.js("cols.stations.grant"))
    ask("/cut", {"net": "stations"})
    ok("the deck takes it off air", a.until("cols.stations.state==='up'", 4), words(a))
    sleep(0.3)
    print("  ", words(a))
    a.shot("deck-3-cut")
    ok("and on again", push("stations", "transmit") == "ok" and a.until("cols.stations.state==='live'", 5), words(a))
    print("  ", words(a))
    ok("disconnects", push("stations", "disconnect", 1.1) == "ok" and a.until("!on()", 5), words(a))
    a.until("cols.stations.terms!==null")
    ok("connects", push("stations", "connect", mid=lambda: a.shot("deck-4-held")) == "ok" and a.until("cols.stations.state!=='off'", 6), words(a))
    sleep(1)
    ok("transmits", push("stations", "transmit") in ("ok",) and a.until("cols.stations.state==='live'", 5), words(a))
    a.shot("deck-5-on")
    ask("/status", {"call": "lfm", "activity": "hauling"})
    ok(
        "a status from another program",
        a.until("intentText(s.intent)==='Looking for more: Hauling'", 3) and "Hauling" in a.js("$('mine').textContent"),
    )
    ask("/status", {})
    ok("and none", a.until("s.intent===null", 3))
    print("  ", ask("/window", {"do": "dock", "on": True}))
    sleep(0.6)
    print("   docked", a.js("[innerWidth,innerHeight,!!s.docked]"))
    ask("/window", {"do": "dock", "on": False})
    sleep(0.5)
    ok("undocked", a.js("!s.docked"))
    ask("/window", {"do": "pin", "on": True})
    sleep(0.3)
    ok("pinned", a.js("set.pin"))
    sleep(0.8)
    a.click("#fire")
    ok("the player stops", a.until("!on()", 5))
    sleep(0.5)
    ok("the deck stays out", push("stations", "connect") == "suspended", a.js("cols.stations.grant"))
    sleep(0.5)
    hold(a)
    ok("until the next hold", a.until("cols.stations.state==='live'&&cols.stations.grant==='given'", 8), words(a))


def mirror():
    """The telemetry mirror: the same port as the API, the same answers as the game, and a switch that stays."""
    import socket

    NEW = free()

    def call(port, word, method, body=""):
        """One call to a game or to the mirror: the status, and the answer as hex."""
        import grpc

        with grpc.insecure_channel(f"127.0.0.1:{port}") as line:
            ask = line.unary_unary("/sc.game.telemetry.v1.GameTelemetryService/" + method)
            try:
                return "OK " + ask(bytes.fromhex(body), metadata=[("authorization", "Bearer " + word)], timeout=8).hex()
            except grpc.RpcError as e:
                return e.code().name

    def shut_(port):
        with socket.socket() as c:
            c.settimeout(0.6)
            return c.connect_ex(("127.0.0.1", port)) != 0

    _, S2 = server(T / "srv2", free())
    a = win(0)
    setup(a, "Ada", SC)
    add(a, S2, "Racing League")
    go(a, 0)
    M = a.js("set.api.port")
    ok("both are open", a.js("set.api.open&&set.api.served"), a.js("JSON.stringify(set.api)"))
    a.click("#gear")
    a.click('[data-page="programs"]')
    sleep(0.4)
    a.shot("mir-1")
    ok(
        "on without a click",
        a.js("set.mirror.on&&programs.mirror.querySelector('.on').textContent==='On'") and not shut_(M),
        a.js("JSON.stringify(set.mirror)"),
    )
    ok(
        "three settings",
        a.js("Object.keys(programs).join()") == "api,mirror,control",
    )
    print("  ", a.js("$('pages').querySelector('.page.on').innerText").replace("\n", " | "))
    real, same = call(G, "made-up", "ListTriggerableActions"), call(M, "made-up", "ListTriggerableActions")
    ok("the same list as the game's", same == real != "", real[:80] + " / " + same[:80])
    real, same = call(G, "made-up", "TriggerGameAction", "0a0178"), call(M, "made-up", "TriggerGameAction", "0a0178")
    ok("an action goes through", same == real and real.startswith("OK"), real + " / " + same)
    ok("not with a wrong word", call(M, "wrong", "TriggerGameAction", "0a0178") == "UNAUTHENTICATED")
    go(a, 1)
    sleep(0.4)
    ok(
        "another server, still the settings",
        a.js("s.screen==='settings'&&front.at===1&&$('pages').querySelector('.page.on').dataset.page==='programs'"),
        a.js("s.screen"),
    )
    a.click('[data-page="you"]')
    ok("and they are about it", "Racing League" in a.js("you.server.title_.textContent"), a.js("you.server.title_.textContent"))
    a.shot("mir-2")
    a.js("[...document.querySelectorAll('.up')].forEach(e=>e.id='')")
    go(a, 0)
    ok("and back", a.js("s.screen==='settings'") and "Racing" not in a.js("you.server.title_.textContent"))
    a.click('[data-page="programs"]')
    a.js("programs.api.id='mi';apiDoor.key.click()")
    a.write("#mi input", str(NEW))
    a.js("apiDoor.more.querySelector('button').click()")
    ok(
        "another port for both",
        a.until(f"set.api.port==={NEW}&&set.api.served", 5)
        and not shut_(NEW)
        and shut_(M)
        and call(NEW, "made-up", "ListTriggerableActions") == call(G, "made-up", "ListTriggerableActions"),
        a.js("JSON.stringify(set.api)"),
    )
    a.js("apiDoor.key.click()")
    a.write("#mi input", str(SP))
    a.js("apiDoor.more.querySelector('button').click()")
    ok(
        "a taken port changes nothing",
        a.until("!!set.api.problem", 5) and a.js(f"set.api.served&&set.api.port==={NEW}") and not shut_(NEW),
        a.js("JSON.stringify(set.api)"),
    )
    a.shot("mir-3")
    a.js("tell('rekey')")
    a.until("!!shown.value", 4)
    key = a.js("shown.value")

    def get(word):
        try:
            return urllib.request.urlopen(
                urllib.request.Request(f"http://127.0.0.1:{NEW}/v1/contacts", headers={"Authorization": "Bearer " + word}), timeout=5
            ).status
        except urllib.error.HTTPError as e:
            return e.code

    ok("the key opens both", get(key) == 200 and call(NEW, key, "ListTriggerableActions") == call(G, "made-up", "ListTriggerableActions"))
    ok("the game's passphrase only the mirror", get("made-up") == 401)
    a.click("#gear")
    a.js("programs.mirror.querySelector('.on').click()")
    ok(
        "off, and the API goes on",
        a.until("!set.mirror.on", 4) and get(key) == 200 and call(NEW, "made-up", "ListTriggerableActions").startswith("UNAVAILABLE"),
        call(NEW, "made-up", "ListTriggerableActions"),
    )
    a.js("window.p0=1")
    a.p.kill()
    a.p.wait()
    sleep(1)
    next_ports()
    a = win(0)
    a.until("s.screen==='home'", 8)
    a.until("set.api&&set.mirror", 4)
    ok("stays off after a restart", a.js("!set.mirror.on"), a.js("JSON.stringify([set.mirror,set.api])"))
    a.js("programs.mirror.querySelector('.on').click()")
    ok(
        "on again",
        a.until("set.mirror.on&&set.api.served", 4)
        and call(a.js("set.api.port"), "made-up", "ListTriggerableActions") == call(G, "made-up", "ListTriggerableActions"),
    )


def examples_(a, home, key):
    """The examples of the guide, by chapter, and what runs some of them as a player would: output by example, and errors."""
    import shutil

    told = T / "told" / "Verseband"
    told.mkdir(parents=True)
    for file in T.joinpath(home).glob("*.json"):
        if file.name in ("api.json", "control.json"):
            shutil.copy(file, told)
    env = {**os.environ, "LOCALAPPDATA": str(told.parent), "KEY": key}
    code = a.js("Object.fromEntries(chapters.map(e=>[e.dataset.of,[...e.querySelectorAll('pre')].map(p=>p.textContent)]))")

    def run(shell, name, parts):
        file = told.parent / f"{Path(shell).stem}-{name}.ps1"
        file.write_text("$ErrorActionPreference='Stop'; function Read-Host { $env:KEY }\n" + "\n'--next'\n".join(parts), encoding="utf-8")
        command = [shell, "-NoProfile", "-ExecutionPolicy", "Bypass", "-File", str(file)]
        done = subprocess.run(command, env=env, capture_output=True, text=True, timeout=60, creationflags=subprocess.CREATE_NO_WINDOW)
        return done.returncode, done.stdout.split("--next"), done.stderr

    return code, run, [shell for shell in (shutil.which("powershell"), shutil.which("pwsh")) if shell]


def guide():
    """The API guide in the settings: every example in it runs as it is, in both kinds of PowerShell."""
    from concurrent.futures import ThreadPoolExecutor

    no_keys()
    a = win(0)
    setup(a, "Ada", SC)
    a.click("#api-key")
    a.until("shown.value.length===43&&set.api.open", 5)
    key = a.js("shown.value")
    a.js(f"tell('control',{{on:true,port:{free()}}})")
    ok("control is open", a.until("control.open", 5), a.js("JSON.stringify(control)"))
    hold(a)
    ok("the uplink is on", a.until("cols.stations.state==='live'&&cols.stations.grant==='given'", 10), words(a))
    a.js("tell('demo',{on:true,cast:{friends:3,squad:12,strangers:3,variety:'mixed'}})")
    a.until("s.demo", 5)
    a.click("#gear")
    a.click('[data-page="guide"]')
    chapters = a.js("chapters.map(e=>e.dataset.of)")
    for n, one in enumerate(chapters):
        a.js(f"chips[{n}].click()")
        sleep(0.1)
        a.shot(f"guide-{n + 1}-{one}")
        ok(f"{one} fits", a.js("$('pages').scrollWidth<=$('pages').clientWidth&&chapters.filter(e=>!e.hidden).length===1&&chips.filter(b=>b.ariaPressed==='true').length===1"))
    a.js("chips[0].click();copy=(b,t)=>{window.copied=t}")
    a.js("chapters[0].querySelector('.example .key').click()")
    ok("Copy", "Read-Host" in a.js("copied") and a.js("copied===chapters[0].querySelector('pre').textContent"))
    code, run, shells = examples_(a, "h0", key)
    first, expected = code["start"][:2], {"start": "Demo Me: ", "strangers": "Demo ", "squad": "Demo ", "wing": "alpha", "friends": "Demo friend"}
    with ThreadPoolExecutor(3) as pool:
        jobs = [(s, n, pool.submit(run, s, n, code[n] if n == "start" else first + code[n])) for s in shells for n in expected]
    for shell, name, job in jobs:
        result, out, errors = job.result()
        ok(f"{Path(shell).stem}: {name}", result == 0 and not errors and expected[name] in out[2] and "Demo " in out[1], f"{result} {out} {errors}")
    stop, start, rest = code["control"]
    only = stop.split("\n(Invoke")[0]
    for shell in shells:
        name = Path(shell).stem
        result, out, errors = run(shell, "control", [*first, stop])
        ok(f"{name}: cut", result == 0 and "on_air" in out[2] and a.until("cols.stations.state==='up'", 4), f"{out} {errors} {words(a)}")
        result, out, errors = run(shell, "control", [*first, only, start])
        ok(f"{name}: and back", result == 0 and a.until("cols.stations.state==='live'", 4), f"{out} {errors} {words(a)}")
        result, out, errors = run(shell, "control", [*first, only, rest])
        ok(f"{name}: status and squad", result == 0 and out[3].count("True") == 3, f"{out} {errors}")
    a.click("#gear")
    a.click('[data-page="guide"]')
    a.js("guideKey.querySelector('.key').click()")
    a.click("#gear")
    a.js("page('you');licences.open=true")
    ok("the licences", a.until("licence.textContent.includes('MIT')", 5) and a.js("licences.offsetHeight>100"))
    a.click("#to-home")
    ok("to Home", a.js("s.screen==='home'"))


def guidefriend():
    """The example in the guide for what a friend shares needs a real one."""
    a, b, _ = two_games(friends=KNOW)
    hold(a)
    hold(b)
    ok("they see each other", a.until("inColumn('iff').length===1", 14) and b.until("inColumn('iff').length===1", 8))
    sleep(1.5)
    code, run, shells = examples_(a, "h0", KEYS[str(T / "h0")])
    for shell in shells:
        result, out, errors = run(shell, "friends", code["start"][:2] + code["friends"])
        ok(f"{Path(shell).stem}: what Bobby shares", result == 0 and "Bobby" in out[2] and "Bobby: allow" in out[3], f"{out} {errors}")


def panel():
    """The panel: the button beside the uplink shows and hides it. Hidden, it goes on, and so does the overlay."""
    import taskbar

    # Its settings are not in --home. The player's own panel stays as it is.
    local = T / "local"
    local.mkdir()
    env = {"LOCALAPPDATA": str(local), "VERSEBAND_PANEL_KEY_NAME": "Verseband panel test"}
    a = win(0, env=env)
    setup(a, "Ada", SC)
    pressed = lambda yes, secs=6: a.until(f"$('panel').ariaPressed==='{'true' if yes else 'false'}'", secs)
    here = lambda name="Verseband panel": taskbar.windows(None, name)
    seen = lambda name="Verseband panel": any(shown and not low for _, shown, low in here(name))
    fits = "$('foot').scrollWidth<=innerWidth&&$('foot').getBoundingClientRect().bottom<=innerHeight&&$('status').scrollHeight<=$('foot').clientHeight"
    ok("there, and off", a.js("!$('panel').hidden&&$('panel').offsetHeight===58") and pressed(False) and not here())
    a.shot("panel-1-off")
    hold(a)
    ok("the uplink is on", a.until("cols.stations.state==='live'", 8), words(a))
    a.click("#panel")
    ok("it opens", pressed(True) and poll(seen, 20), str(here()))
    ok("with the uplink as before", a.js("s.mode==='stop'&&!waiting().length"), words(a))
    window = here()[0][0]
    pid = taskbar.process(window)
    told = local / "Verseband panel/EBWebView/DevToolsActivePort"
    b = Page(a.p, told, T / "window0.txt")
    ok("without a key of the player", b.until("document.body.innerText.includes('You share only your name')", 10), b.js("document.body.innerText")[:200])
    ok("a ship's drawing is inside", b.js("new Promise(done=>{const e=document.createElement('script');e.src='ships/aegis-gladius.js';e.onload=()=>done(true);e.onerror=()=>done(false);document.head.append(e)})"))
    sleep(1)
    a.shot("panel-2-on")
    ok("still on", pressed(True, 1))
    a.click("#panel")
    ok("hidden", poll(lambda: not seen(), 4) and pressed(False), str(here()))
    sleep(2.5)
    ok("it stays hidden, and goes on", not seen() and len(here()) == 1 and pressed(False, 1))
    a.click("#panel")
    ok("the same one again", poll(seen, 4) and pressed(True) and [one[0] for one in here()] == [window], str(here()))
    taskbar.user.ShowWindow(window, 6)
    ok("minimised is off, too", pressed(False))
    a.click("#panel")
    ok("and comes back with one click", poll(seen, 4) and pressed(True), str(here()))
    a.js("tell('demo',{on:true,cast:cast()})")
    a.until("s.demo", 5)
    b.js("overlay({on:true,game:false,show:'all'})")
    ok("the overlay", poll(lambda: seen("Verseband overlay"), 10), str(here("Verseband overlay")) + b.js("JSON.stringify(mine.over)"))
    a.click("#panel")
    ok("stays without the panel", poll(lambda: not seen(), 4) and not poll(lambda: not seen("Verseband overlay"), 3))
    a.click("#panel")
    ok("shown again", poll(seen, 4) and pressed(True))
    b.shot("panel-3-itself")
    b.js("overlay({on:false})")
    b.js("tell('close')")
    ok("closed by itself", pressed(False) and poll(lambda: not here(), 5), str(here()))
    a.click("#panel")
    ok("and a new one", pressed(True) and poll(seen, 20) and taskbar.process(here()[0][0]) != pid)
    a.js("tell('demo',{on:false})")
    a.until("!s.demo", 5)
    a.js("docked(true)")
    for width in (640, 860):
        size(a, width, 198)
        sleep(0.3)
        ok(f"docked, {width} wide", a.js("$('panel').offsetWidth===52&&" + fits), a.js("JSON.stringify($('fire').getBoundingClientRect())"))
    size(a, 640, 198)
    a.shot("panel-4-docked")
    a.click("#fire")
    a.until("!on()", 5)
    sleep(0.5)
    ok("docked and off", a.js(fits), words(a))
    a.shot("panel-5-docked-off")
    a.js("docked(false)")
    size(a, 860, 870)
    sleep(0.3)
    a.shot("panel-6-home-off")
    ok("the row fits", a.js(fits))
    a.click("#gear")
    a.click('[data-page="programs"]')
    ok("nothing of it in the settings", "anel" not in a.js("$('pages').querySelector('.page.on').innerText"))
    a.click("#close")
    ok("it closes with Verseband", poll(lambda: not here(), 8), str(here()))
    a.p.wait(10)
    next_ports()
    a = win(0, env=env, more=["--no-api"])
    a.until("s.screen==='home'", 8)
    a.js("$('last-no').offsetParent&&$('last-no').click()")
    a.click("#panel")
    ok("without the API it says why", a.until("$('detail').textContent.includes('--no-api')", 4) and pressed(False, 1) and not here(), words(a))


def calls():
    """A request blinks on the taskbar and has a glint, also from another server. An update has a large bar."""
    blinks = listen()
    a, b, say = two_games()
    [hold(p) for p in (a, b)]
    ok("they see each other", a.until("inColumn('stations').length===1", 12) and b.until("inColumn('stations').length===1", 8))
    sleep(4)
    was, quiet = blinks(a), blinks(b)
    sleep(2)
    b.js("volume(25,true)")
    ok("nothing blinks before", (blinks(a), blinks(b)) == (was, quiet), f"{was} {quiet} {blinks(a)} {blinks(b)}")
    b.js("tell('minimize')")
    sleep(0.6)
    b.js(
        "window.glints=[];document.addEventListener('animationstart',e=>{if(e.animationName==='glint')e.target.closest('#wants')||glints.push([e.target.className,Math.round(performance.now())])},true)"
    )
    a.js("openDuo(inColumn('stations')[0].id,'Bob',true)")
    sleep(0.4)
    hold(a, 3.6, "#duo-go")
    ok("Bob is asked", b.until("s.pals.size===1", 8))
    ok("his icon blinks, with the sound off", poll(lambda: blinks(b) > quiet, 4), str(blinks(b)))
    ok("Ada's does not", blinks(a) == was, f"{was} {blinks(a)}")
    show_(b)
    ok("the key has a glint", b.until("glints.some(g=>g[0].includes('ask'))", 5))
    sleep(0.55)
    b.shot("calls-1-key")
    sleep(7)
    ok("no scrollbar from it", b.js("(l=>l.scrollWidth<=l.clientWidth)(document.querySelector('.person .ask').parentElement.parentElement)"))
    ok("it rests in between", 2 <= b.js("glints.length") <= 4, b.js("JSON.stringify(glints)"))
    print("   blinks:", blinks(b))
    _, S2 = server(T / "srv2", free())
    add(b, S2, "Racing League")
    sleep(0.5)
    ok("on the other server's button", b.until("!!document.querySelector('.up.asks')", 4))
    b.js("glints.length=0")
    ok("with a glint too", b.until("glints.some(g=>g[0].includes('up asks'))", 5), b.js("JSON.stringify(glints)"))
    sleep(0.55)
    b.shot("calls-2-other")
    up = lambda t, x, y, n: b.js(
        "receive(" + json.dumps({"is": "update", "title": t, "text": x, "yes": y, "no": n, "watch": True, "note": "", "mine": "0.9.0"}) + ")"
    )
    up("Update available", "Verseband 9.9.9 is out. You have 0.9.0.", "Update now", "Download page")
    sleep(0.3)
    ok("the bar is large", b.js("$('news').offsetHeight>=64&&$('news-yes').offsetHeight>=44"))
    b.shot("calls-3-update")
    up("Updating", "Downloading version 9.9.9: 42 %", "", "Cancel")
    sleep(0.2)
    b.shot("calls-4-loading")
    up("Update failed", "GitHub cannot be reached right now. Check your connection, then try again.", "Try again", "Download page")
    b.js("docked(true)")
    size(b, 640, 198)
    sleep(0.4)
    b.shot("calls-5-docked")
    ok(
        "docked, the uplink stays free",
        b.js("!$('news').offsetHeight&&$('fire').getBoundingClientRect().bottom<=198&&$('dock').offsetWidth>70"),
        b.js("JSON.stringify($('fire').getBoundingClientRect())"),
    )
    b.js("docked(false)")
    ok("whole again", b.js("$('news').offsetHeight>=64"))


def blink():
    """Telemetry without an uplink blinks on the taskbar. With one it does not, and nothing starts by itself."""
    blinks = listen()
    a, b, say = two_games()
    there = lambda p, yes, secs=14: p.until(f"!!s.now&&!!s.now.game==={'true' if yes else 'false'}", secs)
    again = lambda k, port: (use(f"scene-{PART}-{k}.txt"), fake(port, 60))
    [p.js("tell('minimize')") for p in (a, b)]
    sleep(1)
    # The game that was found at the start may still blink.
    seen, since = None, time.time()
    while time.time() < since + 3:
        if seen != (seen := (blinks(a), blinks(b))):
            since = time.time()
    one, two_ = seen
    stopgame(G + 1)
    ok("the game is closed", there(a, False))
    sleep(1)
    ok("that does not blink", blinks(a) == one, f"{one} {blinks(a)}")
    again("a", G + 1)
    ok("the game is back", there(a, True))
    ok("it blinks", poll(lambda: blinks(a) > one, 4), f"{one} {blinks(a)}")
    sleep(8)
    n = blinks(a)
    sleep(4)
    ok("a few times only", blinks(a) == n and n - one <= 10, f"{one} {n} {blinks(a)}")
    ok("no uplink from it", a.js("!on()"), words(a))
    ok("Bob's icon is quiet", blinks(b) == two_, f"{two_} {blinks(b)}")
    print("   blinks:", n - one)
    say("a", "-", "foot||")
    sleep(3)
    say("a", "Ada_L")
    sleep(4)
    ok("menu and back is no start", blinks(a) == n, str(blinks(a)))
    show_(b)
    hold(b)
    ok("Bob is on", b.until("cols.stations.state==='live'", 8), words(b))
    b.js("tell('minimize')")
    sleep(0.8)
    two_ = blinks(b)
    stopgame(G + 2)
    ok("his game is closed", there(b, False))
    again("b", G + 2)
    ok("and back", there(b, True))
    sleep(3)
    ok("with an uplink it stays quiet", blinks(b) == two_ and b.js("on()"), f"{two_} {blinks(b)} " + words(b))


def startup():
    """Verseband with Windows: an entry of the menu. It opens minimized and starts no uplink."""
    import winreg

    import taskbar

    base = os.environ["VERSEBAND_TEST_STARTUP"]
    real = r"Software\Microsoft\Windows\CurrentVersion"

    def value(root, key="Run"):
        try:
            return winreg.QueryValueEx(winreg.OpenKey(winreg.HKEY_CURRENT_USER, root + "\\" + key), "Verseband")[0]
        except OSError:
            return None

    before = value(real)
    a = win(0)
    setup(a, "Ada", SC)
    w = taskbar.windows(a.p.pid)
    ok("opened as always", len(w) == 1 and w[0][1:] == (True, False), str(w))
    a.click("#gear")
    sleep(0.4)
    r = a.js("[$('startup'),document.querySelector('[data-page=dev]')].map(e=>e.getBoundingClientRect().top)")
    ok(
        "below Demo mode, and off",
        r[0] > r[1] and a.js("$('startup').innerText.replace(/\\s+/g,' ')") == "Start with Windows Off",
        a.js("$('startup').innerText"),
    )
    a.shot("startup-1-off")
    page = a.js("document.querySelector('.page.on').dataset.page")
    a.click("#startup")
    ok("on", a.until("$('startup').ariaChecked==='true'", 3) and value(base) == f'"{WINDOW}" --at-login', str(value(base)))
    sleep(0.2)
    ok(
        "the page stays, and it says so",
        a.js("document.querySelector('.page.on').dataset.page") == page and "minimized" in a.js("$('who').textContent"),
        a.js("$('who').textContent"),
    )
    a.shot("startup-2-on")
    k = winreg.CreateKey(winreg.HKEY_CURRENT_USER, base + r"\Explorer\StartupApproved\Run")
    winreg.SetValueEx(k, "Verseband", 0, winreg.REG_BINARY, bytes([3] + [0] * 11))
    a.click("#to-home")
    a.click("#gear")
    ok("off in the Task Manager is off here", a.until("$('startup').ariaChecked==='false'", 3))
    a.click("#startup")
    ok("and on again", a.until("$('startup').ariaChecked==='true'", 3) and value(base, r"Explorer\StartupApproved\Run") is None)
    a.p.terminate()
    sleep(1.5)
    b = win(0, more=["--at-login"])
    w = taskbar.windows(b.p.pid)
    ok("with Windows it is minimized", len(w) == 1 and w[0][1:] == (True, True), str(w))
    sleep(2)
    ok("no uplink", b.js("!on()"), words(b))
    h = w[0][0]
    taskbar.user.ShowWindow(h, 9)
    sleep(1)
    w = taskbar.windows(b.p.pid)
    size = b.js("[innerWidth,innerHeight,document.hidden]")
    ok("and opens with its full size", w[0][1:] == (True, False) and size[0] > 600 and size[1] > 600 and not size[2], str([w, size]))
    b.shot("startup-3-opened")
    b.js("[...document.querySelectorAll('.sheet .shut')].forEach(e=>e.offsetParent&&e.click());$('last-no').offsetParent&&$('last-no').click()")
    sleep(0.4)
    b.click("#gear")
    sleep(0.3)
    b.click("#startup")
    ok("off again", b.until("$('startup').ariaChecked==='false'", 3) and value(base) is None)
    ok("the list of the player is as before", value(real) == before)
    for sub in (r"\Explorer\StartupApproved\Run", r"\Explorer\StartupApproved", r"\Explorer", r"\Run", ""):
        try:
            winreg.DeleteKey(winreg.HKEY_CURRENT_USER, base + sub)
        except OSError:
            pass
