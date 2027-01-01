from driver import *


def join0():
    """How soon both see each other: right after the squad was made."""
    join(0)


def join1():
    """The same, with a friend."""
    join(1, True)


def join2():
    """The same, while a friend request goes out."""
    join(0, ask=True)


def join3():
    """All of that together."""
    join(0, True, True)


def join(rest=4, known=False, ask=False):
    """How long it takes until both see each other after one joins a squad that is there."""
    a, b, say = two_games(friends=((0, "Bob", 2),) if known else ())
    a.click("#new-squad")
    a.until("cols.tacnet.terms!==null")
    hold(a)
    a.until("!!s.door", 8)
    sleep(rest)
    b.write("#squad-code", a.js("s.door.code"))
    b.click("#join button")
    b.until("cols.tacnet.terms!==null", 6)
    ask and a.js("window.tick=setInterval(()=>{const m=inColumn('tacnet')[0];if(m&&m.handle){clearInterval(tick);window.asked=1;befriend(m)}},10)")
    hold(b)
    t = time.time()
    seen = {}
    while time.time() - t < 25 and len(seen) < 4:
        for k, p in (("a", a), ("b", b)):
            for net in ("tacnet", "stations"):
                if (k + net) not in seen and p.js(f"s.contacts.some(m=>m.nets.includes('{net}'))"):
                    seen[k + net] = round(time.time() - t, 1)
        sleep(0.1)
    print("  ", seen, words(b))
    print("  ", a.js("window.asked"), a.js("s.ally?.step"), b.js("s.ally?.step"))
    ok("both see each other within 3 s", len(seen) == 4 and max(seen.values()) < 3, str(seen))


def wide():
    """The menu of the status stays inside, in a wide and in a small window."""
    a, b, say = two_games(friends=KNOW)
    together_(a, b)
    a.until("inColumn('iff').length===1", 10)
    size(a, 1600, 900)
    sleep(0.6)
    a.shot("wide-1")
    a.click("#mine")
    sleep(0.4)
    a.shot("wide-2-status")
    ok(
        "menu inside",
        a.js("(()=>{const p=$('pick').getBoundingClientRect();return p.left>=0&&p.top>=0&&p.right<=innerWidth&&p.bottom<=innerHeight})()"),
    )
    a.js("closePick()")
    size(a, 800, 560)
    sleep(0.6)
    a.shot("wide-3-small")
    a.click("#fold")
    sleep(0.4)
    a.click("#mine")
    sleep(0.3)
    a.shot("wide-4-small-status")


def rows_(p):
    return p.js(
        "[...document.querySelectorAll('#lists section')[1].querySelectorAll('.team, .who')].map(e=>e.className==='team'?'['+[...e.children].slice(1).map(c=>c.textContent).filter(Boolean).join(' ')+']':e.textContent).join(' ')"
    )


