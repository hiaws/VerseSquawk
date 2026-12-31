from driver import *


def hands():
    """Remote control between two friends: allow, press, ask, and the alarm."""
    use("scene-hands.txt")
    GB = G + 1
    fake(GB, 100)
    for g in (G, GB):
        (T / f"pressed-{g}.txt").write_text("")
        (T / f"answer-{g}.txt").write_text("1")
    pressed = lambda g=G: [l.split()[1:3] for l in (T / f"pressed-{g}.txt").read_text().splitlines()]
    for n in (0, 1):
        (T / f"h{n}").mkdir()
        (T / f"h{n}" / "dev.conf").write_text(CONSENT + "\r\n")
    know(*KNOW, ports={1: GB})
    a, b = win(0), win(1, gport=GB)
    setup(a, "Ada", SC)
    setup(b, "Bob", SC)
    a.until("cols.iff.terms!==null")
    a.click("#advanced")
    a.click("#people .body .key")
    sleep(0.3)
    a.js("document.querySelector('.risk .key').click()")
    sleep(0.3)
    a.js("document.querySelector('.warning .hold,.warning .holds').id='go'")
    a.shot("hands-1-warning")
    a.js("$('go').scrollIntoView({block:'center'})")
    sleep(0.2)
    a.shot("hands-1-risk")
    hold(a, 5.6, "#go")
    ok("risk taken", a.until("hands.risk", 3))
    sleep(0.3)
    pick = lambda at, r: a.js(f"document.querySelector('[data-right=\\'{at} {('off','ask','yes')[r]}\\']').click()")
    pick(1, 2)
    pick(0, 1)
    pick(6, 2)
    sleep(0.3)
    ok("waits", a.js("moreRights('Bobby').length===3&&may('Bobby').every(r=>r==='off')"))
    a.shot("hands-2-waits")
    a.js("want('Bobby',new Set([1,2]))")
    sleep(0.6)
    a.js("want('Bobby',null)")
    sleep(0.6)
    ok("a click on a value gives no controls", a.js("moreRights('Bobby').length===3&&may('Bobby').every(r=>r==='off')"))
    a.js("document.querySelector('.waits .hold,.waits .holds').id='give'")
    a.js("$('give').scrollIntoView({block:'center'})")
    sleep(0.2)
    a.shot("hands-2-allow")
    a.click("#give")
    sleep(0.3)
    ok("a click is not enough", a.js("may('Bobby').every(r=>r==='off')"))
    hold(a, 3, "#give")
    ok("given", a.until("may('Bobby').filter(r=>r!=='off').length===3", 3))
    a.click("#to-home")
    sleep(0.4)
    a.click("#read")
    sleep(0.2)
    a.shot("hands-3-agree")
    ok("the sheet says it", a.js("$('agree-lines').textContent.includes('Bobby may use controls')"))
    a.click("#agree .shut")
    hold(a)
    hold(b)
    ok("both on", a.until("cols.iff.state==='live'", 8) and b.until("cols.iff.state==='live'", 8), words(a))
    b.click("#advanced")
    b.click("#people .body .key")
    ok(
        "Bob sees keys",
        b.until("document.querySelectorAll('.presses .key').length===3&&![...document.querySelectorAll('.presses .key')].some(k=>k.disabled)", 14),
    )
    b.shot("hands-4-yours")
    push = lambda t: b.js(f"[...document.querySelectorAll('.presses .key')].find(k=>k.textContent.includes('{t}')).click()")
    push("Landing gear")
    ok("pressed once", poll(lambda: len(pressed()) == 1, 6), str(pressed()))
    ok("Ada is told", a.until("!over.hidden&&over.textContent.includes('Bobby is at your controls')", 4))
    ok("Bob hears", b.until("document.querySelector('[role=status]:not(#title)')&&$('people').textContent.includes('The game took it')", 8))
    a.shot("hands-5-panel")
    b.shot("hands-6-answer")
    sleep(1.2)
    push("Lights")
    ok("asks", a.until("over.textContent.includes('Bobby asks')", 6))
    sleep(0.9)
    a.click("#over .yes")
    ok("Ada does it", poll(lambda: len(pressed()) == 2, 5), str(pressed()))
    sleep(1.5)
    b.js("[...document.querySelectorAll('.presses .key')].find(k=>k.textContent.includes('Self')).id='boom'")
    a.js("volume(25,true)")
    hold(b, 3.1, "#boom")
    ok("the alarm", a.until("!!hands.alarm&&over.textContent.includes('Self-destruct')", 6), str(pressed()))
    sleep(0.5)
    a.shot("hands-7-alarm")
    a.js("[...over.querySelectorAll('.key')].find(k=>k.textContent==='End the alarm').click()")
    ok("ends", a.until("!hands.alarm", 3))
    sleep(0.3)
    a.js("over.querySelector('.white').id='take'")
    a.click("#take")
    ok("control back", a.until("may('Bobby').every(r=>r==='off')", 3))
    ok("Bob's keys are gone", b.until("!document.querySelectorAll('.presses .key').length", 14))
    ok("own game never pressed", not pressed(GB))
    a.click("#over .tall")
    ok("clear", a.until("over.hidden", 3))
    sleep(0.3)
    a.shot("hands-8-after")


