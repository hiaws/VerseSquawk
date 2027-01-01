from driver import *


def shard():
    """People on another shard, and in the menu."""
    scene("DRAK_Cutlass_Black|Cutlass Black|")
    a, b, c = win(0), win(1, line=JOIN("made_up_2")), win(2, line=MENU)
    ok("set up", setup(a, "Ada", SC) and setup(b, "Bob", SC) and setup(c, "Eve", SC))
    a.click("#read")
    sleep(0.3)
    a.shot("shard-0-agree")
    print("  ", a.js("$('veil').innerText").replace("\n", " | ")[:1500])
    a.js("shut()")
    for w in (a, b, c):
        hold(w)
    mark = lambda w: w.js("JSON.stringify(inColumn('stations').map(m=>[m.name,m.shard??null,elsewhere(m)]))")
    ok(
        "all there, marked",
        a.until("inColumn('stations').length===2&&inColumn('stations').some(m=>m.shard)", 12)
        and mark(a) == '[["Bob","different","Different shard"],["Eve",null,"Not on a shard"]]',
        mark(a),
    )
    sleep(0.4)
    a.shot("shard-1-home")
    print("  ", a.js("$('lists').innerText").replace("\n", " | "))
    ok(
        "in the menu nobody is marked",
        c.until("inColumn('stations').length===2", 8) and c.js("inColumn('stations').every(m=>!elsewhere(m))"),
        mark(c),
    )
    a.click("#less")
    sleep(0.3)
    a.shot("shard-2-less")
    a.click("#less")
    a.click("#advanced")
    sleep(0.4)
    a.shot("shard-3-adv")
    a.click("#people .body .key")
    sleep(0.4)
    a.shot("shard-4-open")
    a.click("#to-home")
    (b.g / "Game.log").open("ab").write(JOIN("made_up_1").encode())
    ok(
        "Bob comes over",
        a.until("inColumn('stations').some(m=>m.name==='Bob'&&m.shard==='same')", 14)
        and b.until("inColumn('stations').some(m=>m.name==='Ada'&&m.shard==='same')", 8),
        mark(a),
    )
    sleep(0.3)
    a.shot("shard-5-same")
    ok("still on, no refresh", all(w.js("on()&&s.mode==='stop'") for w in (a, b, c)), words(b))


def dist():
    """How far away the others are."""
    SY = "Stanton System > Stanton > "
    at = lambda f, place, cls="DRAK_Cutlass_Black|Cutlass Black": (T / f).write_text(f"{cls}|made_up_1|{place}", encoding="utf-8")
    ONE, TWO = scene_file(), "scene-dist2.txt"
    at(ONE, SY + "Hurston > Lorville")
    at(TWO, SY + "Crusader > Orison")
    use(TWO)
    fake(G + 40, 100)
    use(ONE)
    a, b, c = win(0), win(1, gport=G + 40), win(2, gport=G + 40, line=JOIN("made_up_2"))
    ok("set up", setup(a, "Ada", SC) and setup(b, "Bob", SC) and setup(c, "Eve", SC))
    for w in (b, c):
        w.click(cell(4, 3))
        sleep(0.3)
    for w in (a, b, c):
        hold(w)
    see = lambda w: w.js("JSON.stringify(inColumn('stations').map(m=>[m.name,where(m),distance(m)]))")
    of = lambda name, d: f"inColumn('stations').some(m=>m.name==='{name}'&&distance(m)==='{d}')"
    ok("31.9 Gm", a.until(of("Bob", "31.9 Gm"), 14), see(a))
    ok("shown", a.js("document.querySelector('.person .at b')?.textContent==='31.9 Gm'"))
    ok("not on another shard", a.until(of("Eve", ""), 14), see(a))
    ok("Ada shares no place, so Bob has none", b.js(of("Ada", "")), see(b))
    sleep(0.3)
    a.shot("dist-1-far")
    a.click("#advanced")
    sleep(0.4)
    a.click("#people .body .key")
    sleep(0.4)
    a.shot("dist-2-open")
    ok("in Advanced", a.js("$('people').innerText.includes('31.9 Gm')"))
    a.click("#to-home")
    at(TWO, SY + "Hurston > Aberdeen")
    ok("a moon in Mm", a.until(of("Bob", "70 Mm"), 8), see(a))
    at(TWO, SY + "Hurston > Everus Harbor")
    ok("near", a.until(of("Bob", "Near"), 8), see(a))
    sleep(0.3)
    a.shot("dist-3-near")
    at(ONE, SY + "HUR L3")
    ok("Ada moves on", a.until("inColumn('stations').some(m=>m.name==='Bob'&&m.distance_gm>25)", 8), see(a))
    print("  ", see(a))
    at(TWO, SY[:-3])
    ok("in space there is none", a.until(of("Bob", ""), 8), see(a))
    at(TWO, "Pyro System > Pyro > Bloom")
    sleep(3)
    ok("none in another system", a.js(of("Bob", "")), see(a))
    a.click("#less")
    sleep(0.3)
    a.shot("dist-4-less")