def wing():
    """A squad is split up: everybody picks, who leads moves others, icons, and an invite right into a squad."""
    a, b, say = two_games()
    ok("together", together_(a, b), words(a) + words(b))
    sleep(1)
    ok(
        "nothing of it before",
        rows_(a) == "Bob"
        and not a.js("wing()")
        and a.js("$('there').innerText.includes('SQUAD: 1')||$('there').innerText.includes('Squad: 1')")
        and a.js("$('team').textContent") == "Split up",
        rows_(a) + a.js("$('there').innerText") + a.js("$('team').textContent"),
    )
    a.shot("wing-1-before")
    ok("Ada sees the ship's hull", a.until("bar(inColumn('tacnet')[0])?.[0]==='Hull'", 8), a.js("JSON.stringify(s.contacts)"))
    a.click("#team")
    sleep(0.4)
    ok("eleven rows", a.js("$('wing-rows').children.length") == 11)
    a.click("#wing-rows [data-squad=bravo] .go")
    ok("Ada is in Bravo", a.js("s.team") == "bravo" and a.js("$('wing-rows').querySelector('[data-squad=bravo] .go').ariaPressed") == "true")
    a.shot("wing-2-menu")
    ok("Bob sees a wing", b.until("wing()&&inTeam(inColumn('tacnet')[0])==='bravo'", 8), b.js("JSON.stringify(s.contacts)"))
    sleep(0.3)
    ok("Bravo is closed at Bob's", rows_(b) == "[No squad yours 0] [Bravo 1]", rows_(b))
    ok(
        "the names say wing",
        b.js("$('home').innerText.toLowerCase().includes('wing: 1 here')&&$('squad').textContent==='Wing code'"),
        b.js("$('home').innerText"),
    )
    b.shot("wing-3-bob")
    b.js("document.querySelectorAll('#lists .team')[1].click()")
    sleep(0.4)
    ok(
        "open, but brief",
        rows_(b) == "[No squad yours 0] [Bravo 1] Ada"
        and b.js(
            "brief(inColumn('tacnet')[0])&&!bar(inColumn('tacnet')[0])&&![...document.querySelectorAll('#lists section')[1].querySelectorAll('.list > *')].at(-1).textContent.includes('Hull')"
        ),
        rows_(b),
    )
    b.shot("wing-4-open")
    ok("Ada has Bob without a squad", a.until("brief(inColumn('tacnet')[0])", 3))
    a.click("#wing-rows [data-squad=delta] .icon-key")
    sleep(0.3)
    a.js("$('wing-wheel').querySelector('[data-what=capital]').onclick()")
    ok("Delta gets an icon", b.until("sign('delta')==='capital'", 8), b.js("JSON.stringify(s.nets.tacnet)"))
    a.shot("wing-5-wheel")
    a.call("Input.dispatchKeyEvent", type="keyDown", key="Escape", code="Escape", windowsVirtualKeyCode=27)
    sleep(0.2)
    ok("Escape closes it", a.js("$('wing').hidden"))
    a.js("document.querySelectorAll('#lists .team')[1].click()")
    sleep(0.3)
    a.js("document.querySelectorAll('#lists section')[1].querySelector('.who').click()")
    sleep(0.2)
    items = a.js("[...$('menu').children].map(e=>e.textContent).join(' | ')")
    ok("the menu of the leader", items.startswith("Add friend | Move to squad"), items)
    a.js("[...$('menu').children].find(e=>e.textContent==='Move to squad').click()")
    sleep(0.4)
    ok("the title says who", a.js("$('wing-title').textContent") == "Move Bob to", a.js("$('wing-title').textContent"))
    a.shot("wing-6-move")
    a.click("#wing-rows [data-squad=delta] .go")
    ok("Bob is in Delta", b.until("s.team==='delta'", 6))
    ok("and is told by whom", "Ada assigned you to Delta" in b.js("document.body.innerText"), b.js("document.body.innerText")[-400:])
    ok("Ada sees it", a.until("inTeam(inColumn('tacnet')[0])==='delta'", 8), a.js("JSON.stringify(s.contacts)"))
    sleep(6.5)
    ok("no complaint", "did not move" not in a.js("document.body.innerText"))
    b.shot("wing-7-moved")
    b.click("#team")
    sleep(0.3)
    ok(
        "Bob may only mark Delta",
        b.js("[...$('wing-rows').children].filter(e=>!e.firstChild.disabled).map(e=>e.dataset.squad).join()") == "delta",
        b.js("[...$('wing-rows').children].filter(e=>!e.firstChild.disabled).map(e=>e.dataset.squad).join()"),
    )
    b.click("#wing-rows [data-squad=bravo] .go")
    ok(
        "one squad: all of Ada again",
        b.until("!brief(inColumn('tacnet')[0])&&bar(inColumn('tacnet')[0])?.[0]==='Hull'", 8) and rows_(b) == "[Bravo yours 1] Ada",
        rows_(b),
    )
    b.js("closeWing()")
    ok("the same at Ada's", a.until("!brief(inColumn('tacnet')[0])", 8))
    a.click("#squad")
    sleep(0.4)
    ok(
        "the sheet has the choice",
        a.js("!$('into-row').hidden&&$('code-title').textContent==='Your wing'&&$('leave').textContent==='Leave wing'"),
        a.js("$('code-sheet').innerText"),
    )
    a.js("$('invite-into').value='echo'")
    inv = a.js("inviteText()")
    ok("an invite of its own", inv and inv != a.js("s.door.invite"))
    a.shot("wing-8-sheet")
    a.js("$('code-sheet').querySelector('.shut').click()")
    c = win(2)
    setup(c, "Eve", SC)
    c.write("#squad-code", inv)
    c.click("#join button")
    c.until("cols.tacnet.terms!==null", 6)
    hold(c)
    ok("Eve lands in Echo", c.until("s.team==='echo'&&inColumn('tacnet').length===2", 14), words(c) + str(c.js("s.team")))
    ok("and knows the icons", c.until("sign('delta')==='capital'", 8), c.js("JSON.stringify(s.nets.tacnet)"))
    ok("Ada has her in Echo", a.until("inColumn('tacnet').some(m=>m.name==='Eve'&&inTeam(m)==='echo')", 8), rows_(a))
    a.shot("wing-9-three")
    c.shot("wing-9-eve")
    a.js("s.less=false;$('less').click()")
    sleep(0.3)
    a.shot("wing-10-less")
    a.js("$('less').click()")
    a.click("#advanced") if a.js("!!$('advanced')") else None
    sleep(0.6)
    a.shot("wing-11-advanced")
    a.js("s.screen!=='home'&&$('back')?.click()")
    sleep(0.4)
    b.click("#squad")
    sleep(0.3)
    b.click("#leave")
    sleep(0.6)
    b.click("#leave")
    ok("who leaves has no squad", b.until("s.team===null&&!wing()", 8), str(b.js("s.team")))