def pair(scene_, first=None, second=None):
    use(scene_)
    GB = G + 1
    fake(GB, 100)
    for g in (G, GB):
        (T / f"pressed-{g}.txt").write_text("")
        (T / f"answer-{g}.txt").write_text("1")
    for n in (0, 1):
        (T / f"h{n}").mkdir(exist_ok=True)
        (T / f"h{n}" / "dev.conf").write_text(CONSENT)
    know(*KNOW, ports={1: GB})
    a, b = win(0, program=first), win(1, gport=GB, program=second)
    setup(a, "Ada", SC)
    setup(b, "Bob", SC)
    return a, b


did = lambda g=None: [l.split()[1:3] for l in (T / f"pressed-{g or G}.txt").read_text().splitlines()]


def openrisk(a):
    a.until("cols.iff.terms!==null")
    a.click("#advanced")
    a.click("#people .body .key")
    sleep(0.3)
    a.js("document.querySelector('.risk .key').click()")
    sleep(0.3)


def takerisk(a):
    a.js("document.querySelector('.warning .hold,.warning .holds').id='go'")
    hold(a, 5.6, "#go")


def give_(a, secs=3):
    a.js("document.querySelector('.waits .hold,.waits .holds').id='give'")
    a.js("$('give').scrollIntoView({block:'center'})")
    sleep(0.2)
    a.shot("hands-2-allow")
    hold(a, secs, "#give")


def pickone(b, label, words):
    return b.js(
        f"(()=>{{const r=[...document.querySelectorAll('.pick')].find(p=>p.firstChild.textContent==='{label}'),o=[...r.children[1].options].find(o=>o.textContent==='{words}');r.children[1].value=o.value;r.children[2].click();return true}})()"
    )