def sites():
    """Two servers at once."""
    _, S2 = server(T / "srv2", free())
    a, b = win(0), win(1)
    setup(a, "Ada", SC)
    a.click(cell(4, 3))
    sleep(0.3)
    a.shot("sites-1-one")
    a.click("#site-edit")
    sleep(0.2)
    a.shot("sites-2-name")
    a.write("#site-name", "Home")
    a.click("#site-sheet .main")
    ok("named", a.until("$('veil').hidden&&$('site').selectedOptions[0].textContent==='Home'", 4), a.js("$('site-problem').textContent"))
    a.js("$('site').value='add';$('site').onchange()")
    sleep(0.3)
    a.shot("sites-3-add")
    a.click("#first-back")
    hold(a)
    ok("on at Home", a.until("cols.stations.state==='live'", 8), words(a))
    ok("a second one", add(a, S2, "Steven's Org Server"))
    sleep(0.3)
    ok("Home goes on", state(a, 0).endswith("live") and a.js("front.at===1&&!on()"), state(a, 0))
    a.shot("sites-4-two")
    ok("begins as every other", a.js("!cols.stations.want.place"), a.js("JSON.stringify(cols.stations.want)"))
    a.click("#new-squad")
    a.until("cols.tacnet.terms!==null")
    hold(a)
    ok("both on", a.until("cols.tacnet.state==='live'&&cols.stations.state==='live'", 8) and state(a, 0).endswith("live"), words(a))
    a.until("document.querySelectorAll('.up.on').length===2", 4)
    a.shot("sites-5-both")
    inv = a.js("s.door.invite")
    ok("each has its choice", a.js("JSON.stringify(places().map(o=>o.cols.stations.given.place))") == "[true,false]")
    setup(b, "Bob", SC)
    hold(b)
    ok("Bob is on at the first", b.until("cols.stations.state==='live'", 8))
    go(a, 0)
    ok("seen there only", a.until("inColumn('stations').some(m=>m.name==='Bob')", 6) and a.js("sites[1].own.contacts.length") == 0)
    a.shot("sites-6-home")
    b.write("#squad-code", inv)
    b.click("#join button")
    ok("asks about the server", b.until("s.sheets.includes('trust-sheet')", 5))
    sleep(0.2)
    b.shot("sites-7-trust")
    ok("what is here goes on", b.js("cols.stations.state==='live'"), words(b))
    b.click("#trust-sheet .main")
    ok("there, with the squad", b.until("front.at===1&&cols.tacnet.terms!==null&&!!cols.tacnet.squad", 5), words(b))
    sleep(0.8)
    hold(b)
    b.until("cols.tacnet.state==='live'", 8)
    one = "(l=>l.length===1&&l[0].name==='Bob'&&l[0].nets.length===2)(sites[1].own.contacts)"
    ok("the stranger and the one in the squad are one Bob", a.until(one, 14), a.js("JSON.stringify(sites[1].own.contacts.map(m=>[m.name,m.nets]))"))
    go(b, 0)
    b.click("#new-squad")
    b.until("cols.tacnet.terms!==null", 4)
    sleep(0.9)
    b.click("#fire")
    ok("one squad in total", b.until("sites[0].cols.tacnet.state==='live'&&sites[1].cols.tacnet.state==='off'", 8), state(b, 0) + state(b, 1))
    ok("the rest there goes on", b.js("sites[1].cols.stations.state==='live'"))
    sleep(0.9)
    go(b, 1)
    ok("the old code is dead", a.until("sites[1].own.door?.invite!=='%s'" % inv, 9))
    b.write("#squad-code", a.js("sites[1].own.door.invite"))
    b.click("#join button")
    b.until("cols.tacnet.terms!==null&&!!cols.tacnet.squad", 5)
    sleep(0.9)
    b.click("#fire")
    ok("and back again", b.until("sites[1].cols.tacnet.state==='live'&&sites[0].cols.tacnet.state==='off'", 8), state(b, 0) + state(b, 1))
    go(b, 0)
    go(a, 1)
    ok("Bob is in the squad there", a.until("inColumn('tacnet').some(m=>m.name==='Bob')", 6), words(a))
    ok("and he has no name here", a.js("$('lists').innerText.includes('Bob')"))

    x = read_api("h0")
    print("  ", [(c["name"], c["servers"], c["nets"]) for c in x["contacts"]], x["me"]["servers"])
    ok("the API has both", [s_["name"] for s_ in x["servers"]] == ["Home", "Steven's Org Server"] and len(x["contacts"]) == 2)
    a.click("#site-edit")
    sleep(0.2)
    ok("not removed while on", a.js("$('site-remove').disabled"))
    a.write("#site-name", "home")
    a.click("#site-sheet .main")
    ok("no two with one name", a.until("$('site-problem').textContent.includes('already')", 3))
    a.shot("sites-8-taken")
    a.click("#site-sheet .shut")
    a.click("#fire")
    ok("Stop is for this one", a.until("!on()", 5) and state(a, 0).endswith("live"), state(a, 0))
    sleep(0.3)
    a.shot("sites-9-other")
    ok("Stop all is there", a.js("!$('halt').hidden&&$('halt').textContent==='Cut all'"))
    sleep(0.8)
    hold(a)
    a.until("cols.tacnet.state==='live'", 8)
    sleep(0.6)
    a.click("#gear")
    sleep(0.2)
    a.shot("sites-10-settings")
    a.click("#close")
    a.p.wait(12)
    next_ports()
    a = win(0)
    ok("as last time, on both", a.until("s.sheets.includes('last')&&s.recall.length===3", 10), a.js("JSON.stringify(s.recall)"))
    a.until("!lastBusy()", 6)
    sleep(0.4)
    a.shot("sites-11-last")
    hold(a, 1.6, "#last-go")
    ok(
        "one hold for both",
        a.until("sites.every(o=>o.cols.stations.state==='live')&&sites[1].cols.tacnet.state==='live'", 10),
        state(a, 0)
        + state(a, 1)
        + a.js("JSON.stringify([s.now?.game,s.said,s.problem,sites.map(o=>NETS.map(n=>[o.cols[n].again,o.cols[n].down]))])"),
    )
    sleep(0.8)
    a.click("#halt")
    sleep(1.3)
    ok("a click on Cut all ends nothing, and says why", a.js("ups().length===2&&s.said==='Hold Cut all for a second.'"), a.js("s.said"))
    hold(a, 0.5, "#halt")
    ok("half a second neither", a.js("ups().length") == 2)
    a.js("$('halt').focus()")
    key = lambda kind: a.call("Input.dispatchKeyEvent", type=kind, key="Enter", code="Enter", windowsVirtualKeyCode=13)
    key("keyDown")
    sleep(0.3)
    key("keyUp")
    sleep(0.5)
    ok("nor a short Enter", a.js("ups().length") == 2)
    a.mouse("mousePressed", "#halt")
    sleep(0.6)
    a.shot("sites-halt")
    sleep(0.2)
    early = a.js("ups().length")
    sleep(0.5)
    ok("Cut all after a second", early == 2 and a.until("!ups().length", 6), state(a, 0) + state(a, 1))
    a.mouse("mouseReleased", "#name")
    sleep(0.4)
    ok("letting go does nothing more", a.js("s.said") != "Hold Cut all for a second.", a.js("s.said"))
    a.until("sites.every(o=>o.cols.stations.terms!==null)", 5)
    sleep(0.8)
    go(a, 1)
    a.click("#site-edit")
    sleep(0.2)
    a.click("#site-remove")
    sleep(0.6)
    a.click("#site-remove")
    ok("removed", a.until("places().length===1&&front.at===0", 4), a.js("$('site-problem').textContent"))
    ok(
        "and back again, by an invite",
        add(a, b.js("sites[1].own.door.invite"), "Again")
        and a.until("cols.tacnet.terms!==null&&!!cols.tacnet.squad", 4)
        and a.js("front.name==='Again'&&places().length===2"),
        a.js("JSON.stringify(places().map(o=>[o.at,o.name]))"),
    )