def assign():
    """The wing manager: several people at once, the right to do it, and three seconds in which the assigned stay."""
    a, b, say = two_games()
    ok("together", together_(a, b), words(a) + words(b))
    inv = a.js("s.door.invite")
    c = win(2)
    setup(c, "Eve", SC)
    c.write("#squad-code", inv)
    c.click("#join button")
    c.until("cols.tacnet.terms!==null", 6)
    hold(c)
    ok("three", a.until("inColumn('tacnet').length===2", 14))
    ok("no manager without a wing", a.js("$('manage').hidden") and b.js("$('manage').hidden"))
    a.click("#team")
    sleep(0.3)
    ok("but behind Split up", a.js("!$('wing-more').hidden"))
    a.shot("assign-0-split")
    a.click("#wing-more")
    sleep(0.4)
    ok("the sheet", a.js("s.sheets.at(-1)==='wing-sheet'&&document.querySelectorAll('.mate').length===3"), a.js("$('wing-sheet').innerText"))
    ok("nobody is ticked", a.js("[...$('wing-to').children].every(e=>e.disabled)&&$('wing-to-says').textContent==='Nobody is ticked'"))
    tick = lambda w, name: w.js(
        f"[...document.querySelectorAll('.mate')].find(e=>e.querySelector('b').textContent==='{name}').querySelector('input').click()"
    )
    who = "document.querySelector('#wing-to [data-squad=%s]').click()"
    tick(a, "Bob")
    tick(a, "Eve")
    sleep(0.3)
    ok("two are ticked", a.js("$('wing-to-says').textContent") == "Assign 2 people to", a.js("$('wing-to-says').textContent"))
    a.shot("assign-1-ticked")
    b.click("#team")
    sleep(0.2)
    a.js(who % "charlie")
    ok("both are in Charlie", b.until("s.team==='charlie'", 5) and c.until("s.team==='charlie'", 5))
    r = b.js("tell('join',{squad:'alpha'});[fixed()>0,[...$('wing-rows').querySelectorAll('.go')].every(e=>e.disabled)].join()")
    ok("they cannot change it at once", r == "true,true", r)
    b.shot("assign-2-locked")
    sleep(1)
    now = [b.js("s.team"), a.js("inTeam(inColumn('tacnet').find(m=>m.name==='Bob'))")]
    ok("not even past the window", now[0] == "charlie" and now[1] != "alpha", now)  # Ada's window may not have the move yet
    sleep(2.6)
    ok("after three seconds they can", b.js("!fixed()&&[...$('wing-rows').querySelectorAll('.go')].every(e=>!e.disabled)"))
    b.click("#wing-rows [data-squad=alpha] .go")
    ok("Bob went to Alpha", a.until("inTeam(inColumn('tacnet').find(m=>m.name==='Bob'))==='alpha'", 6))
    b.js("closeWing()")
    ok("a manager for everybody in a wing", b.js("!$('manage').hidden") and a.js("!$('manage').hidden"))
    b.shot("assign-3-key")
    b.click("#manage")
    sleep(0.4)
    ok(
        "Bob can only move himself",
        b.js("!$('wing-people').querySelector('input')&&!$('wing-people').querySelector('.mate .key')&&$('wing-to-says').textContent==='Go to'"),
        b.js("$('wing-sheet').innerText"),
    )
    b.shot("assign-4-bob")
    a.js("[...document.querySelectorAll('.mate')].find(e=>e.querySelector('b').textContent==='Bob').querySelector('.key').click()")
    ok("now he can assign", b.until("mayMove()&&!!$('wing-people').querySelector('input')", 6))
    ok("and is told", "You can assign others to squads now" in b.js("document.body.innerText"), b.js("s.said"))
    sleep(0.3)
    a.shot("assign-5-right")
    b.shot("assign-5-bob")
    tick(b, "Ada")
    tick(b, "Bob")
    sleep(0.2)
    b.js(who % "echo")
    ok("even the leader is moved", a.until("s.team==='echo'", 5) and b.js("s.team") == "echo", str(a.js("s.team")))
    ok("Bob himself is free", b.js("!fixed()"))
    ok("the leader waits, too", a.js("fixed()>0"))
    ok("Ada still assigns others", a.js("mayMove()"))
    sleep(0.4)
    a.shot("assign-6-leader")
    a.js("[...document.querySelectorAll('.mate')].find(e=>e.querySelector('b').textContent==='Bob').querySelector('.key').click()")
    ok("the right is gone", b.until("!mayMove()&&!$('wing-people').querySelector('input')", 6))
    b.js("tell('move',{ids:[inColumn('tacnet').find(m=>m.name==='Eve').id],squad:'golf'})")
    sleep(1.5)
    ok("and nothing gets past that", c.js("s.team") == "charlie")
    a.js("$('wing-people').querySelectorAll('.team-head input')[0].click()")
    sleep(0.2)
    a.shot("assign-7-group")
    ok("a whole squad at once", a.js("crowd.picked.size") >= 1)
    a.call("Input.dispatchKeyEvent", type="keyDown", key="Escape", code="Escape", windowsVirtualKeyCode=27)
    sleep(0.3)
    ok("Escape closes it", a.js("!s.sheets.length"))
    sleep(5)
    ok("no complaint", "did not move" not in a.js("document.body.innerText") + b.js("document.body.innerText"))