def helmet():
    """The helmet: what a friend gets to know, and that nobody takes it off where you cannot breathe."""
    PUT = (
        lambda item,
        port,
        who="Test_Pilot": f"<2026-01-01T10:02:00.000Z> [Notice] <AttachmentReceived> Player[{who}] Attachment[made_up_{item}, made_up, {item}] Status[persistent] Port[{port}] Elapsed[1.5] [Team_CoreGameplayFeatures][Inventory]\r\n"
    )

    def log(*lines):
        with open(a.g / "Game.log", "ab") as f:
            f.write("".join(lines).encode())

    air = lambda how: (T / "scene-helmet.txt").write_text(f"{CUT}|||{how}")
    air("yes")
    a, b = pair("scene-helmet.txt")
    log(PUT(1, "Body_ItemPort"), PUT(5, "Armor_Helmet"), PUT(9, "Armor_Helmet", "Somebody_Else"))
    at = 158
    mine = lambda: a.js(f"adv.mine[{at}]??null")
    his = lambda: b.js(f"(adv.theirs.get('Adele')?.values??[])[{at}]??null")
    openrisk(a)
    ok("the risk text names it", "suffocate" in a.js("document.querySelector('.warning').textContent"))
    takerisk(a)
    a.until("hands.risk", 3)
    sleep(0.3)
    a.js("document.querySelector('h4.part.bad:last-of-type').scrollIntoView()")
    ok(
        "parts",
        a.js("[...document.querySelectorAll('h4.part.bad')].map(h=>h.textContent).join()") == "Can cost you the ship,Can kill you",
        a.js("[...document.querySelectorAll('h4.part')].map(h=>h.textContent).join()"),
    )
    sleep(0.3)
    a.shot("helmet-1-rights")
    a.click("#to-home")
    hold(a)
    hold(b)
    ok("both on", a.until("cols.iff.state==='live'", 8) and b.until("cols.iff.state==='live'", 8), words(a))
    a.click("#advanced")
    b.click("#advanced")
    b.click("#people .body .key")
    a.until("inColumn('iff').length===1", 12)
    sleep(1)
    ok("nobody gets it, so nobody looks", mine() is None and his() is None, str((mine(), his())))
    a.js("want('Bobby',new Set([...given('Bobby')].concat([...Array(158).keys()])))")
    sleep(0.4)
    a.click(".waits .key")
    ok("everything of 0.9.0", a.until("given('Bobby').size===158", 5), a.js("given('Bobby').size"))
    sleep(3)
    ok("still not the helmet", mine() is None and his() is None, str((mine(), his())))
    terms = lambda: a.js("cols.iff.text.map(t=>t.head+': '+t.lines.join(' ')).join(' | ')")
    ok("and the terms say so", "only looks up which shard" in terms() and "helmet" not in terms(), terms()[:300])
    a.js(f"want('Bobby',new Set([...given('Bobby'),{at}]))")
    sleep(0.4)
    ok("it waits", a.js("waits('Bobby').length>0") and mine() is None)
    a.click(".waits .key")
    ok("given", a.until(f"given('Bobby').has({at})", 4))
    ok("on, what was in the log before", b.until(f"adv.theirs.get('Adele')?.values[{at}]==='on'", 10), str((mine(), his())))
    ok("the terms say it", "whether your helmet is on" in terms() and "it only looks up" not in terms(), terms()[-900:])
    a.shot("helmet-2-given")
    b.js(
        "[...document.querySelectorAll('#people *')].find(e=>e.children.length===0&&e.textContent.startsWith('Helmet'))?.scrollIntoView({block:'center'})"
    )
    sleep(0.3)
    b.shot("helmet-3-friend")
    ok("the friend reads it", b.js("$('people').textContent.includes('Helmet, last reported')"))
    log(PUT(9, "hand_right", "Somebody_Else"))
    sleep(3)
    ok("others do not count", his() == "on")
    log(PUT(5, "hand_right"))
    ok("off", b.until(f"adv.theirs.get('Adele')?.values[{at}]==='off'", 8), his())
    a.js("want('Bobby',null)")
    ok("taken away", b.until(f"!adv.theirs.get('Adele')?.values[{at}]", 8) and a.until(f"!adv.mine[{at}]", 4), str((mine(), his())))
    tap(a, 18, "yes")
    sleep(0.3)
    give_(a)
    ok("Bob may", a.until("may('Bobby')[18]==='yes'", 3))
    key = "[...document.querySelectorAll('.presses .key')].find(k=>k.textContent.includes('Helmet on or off'))"
    ok("Bob has the key", b.until(f"!!{key}&&!{key}.disabled", 12))
    b.js(key + ".click()")
    ok("air: at once", poll(lambda: len(did()) == 1, 6) and did()[0][0] == "toggleEquipHelmet", str(did()))
    sleep(1.5)
    air("no")
    sleep(1.2)
    b.js(key + ".click()")
    ok("no air: Ada is asked", a.until("over.textContent.includes('you cannot breathe here')", 6) and len(did()) == 1, a.js("over.textContent"))
    sleep(0.9)
    a.shot("helmet-4-asks")
    a.click("#over .yes")
    ok("she does it", poll(lambda: len(did()) == 2, 5), str(did()))
    sleep(1.5)
    air("-")
    sleep(1.2)
    b.js(key + ".click()")
    ok(
        "unknown air: asked too",
        a.until("over.textContent.includes('does not say whether you can breathe')||over.textContent.includes('you cannot breathe here')", 6)
        and len(did()) == 2,
        a.js("over.textContent"),
    )
    sleep(0.9)
    a.js("[...over.querySelectorAll('.key')].find(k=>k.textContent==='Never').click()")
    ok("never takes it away", a.until("may('Bobby')[18]==='off'", 4))
    ok("nothing more was pressed", len(did()) == 2 and not did(G + 1), str(did()))