def five():
    """Five servers at once, and a sixth is refused."""
    codes = [server(T / f"s{i}", free())[1] for i in range(5)]
    a = win(0)
    setup(a, "Ada", SC)
    a.click("#site-edit")
    a.write("#site-name", "Main")
    a.click("#site-sheet .main")
    sleep(0.4)
    for i, c in enumerate(codes):
        ok(f"added {i + 2}", add(a, c, ["Steven's Org Server", "Racing League", "Medics", "Salvage crew with a long name", "Sixth"][i]))
    for i in range(5):
        go(a, i)
        sleep(0.2)
        hold(a)
        ok(f"on {i + 1}", a.until("cols.stations.state==='live'", 8), words(a))
    a.shot("six-1-five")
    go(a, 5)
    sleep(0.3)
    a.shot("six-2-full")
    ok("no sixth", a.js("$('fire').disabled&&$('detail').textContent.includes('The limit is 5')"), words(a))
    a.js("tell('hold',{on:true});tell('agree',{net:'stations',terms:cols.stations.terms});tell('hold',{on:false})")
    sleep(1.2)
    ok(
        "nor by a mistake of the page",
        state(a, 5) == "off,off,off" and "5 servers" in a.js("s.problem+s.said+$('detail').textContent"),
        words(a) + a.js("s.problem"),
    )
    ok("the server heard nothing", a.js("sites[5].own.contacts.length") == 0)
    size(a, 800, 600)
    sleep(0.3)
    a.shot("six-3-small")
    size(a, 640, 198)
    sleep(0.3)
    a.shot("six-4-dock")
    a.click(".up:nth-child(2)")
    ok("a click shows it", a.until("front.at===1", 3))
    sleep(0.9)
    a.click("#fire")
    a.until("!on()", 5)
    size(a, 860, 870)
    go(a, 5)
    hold(a)
    ok("room again", a.until("cols.stations.state==='live'", 8), words(a))
    hold(a, 1.2, "#halt")
    ok("all stop", a.until("!ups().length", 6))