def heir_(w, name):
    w.js(f"[...document.querySelectorAll('.mate')].find(e=>e.querySelector('b').textContent==='{name}').querySelector('input').click()")
    sleep(0.3)


def lead():
    """Who leads hands that over, and who comes next when they are gone."""
    a, b, say = two_games()
    ok("together", together_(a, b), words(a) + words(b))
    inv = a.js("s.door.invite")
    c = win(2)
    setup(c, "Eve", SC)
    c.write("#squad-code", inv)
    c.click("#join button")
    c.until("cols.tacnet.terms!==null", 6)
    hold(c)
    ok("three", a.until("inColumn('tacnet').length===2", 14))
    ok("the server can do it", a.js("s.met.hands_over"))
    a.click("#team")
    sleep(0.3)
    a.click("#wing-more")
    sleep(0.4)
    ok("not for nobody", a.js("$('make-lead').hidden"))
    heir_(a, "Bob")
    ok(
        "for one",
        a.js("!$('make-lead').hidden&&!$('make-lead').disabled&&$('make-lead').textContent==='Make leader'"),
        a.js("$('make-lead').textContent"),
    )
    a.shot("lead-1")
    heir_(a, "Eve")
    ok("not for two", a.js("$('make-lead').hidden"))
    heir_(a, "Eve")
    heir_(a, "Bob")
    heir_(a, "Ada")
    ok("not for oneself", a.js("$('make-lead').hidden"))
    heir_(a, "Ada")
    heir_(a, "Bob")
    a.click("#make-lead")
    sleep(0.1)
    a.click("#make-lead")
    sleep(0.5)
    ok(
        "a double click only asks",
        a.js("$('make-lead').textContent") == "Really hand it over?" and a.js("!!s.nets.tacnet?.lead"),
        a.js("$('make-lead').textContent"),
    )
    a.shot("lead-2-ask")
    sleep(3)
    ok("and that ends", a.js("$('make-lead').textContent") == "Make leader")
    a.click("#make-lead")
    sleep(0.6)
    a.click("#make-lead")
    ok("Bob leads", b.until("!!s.nets.tacnet?.lead", 6) and a.until("!!!s.nets.tacnet?.lead&&!mayMove()", 6))
    ok("and is told", "You are the squad leader now" in b.js("document.body.innerText"))
    sleep(0.3)
    a.shot("lead-3-a")
    ok("Ada has no such key", a.js("$('make-lead').hidden&&!$('wing-people').querySelector('input')"))
    b.click("#team")
    sleep(0.3)
    b.click("#wing-more")
    sleep(0.4)
    b.shot("lead-3-b")
    b.js("[...document.querySelectorAll('.mate')].find(e=>e.querySelector('b').textContent==='Eve').querySelector('.key').click()")
    ok("Eve can assign", c.until("mayMove()", 6))
    sleep(1)
    b.js(LEAVE)
    ok("Eve leads now, not Ada who is older", c.until("!!s.nets.tacnet?.lead", 8) and not a.js("!!s.nets.tacnet?.lead"), words(c))
    ok("and Bob is gone", a.until("inColumn('tacnet').length===1", 6))
    c.js(LEAVE)
    ok("then Ada", a.until("!!s.nets.tacnet?.lead", 8))