def reds():
    """The dangerous actions: the consent, and each one alone."""
    a, b = pair("scene-reds.txt")
    openrisk(a)
    a.shot("reds-0-warning")
    takerisk(a)
    ok("risk taken, all of it", a.until("hands.risk&&!hands.later.length", 3))
    sleep(0.3)
    ok(
        "25 of them, each once, all off",
        a.js(
            "document.querySelectorAll('.right').length===25&&new Set([...document.querySelectorAll('.right button')].map(x=>x.dataset.right)).size===75&&[...document.querySelectorAll('.right [aria-checked=true]')].every(x=>x.textContent==='Off')"
        ),
    )
    a.shot("reds-1-list")
    a.js("document.querySelector('h4.part.bad').scrollIntoView()")
    sleep(0.3)
    a.shot("reds-2-red")
    a.js("volume(25,true)")
    [tap(a, at, "yes") for at in range(25) if at != 7]
    tap(a, 7, "ask")
    sleep(0.3)
    ok("nothing before the hold", a.js("may('Bobby').every(r=>r==='off')&&moreRights('Bobby').length===25"))
    ok(
        "the worst is named first",
        a.js("moreText(moreRights('Bobby')).slice(0,4).join()").count("CONTROLS") == 4
        and a.js("moreRights('Bobby').slice(0,4).every(([,at])=>hands.actions[at].red)"),
        a.js("moreText(moreRights('Bobby')).slice(0,5).join()"),
    )
    a.shot("reds-3-waits")
    give_(a)
    ok("given", a.until("may('Bobby').every(r=>r!=='off')", 3), a.js("may('Bobby').join()"))
    a.click("#to-home")
    sleep(0.4)
    hold(a)
    hold(b)
    ok("both on", a.until("cols.iff.state==='live'", 8) and b.until("cols.iff.state==='live'", 8), words(a))
    b.click("#advanced")
    b.click("#people .body .key")
    ok(
        "Bob has all 25",
        b.until(
            "adv.theirs.get('Adele')?.lets?.rights.join()===Array.from({length:25},(_,i)=>i===7?'ask':'yes').join()&&![...document.querySelectorAll('.presses .key')].some(k=>k.disabled)",
            16,
        ),
        b.js("JSON.stringify(adv.theirs.get('Adele')?.lets)"),
    )
    sleep(0.3)
    b.shot("reds-4-keys")
    ok(
        "every key is there once",
        b.js(
            "(()=>{const few=document.querySelectorAll('.presses > .key').length,many=[...document.querySelectorAll('.pick select')].reduce((n,l)=>n+l.options.length,0);return few+many===hands.presses.length})()"
        ),
        b.js("hands.presses.length"),
    )

    def then(n, what, *names):
        ok(what, poll(lambda: len(did()) == n, 6) and any(x in " ".join(did()[-1]) for x in names), str(did()[-2:]))
        sleep(1.3)

    pickone(b, "Emotes", "Wave")
    then(1, "an emote", "emote_wave")
    pickone(b, "Flight assists", "G-safe")
    then(2, "G-safe", "v_ifcs_gsafe_", "v_ifcs_toggle_gforce_safety")
    ok("Ada reads which way", a.until("over.textContent.includes('G-safe')", 4), a.js("over.textContent"))
    pickone(b, "Mining, salvage", "Use up consumable 2")
    then(3, "a consumable", "v_mining_use_consumable2")
    b.js("[...document.querySelectorAll('.presses > .key')].find(k=>k.textContent.includes('Thrusters')).click()")
    then(4, "thrusters", "thrusters")
    b.js("[...document.querySelectorAll('.presses > .key')].find(k=>k.textContent.includes('Unlock the ports')).click()")
    then(5, "ports", "v_unlock_all_ports")
    b.js("[...document.querySelectorAll('.presses > .key')].find(k=>k.textContent.includes('Shields')).click()")
    ok("shields are asked for", a.until("over.textContent.includes('Bobby asks')", 6) and len(did()) == 5, a.js("over.textContent"))
    a.shot("reds-5-panel")
    sleep(0.9)
    a.click("#over .yes")
    then(6, "and Ada presses", "shields")
    a.js("over.querySelector('.white').id='take'")
    a.click("#take")
    ok("all taken back", a.until("may('Bobby').every(r=>r==='off')", 3))
    ok("Bob's keys are gone", b.until("!document.querySelectorAll('.presses .key').length", 14))
    ok("own game never pressed", not did(G + 1))