def live():
    """The movement on the keys of the servers, and what it costs."""
    _, S2 = server(T / "srv2", free())
    a = win(0)
    setup(a, "Ada", SC)
    hold(a)
    a.until("cols.stations.state==='live'", 8)
    add(a, S2, "Racing League")
    hold(a)
    a.until("cols.stations.state==='live'", 8)
    sleep(0.5)
    anim = lambda: a.js(
        "document.getAnimations().filter(x=>x.animationName&&x.playState==='running').map(x=>x.effect.target.closest('.up')?'chip':x.effect.target.closest('#lamp')?'sign':'').filter(Boolean).sort().join()"
    )
    ok("the sign moves, no chip does", poll(lambda: anim() == "sign,sign", 7), anim())
    a.js("pulse()")
    a.shot("live-0")
    ok("and rest in between", poll(lambda: anim() == "", 3))

    def cpu(secs=6):
        code = (
            "$all=Get-CimInstance Win32_Process|select ProcessId,ParentProcessId;$ids=@(%d);do{$n=$ids.Count;$ids+=@($all|?{$ids -contains $_.ParentProcessId -and $ids -notcontains $_.ProcessId}|%%{$_.ProcessId})}while($ids.Count -gt $n);function T{(Get-Process -Id $ids -ea 0|measure -Sum {$_.TotalProcessorTime.TotalMilliseconds}).Sum};$x=T;$w=[Diagnostics.Stopwatch]::StartNew();Start-Sleep %d;$d=(T)-$x;[math]::Round($d/$w.ElapsedMilliseconds*100,1)"
            % (a.p.pid, secs)
        )
        return subprocess.run(["pwsh", "-NoProfile", "-Command", code], capture_output=True, text=True).stdout.strip()

    rule = lambda t: a.js(f"document.styleSheets[0].insertRule('{t}',document.styleSheets[0].cssRules.length)")
    drop = lambda: a.js("document.styleSheets[0].deleteRule(document.styleSheets[0].cssRules.length-1)")
    one = cpu(10)
    rule(".up::after,.up i::after{animation:none!important}")
    two_ = cpu(10)
    rule("*,::before,::after{animation:none!important}")
    three = cpu(10)
    drop()
    drop()
    print("   CPU % of one core: all", one, "| no chips", two_, "| nothing moves", three)
    a.js("window.played=[];const was=Sound.play.bind(Sound);Sound.play=(n,v)=>{played.push(n);return was(n,v)};1")
    scene("AEGS_Gladius|Gladius|made_up_1")
    ok("colours follow the ship", a.until("s.cls==='AEGS_Gladius'", 6))
    scene("foot")
    a.until("!s.cls", 6)
    scene(CUT)
    a.until("s.cls==='DRAK_Cutlass_Black'", 6)
    sleep(0.5)
    ok("getting in makes no sound", a.js("played.join()") == "", a.js("played.join()"))
    srv.kill()
    ok("one without its server stands still", a.until("document.querySelectorAll('.up.down').length===1", 30))
    ok("the sign goes on for the other", poll(lambda: anim() == "sign,sign", 5), anim())
    a.shot("live-down")