def tune():
    """From the menu of a friend to the values that only this one gets."""
    know(*KNOW)
    a, b = win(0), win(1)
    setup(a, "Ada", SC)
    setup(b, "Bob", SC)
    for p in (a, b):
        p.until("cols.iff.terms!==null")
        hold(p)
    ok("friends see each other", a.until("inColumn('iff').some(m=>m.name==='Bobby'&&!m.lost)", 14), words(a))
    a.js("[...document.querySelectorAll('.who')].find(b=>b.textContent==='Bobby').click()")
    sleep(0.3)
    labels = a.js("[...$('menu').querySelectorAll('button')].map(b=>b.textContent).join()")
    ok("the menu has it", labels == "Invite to squad,Custom values,Show what they send", labels)
    a.shot("tune-1-menu")
    a.js("[...$('menu').querySelectorAll('button')].find(b=>b.textContent==='Custom values').click()")
    sleep(0.2)
    see = "(()=>{const r=adv.known.get('iff Bobby'),g=r.give.getBoundingClientRect(),p=$('people').getBoundingClientRect();return [s.screen,adv.open,Math.round(g.top-p.top),document.activeElement.dataset.id,r.give.querySelector('h2').textContent,custom('Bobby')]})()"
    x = a.js(see)
    ok("it leads to the setting", x[0] == "people" and x[1] == "iff Bobby" and x[3] == "own" and "What Bobby gets from you" in x[4], str(x))
    ok("and changes nothing", x[5] is False)
    sleep(2.5)
    y = a.js(see)
    ok("it stays in view when the values arrive", 0 <= y[2] < 260 and y[3] == "own", str((x, y)))
    a.shot("tune-2-there")
    print(
        "  M",
        y[2],
        a.js(
            "(()=>{let e=adv.known.get('iff Bobby').give,o=[];const gr=e.getBoundingClientRect();o.push(['give',e.children.length,Math.round(gr.height)]);for(;e;e=e.parentElement)if(e.scrollHeight>e.clientHeight+1)o.push([e.id||e.className||e.tagName,getComputedStyle(e).overflowY,Math.round(e.scrollTop),e.scrollHeight,e.clientHeight]);o.push(innerWidth,innerHeight,document.visibilityState);return JSON.stringify(o)})()"
        ),
    )
    a.js("document.activeElement.click()")
    ok("Custom is chosen there", a.until("custom('Bobby')", 4))
    ok("the uplink runs on", a.js("cols.iff.state") == "live")
    a.click("#to-home")
    sleep(0.3)
    a.shot("tune-3-home")
    a.js("[...document.querySelectorAll('.who')].find(b=>b.textContent==='Bobby').click()")
    sleep(0.3)
    ok("strangers have no such entry", not any("Custom" in d for d in a.js("deeds({id:'x',name:'x'},'stations').map(d=>d[0])")))