def versions():
    """The server ends and comes back. The window says which version it has, and what to do about an old one."""
    VERSION = version("server/Cargo.toml")
    a = win(0)
    setup(a, "Ada", SC)
    a.click("#new-squad")
    a.until("cols.tacnet.terms!==null")
    hold(a)
    ok("on", a.until("cols.tacnet.state==='live'&&cols.stations.state==='live'", 10), words(a))
    ok(
        "the server's version arrives",
        a.js("JSON.stringify(s.met)") == a.js("JSON.stringify({...s.met,version:'%s',fit:'good'})" % VERSION),
        a.js("JSON.stringify(s.met)"),
    )
    a.until("s.door")
    before = a.js("s.door.code")
    srv.kill()
    ok("it sees the server go", a.until("cols.tacnet.down", 12), words(a))
    _, code = server(T / "srv", SP)
    ok("it has the same code after a restart", code == SC)
    ok(
        "back by itself, in the same squad",
        a.until("cols.tacnet.state==='live'&&Object.values(cols).every(c=>!c.down)", 40) and a.js("s.door.code") == before,
        words(a),
    )
    sleep(0.3)
    ok("the chip says the version", VERSION in a.js("document.querySelector('.up').title"), a.js("document.querySelector('.up').title"))
    a.click("#gear")
    sleep(0.3)
    ok("the settings say it", f"Version {VERSION}, compatible." in a.js("you.server.says.textContent"), a.js("you.server.says.textContent"))
    a.shot("vers-1")
    a.click("#to-home")
    sleep(0.3)
    a.js("receive({is:'met',site:front.at,net:'stations',terms:1,version:'0.9.0',fit:'app'})")
    a.js("receive({is:'update',text:'Verseband 9.9.9 is out.',yes:'Update now',no:'Download page',watch:true,note:'',mine:'0.7.0'})")
    sleep(0.3)
    ok("the update is the next step", a.js("$('news-yes').classList.contains('need')"), a.js("JSON.stringify([s.met,$('news-yes').hidden])"))
    a.shot("vers-2")
    a.js("receive({is:'met',site:front.at,net:'stations',terms:1,version:'0.9.0',fit:'good'})")
    ok("and not any more", not a.js("$('news-yes').classList.contains('need')"))


def logo():
    """The logo moves only when something is sent."""
    _, S2 = server(T / "srv2", free())
    a = win(0)
    setup(a, "Ada", SC)
    clip = lambda n, w=430: a.shot(n, clip={"x": 0, "y": 0, "width": w, "height": 100, "scale": 3})
    a.js(
        "window.beats=[];new MutationObserver(r=>r.forEach(x=>{if(x.target.classList.contains('beat'))beats.push(x.target.id||x.target.className)})).observe(document.body,{subtree:true,attributes:true,attributeFilter:['class']})"
    )
    clip("logo-off")
    sleep(4)
    ok("off: the sign is still", not a.js("beats.includes('lamp')"))
    add(a, S2, "Racing League")
    hold(a)
    a.until("cols.stations.state==='live'", 8)
    go(a, 0)
    ok("another one is on, this one is not", a.js("!on()&&body.dataset.any==='on'"), words(a))
    a.js("beats.length=0")
    sleep(3.6)
    ok("the sign pulses", a.js("beats.includes('lamp')"), a.js("beats.join()"))
    ok("and so does the connected server", a.js("beats.some(b=>b.includes('up on'))"), a.js("beats.join()"))
    a.js(
        "window.rings=[];document.addEventListener('animationstart',e=>rings.push(e.animationName+' '+(e.target.closest('.up')?.className??'')),true)"
    )
    sleep(3.6)
    ok("with a ring", a.js("rings.some(r=>r.startsWith('ring up on'))"), a.js("rings.join()"))
    sleep(0.2)
    ok("and rests in between", a.until("[...document.querySelectorAll('.up')].every(u=>!u.getAnimations({subtree:true}).length)", 3))
    a.js("pulse()")
    [(sleep(0.3), clip(f"logo-on-{i}", 860 if i == 4 else 430)) for i in range(5)]
    sleep(2)
    a.js("document.querySelectorAll('.up')[0]")
    a.shot("logo-page")
    a.js("docked(true)")
    size(a, 640, 198)
    sleep(0.4)
    a.shot("logo-docked")


def tabs():
    """Friends on another server and where the squad is, on the keys of the servers. One squad in total."""
    _, S2 = server(T / "srv2", free())
    know((0, "Bobby", 1), (0, "Evie", 2), (1, "Adele", 0), (2, "Adele", 0))
    a, b, c = win(0), win(1), win(2)
    setup(a, "Ada", SC)
    setup(b, "Bob", SC)
    setup(c, "Eve", SC)
    up = lambda w, n: w.js(f"document.querySelectorAll('.up')[{n}]?.innerText.replace(/\\s+/g,' ')??''")
    why = lambda w, n: w.js(f"document.querySelectorAll('.up')[{n}]?.title??''")
    a.click("#site-edit")
    a.write("#site-name", "Home")
    a.click("#site-sheet .main")
    sleep(0.4)
    for w in (a, b, c):
        w.until("cols.iff.terms!==null", 5)
        hold(w)
    ok("all on", all(w.until("cols.iff.state==='live'", 8) for w in (a, b, c)))
    for w in (a, b):
        add(w, S2, "Second")
        w.until("cols.iff.terms!==null", 5)
        hold(w)
        w.until("cols.iff.state==='live'", 8)
    ok(
        "Bob is on both, Evie only at Home",
        a.until("sites[0].own.contacts.filter(m=>m.friend&&!m.lost).length===2&&sites[1].own.contacts.filter(m=>m.friend&&!m.lost).length===1", 14),
    )
    ok(
        "from the second, one more at Home",
        a.until("document.querySelectorAll('.up')[0].querySelector('[data-net=iff]')?.textContent==='+1'", 4),
        up(a, 0),
    )
    ok("with the name", "1 more friend online: Evie." in why(a, 0), why(a, 0))
    ok("not on the own", "+" not in up(a, 1) and "online" not in why(a, 1))
    a.shot("tabs-1")
    go(a, 0)
    ok("from Home, nobody new", "+" not in up(a, 0) + up(a, 1), up(a, 0) + up(a, 1))
    ok("no squad yet", a.js("!document.querySelector('.up [data-net=tacnet]')"))
    a.click("#new-squad")
    a.until("cols.tacnet.terms!==null")
    ok("nothing to leave", "You leave" not in a.js("document.body.innerText"))
    sleep(0.6)
    a.click("#fire")
    ok("a squad at Home", a.until("cols.tacnet.state==='live'&&!!s.door", 8), words(a))
    sleep(0.3)
    ok(
        "the mark",
        a.js(
            "!!document.querySelectorAll('.up')[0].querySelector('[data-net=tacnet]')&&!document.querySelectorAll('.up')[1].querySelector('[data-net=tacnet]')"
        )
        and "Your squad is here." in why(a, 0),
    )
    inv = a.js("s.door.code")
    b.js("go(sites[0])")
    sleep(0.9)
    b.write("#squad-code", inv)
    b.click("#join button")
    b.until("cols.tacnet.terms!==null", 6)
    sleep(0.6)
    b.click("#fire")
    ok("Bob is in it", a.until("inColumn('tacnet').length===1||s.contacts.some(m=>m.group)", 12))
    go(a, 1)
    sleep(0.3)
    a.shot("tabs-2-squad")
    ok("still marked from the other", a.js("!!document.querySelectorAll('.up')[0].querySelector('[data-net=tacnet]')"))
    ok(
        "the column says what joining costs",
        a.js("$('squad-says').textContent") == "Joining a squad here, you leave your squad on Home.",
        a.js("$('squad-says').textContent"),
    )
    a.write("#squad-code", "ZZZZZ-ZZZZ")
    a.click("#join button")
    a.until("cols.tacnet.terms!==null", 6)
    sleep(0.6)
    ok("and so does the bottom", "You leave your squad on Home." in a.js("$('detail').textContent"), a.js("$('detail').textContent"))
    a.shot("tabs-3-leaves")
    a.click("#fire")
    sleep(4)
    ok(
        "a wrong code costs nothing",
        a.js("sites[0].cols.tacnet.state") == "live" and b.js("s.contacts.some(m=>m.group&&!m.lost)"),
        state(a, 0) + state(a, 1) + words(a),
    )
    a.shot("tabs-4-wrong")
    a.js("shut();leaveSquad();render()")
    sleep(0.8)
    ok("the one at Home is still there", a.js("sites[0].cols.tacnet.state") == "live")
    a.click("#new-squad")
    a.until("cols.tacnet.terms!==null", 6)
    sleep(0.8)
    a.click("#fire")
    ok("a new one here", a.until("cols.tacnet.state==='live'", 8), words(a))
    ok("ends the other", a.until("sites[0].cols.tacnet.state==='off'", 6) and a.js("sites[0].cols.iff.state") == "live", state(a, 0))
    ok("and says so", a.until("$('detail').textContent==='You left your squad on Home.'", 3), a.js("$('detail').textContent"))
    ok("Bob hears it at once, and leads", b.until("!s.contacts.some(m=>m.group)&&!!s.nets.tacnet?.lead", 5), see(b))
    sleep(0.3)
    ok(
        "the mark has moved",
        a.js(
            "!document.querySelectorAll('.up')[0].querySelector('[data-net=tacnet]')&&!!document.querySelectorAll('.up')[1].querySelector('[data-net=tacnet]')"
        ),
    )
    a.shot("tabs-5-moved")
    # Stopped, with the place kept, it is still the one that would be left.
    sleep(0.8)
    a.click("#fire")
    a.until("!on()", 5)
    go(a, 0)
    ok("a kept place counts, too", "you leave your squad on Second" in a.js("$('squad-says').textContent"), a.js("$('squad-says').textContent"))
    c.click("#fire")
    ok("Evie is gone", a.until("sites[0].own.contacts.filter(m=>m.friend&&!m.lost).length===1", 12))


def swap():
    """Bob goes back and forth between two squads. How long until Ada sees him, and until he sees her?"""
    _, S2 = server(T / "srv2", free())
    a, b = win(0), win(1)
    setup(a, "Ada", SC)
    setup(b, "Bob", SC)
    a.click("#new-squad")
    a.until("cols.tacnet.terms!==null")
    hold(a)
    a.until("!!s.door", 8)
    hold(b)
    add(b, S2, "Second")
    hold(b)
    b.until("cols.stations.state==='live'", 8)
    go(b, 0)
    for n in range(6):
        b.js("go(sites[0])")
        sleep(0.8)
        code = a.js("s.door.code")
        b.write("#squad-code", code)
        b.click("#join button")
        b.until("cols.tacnet.terms!==null", 6)
        sleep(0.6)
        t = time.time()
        b.click("#fire")
        r = a.until("inColumn('tacnet').some(m=>m.name==='Bob'&&!m.lost)", 14)
        t1 = time.time() - t
        q = b.until("inColumn('tacnet').some(m=>m.name==='Ada'&&!m.lost)", 8)
        ok(
            f"{n}: there after {t1:.1f} s, both after {time.time()-t:.1f} s",
            r and q and t1 < 4,
            see(a) + words(a) + a.js("JSON.stringify(s.nets.tacnet)") + " || " + see(b) + words(b) + b.js("JSON.stringify(s.nets.tacnet)"),
        )
        b.js("go(sites[1])")
        sleep(0.8)
        b.click("#new-squad")
        b.until("cols.tacnet.terms!==null", 6)
        sleep(0.6)
        t = time.time()
        b.click("#fire")
        r = a.until("!inColumn('tacnet').length", 8)
        t1 = time.time() - t
        q = a.until(f"s.door?.code!=='{code}'", 12)
        print(f"PASS   gone after {t1:.1f} s, new code after {time.time()-t:.1f} s" if r and q else "FAIL gone", flush=True)


def more():
    """The same friend on two servers is one contact. Another callsign stops both."""
    _, S2 = server(T / "srv2", free())
    know(*KNOW)
    a, b = win(0), win(1)
    setup(a, "Ada", SC)
    setup(b, "Bob", SC)
    for p in (a, b):
        p.until("cols.iff.terms!==null", 4)
        hold(p)
        ok("friends on, first server", p.until("cols.iff.state==='live'", 8), words(p))
        add(p, S2, "Second")
        ok("the friend is known there", p.js("s.friends.length===1") and p.until("cols.iff.terms!==null", 4))
        hold(p)
        ok("friends on, second server", p.until("cols.iff.state==='live'", 8), words(p))
    ok("seen on both", a.until("sites.every(o=>o.own.contacts.some(m=>m.name==='Bobby'))", 10))
    t0 = time.time()
    poll(lambda: len(read_api("h0")["contacts"]) == 1, 18)
    print("   joined after", round(time.time() - t0, 1))
    x = read_api("h0")
    ok(
        "one contact in the API",
        [(c["name"], sorted(c["servers"])) for c in x["contacts"]] == [("Bob", ["127.0.0.1:%d" % SP, "Second"])],
        str([(c["name"], c["friend_name"], c["nets"], c["servers"], c["lost"]) for c in x["contacts"]])
        + a.js("JSON.stringify(sites.map(o=>o.own.contacts.map(m=>[m.name,m.friend_name,m.nets,m.lost])))"),
    )
    a.shot("more-1")
    a.click("#advanced")
    sleep(0.3)
    a.click("#people .body .key")
    sleep(0.4)
    a.shot("more-2-friend")
    a.click("#to-home")
    sleep(0.3)
    a.click("#gear")
    sleep(0.2)
    a.js("you.name.querySelector('.key').click()")
    sleep(0.2)
    a.shot("more-3-callsign")
    a.write("#callsign", "Ida")
    a.click("#go-on")
    ok("another callsign stops both", a.until("!ups().length", 6) and state(a, 0) == state(a, 1) == "off,off,off", state(a, 0) + state(a, 1))
    a.until("s.screen==='home'||s.next", 4)
    if a.js("!!s.next"):
        a.click("#go-on")
    ok("nothing starts by itself", not a.until("ups().length>0", 2))
    ok(
        "Bob sees nobody",
        b.until("sites.every(o=>o.own.contacts.every(m=>m.lost)||!o.own.contacts.length)", 6),
        b.js("JSON.stringify(sites.map(o=>o.own.contacts.map(m=>[m.name,m.lost])))"),
    )
