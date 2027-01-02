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


def danger():
    """Who is in trouble: the most urgent first, then the nearest. The lines pulse, and somebody who goes down is heard once."""
    a = win(0)
    setup(a, "Ada", SC)
    a.js(
        "window.feed=(all)=>{on_(all);render()};window.on_=(all)=>keep_({demo:{},nets:{},contacts:all.map(([name,status,alert,more])=>({id:name,name,friend:false,group:true,friend_name:null,handle:null,"
        "nets:['tacnet'],age_s:0,lost:false,shard:'same',place:'Stanton > Crusader > Yela',status,condition:{hp:50,alert},...more}))});window.keep_=hear.contacts.bind(hear);hear.contacts=()=>{};1"
    )
    lines = lambda every=False: a.js(f"[...$('help').querySelectorAll('b')].filter(e=>{str(every).lower()}||!e.hidden).map(e=>e.textContent.split(':')[0]).join(' ')")
    calm = ["Ann", "on foot", None, {}]
    a.js(f"feed({json.dumps([calm, ['Bea', 'on foot', None, {}]])})")
    ok("nobody is in trouble", lines() == "", lines())
    everybody = [
        ["Ann", "dead", None, {"near": True}], ["Bea", "downed", "incoming fire", {"distance_gm": 20}], ["Cid", "downed", None, {"near": True}], ["Dan", "flying", "taking damage", {}],
        ["Eli", "flying", "incoming fire", {"shard": "different"}], ["Fay", "flying", "incoming fire", {"distance_gm": 3}], ["Gus", "flying", "incoming missile", {"distance_gm": 40}],
    ]
    size(a, 1600, 1000)
    sleep(0.4)
    a.js(f"feed({json.dumps(everybody)})")
    sleep(0.3)
    ok("urgent first, then near, another shard last", lines(True) == "Gus Fay Eli Dan Cid Bea Ann", lines(True))
    ok("down counts more than the fire", "Bea: Down" in a.js("$('help').textContent"), a.js("$('help').textContent"))
    ok("two go down, one sound", a.js("Sound.falls") == 1, str(a.js("Sound.falls")))
    pulse = a.js("[...$('help').querySelectorAll('b')].map(e=>getComputedStyle(e).animationName+getComputedStyle(e).animationDuration).join(' ')")
    ok("they pulse, a missile faster, the dead do not", pulse == "urgent0.9s" + " urgent1.8s" * 5 + " none0s", pulse)
    a.shot("danger-1")
    a.js("window.first=$('help').firstElementChild;1")
    everybody[-1][3] = {"distance_gm": 30}
    a.js(f"feed({json.dumps(everybody)})")
    ok("a line that changes stays the same one", a.js("first===$('help').firstElementChild&&first.textContent.includes('30.0 Gm')"), a.js("$('help').textContent"))
    size(a, 800, 560)
    sleep(0.5)
    a.js("render()")
    shown = lines().split()
    ok("what does not fit is counted", f"{7 - len(shown)} more in trouble" in a.js("$('help').textContent") and lines().startswith("Gus"), a.js("$('help').textContent") + str(shown))
    ok("and the count is to be seen", a.js("(()=>{const p=$('help').lastElementChild.getBoundingClientRect(),q=$('help').getBoundingClientRect();return p.bottom<=q.bottom+1&&p.height>0})()"))
    a.shot("danger-2-small")
    sleep(2.8)
    a.js(f"feed({json.dumps([calm, ['Cid', 'downed', None, {}]])})")
    ok("who stays down is not heard again", a.js("Sound.falls") == 1)
    a.js(f"feed({json.dumps([['Ann', 'downed', None, {}], ['Cid', 'downed', None, {}]])})")
    ok("the next one is", a.js("Sound.falls") == 2)
    sleep(3.1)
    a.js(f"feed({json.dumps([calm])});Sound.mute(true);feed({json.dumps([['Ann', 'downed', None, {}]])});Sound.mute(false)")
    ok("not while it is muted", a.js("Sound.falls") == 2)
    a.js(f"feed({json.dumps([calm])})")
    ok("and the lines go with the trouble", a.js("$('help').childElementCount") == 0)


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


PAGE = "document.querySelector('#operation [data-id=\"%s\"]')"


def who_(w, name):
    """Their id in this window. Oneself is `me` there."""
    return w.js(f"s.callsign==='{name}'?'me':s.contacts.find(m=>m.group&&m.name==='{name}')?.id??''")


def heir_(w, name):
    """Under Manage: selects this person, or no longer."""
    w.js(f"document.querySelector('#operation .one[data-id=\"{who_(w, name)}\"]:not(.call)').click()")
    sleep(0.3)


def key_(w, id, what="textContent"):
    return w.js(PAGE % id + f"?.{what}??null")


def manage_(w):
    w.js("Operation.go('manage')")
    sleep(0.4)


def three_():
    """Ada leads Bob and Eve."""
    a, b, say = two_games()
    ok("together", together_(a, b), words(a) + words(b))
    c = win(2)
    setup(c, "Eve", SC)
    c.write("#squad-code", a.js("s.door.invite"))
    c.click("#join button")
    c.until("cols.tacnet.terms!==null", 6)
    hold(c)
    ok("three", a.until("inColumn('tacnet').length===2", 14))
    return a, b, c, say


def assign():
    """The Operation page under Manage: several people at once, officers, and three seconds in which the assigned stay."""
    a, b, c, say = three_()
    ok("no page without a wing", a.js("$('manage').hidden&&$('to-operation').hidden") and b.js("$('manage').hidden"))
    a.click("#team")
    sleep(0.3)
    ok("but behind Split up", a.js("!$('wing-more').hidden"))
    a.shot("assign-0-split")
    a.click("#wing-more")
    sleep(0.4)
    ok("the page", a.js("s.screen==='operation'&&document.querySelectorAll('#operation .one:not(.call)').length===3"), a.js("$('operation').innerText"))
    ok("nobody is selected", a.js("[...document.querySelectorAll('#operation .to button')].every(e=>e.disabled)&&!document.querySelector('#operation [aria-pressed=true].one')"))
    heir_(a, "Bob")
    heir_(a, "Eve")
    ok("two are selected", "Assign 2 people to" in a.js("$('operation').textContent"), a.js("$('operation').innerText"))
    a.shot("assign-1-selected")
    b.click("#team")
    sleep(0.2)
    a.js(PAGE % "go-charlie" + ".click()")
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
    ok("a page for everybody in a wing", b.js("!$('manage').hidden&&!$('to-operation').hidden") and a.js("!$('to-operation').hidden"))
    b.click("#manage")
    sleep(0.4)
    ok("Bob can look, but not assign", b.js("s.screen==='operation'") and key_(b, "view-manage") is None and key_(b, "own") is not None, b.js("$('operation').innerText"))
    b.shot("assign-3-bob")
    heir_(a, "Bob")
    ok("Ada can promote him", key_(a, "may") == "Promote", key_(a, "may"))
    says = key_(a, "may", "title") or ""
    ok("and sees what that means", all(one in says for one in ("Invite strangers", "Assign people to squads", "Set the rally point")), says)
    a.js(PAGE % "may" + ".click()")
    ok("now he can assign", b.until("mayMove()", 6) and key_(b, "view-manage") is not None)
    ok("and is told", "You are an officer now" in b.js("document.body.innerText"), b.js("s.said"))
    ok("the key goes the other way", a.until(PAGE % "may" + "?.textContent==='Demote'", 5), key_(a, "may"))
    a.shot("assign-4-officer")
    a.js("speak('de')")
    sleep(0.3)
    a.shot("assign-4-german")
    a.js("speak('en')")
    manage_(b)
    heir_(b, "Ada")
    heir_(b, "Bob")
    ok("an officer promotes nobody", key_(b, "may") is None and key_(b, "heir") is None)
    b.js(PAGE % "go-echo" + ".click()")
    ok("even the leader is moved", a.until("s.team==='echo'", 5) and b.js("s.team") == "echo", str(a.js("s.team")))
    ok("Bob himself is free", b.js("!fixed()"))
    ok("the leader waits, too", a.js("fixed()>0"))
    ok("Ada still assigns others", a.js("mayMove()"))
    sleep(0.4)
    a.shot("assign-5-leader")
    a.js("crowd.picked.clear();render()")
    heir_(a, "Bob")
    a.js(PAGE % "may" + ".click()")
    ok("the right is gone", b.until("!mayMove()", 6) and b.until("!document.querySelector('#operation [data-id=view-manage]')", 3))
    ok("and is told that too", "You are no longer an officer" in b.js("document.body.innerText"), b.js("s.said"))
    b.js("tell('move',{ids:[inColumn('tacnet').find(m=>m.name==='Eve').id],squad:'golf'})")
    sleep(1.5)
    ok("and nothing gets past that", c.js("s.team") == "charlie")
    a.js("crowd.picked.clear();render()")
    a.js(PAGE % "pick-charlie" + ".click()")
    sleep(0.2)
    a.shot("assign-6-group")
    ok("a whole squad at once", a.js("crowd.picked.size") == 1, a.js("crowd.picked.size"))
    for where in ("operation", "home"):
        a.call("Input.dispatchKeyEvent", type="keyDown", key="Escape", code="Escape", windowsVirtualKeyCode=27)
        sleep(0.3)
        ok("Escape goes back to " + where, a.js(f"s.screen==='{where}'&&(s.screen==='home'||Operation.op.view==='all')"), a.js("s.screen+Operation.op.view"))
    sleep(5)
    ok("no complaint", "did not move" not in a.js("document.body.innerText") + b.js("document.body.innerText"))


def rally():
    """Who leads and the officers set the rally point, and everybody in the squad sees the same one."""
    a, b, c, say = three_()
    a.click("#team")
    a.click("#wing-rows [data-squad=alpha] .go")
    b.click("#team")
    b.click("#wing-rows [data-squad=bravo] .go")
    ok("a wing", a.until("wing()&&inColumn('tacnet').some(inTeam)", 6) and b.until("wing()", 6) and c.until("wing()", 6))
    for w in (a, b, c):
        w.js("closeWing();Operation.go('come')")
    sleep(0.4)
    ok("only Ada can set it", key_(a, "rally") is not None and key_(b, "rally") is None and "The leader or an officer can set one" in b.js("$('operation').innerText"), b.js("$('operation').innerText"))
    a.js(PAGE % "rally" + ".click()")
    sleep(0.2)
    a.js("$('rally').querySelector('input').value='ori';$('rally').querySelector('input').oninput()")
    ok("search finds it", a.js("$('rally').querySelector('[role=option] b').textContent") == "Orison", a.js("$('rally').innerText"))
    a.shot("rally-1-search")
    a.js("speak('de')")
    sleep(0.2)
    a.js(PAGE % "rally" + ".click()")
    sleep(0.3)
    a.shot("rally-1-german")
    a.js("speak('en')")
    sleep(0.2)
    a.js("$('rally').hidden&&document.querySelector('#operation .rally').click();$('rally').querySelector('input').value='ori';$('rally').querySelector('input').oninput()")
    a.js("$('rally').querySelector('[role=option]').click()")
    name = "s.nets.tacnet?.rally?.name"
    ok("all have it", all(w.until(f"{name}==='Orison'&&document.querySelector('#operation .rally b')?.textContent==='Orison'", 6) for w in (a, b, c)), b.js("JSON.stringify(s.nets.tacnet)"))
    ok("and are told by whom", "Ada set the rally point: Orison" in b.js("document.body.innerText"), b.js("s.said"))
    b.shot("rally-2-bob")
    b.js("tell('rally',{place:'stanton,Yela'})")
    sleep(1.5)
    ok("nothing gets past the window", a.js(name) == "Orison" and b.js(name) == "Orison" and c.js(name) == "Orison")
    a.js("tell('rally',{place:'stanton,My own words'})")
    sleep(1)
    ok("only known places", b.js(name) == "Orison")
    a.js(f"tell('allow',{{id:'{who_(a, 'Bob')}',yes:true}})")
    ok("as an officer Bob can", b.until("!!document.querySelector('#operation button.rally')", 6))
    b.js(PAGE % "rally" + ".click()")
    sleep(0.2)
    b.shot("rally-3-used")
    b.js("$('rally').querySelector('input').value='yela';$('rally').querySelector('input').oninput();$('rally').querySelector('[role=option]').click()")
    ok("all have his", all(w.until(f"{name}==='Yela'", 6) for w in (a, b, c)))
    a.js(PAGE % "rally" + ".click()")
    sleep(0.2)
    ok("the one before is offered again", "Orison" in a.js("$('rally').innerText"), a.js("$('rally').innerText"))
    a.js("$('rally').querySelector('[data-id=none]').click()")
    ok("and it can go", all(w.until(f"!{name}", 6) for w in (a, b, c)))
    far = a.js("Operation.between(Operation.found('Stanton System > Crusader > Yela'),Operation.found('Stanton System > Crusader > Orison'))")
    ok("distances are in the table", 0.05 < far < 0.15, far)


def needs():
    """What a squad requires: chosen before it starts, shown before anybody joins, and never changed."""
    a, b, say = two_games()
    own = "JSON.stringify(cols.tacnet.want)"
    a.js("cols.tacnet.want.place&&flip('tacnet','place');cols.tacnet.want.ship&&flip('tacnet','ship')")
    b.js("cols.tacnet.want.place&&flip('tacnet','place')")
    sleep(0.4)
    mine, his = a.js(own), b.js(own)
    a.click("#new-squad")
    a.until("cols.tacnet.terms!==null")
    ok("the choice is there", a.js("!$('require').hidden&&$('require').querySelectorAll('button').length===4"))
    for key in ("place", "ship", "intent", "intent"):
        press(a, f"#require [data-key={key}]")
        a.until("cols.tacnet.terms!==null", 4)
    a.shot("needs-0-choose")
    a.js("speak('de')")
    sleep(0.3)
    a.shot("needs-0-german")
    a.js("speak('en')")
    ok("Ada shares it too", a.js("cols.tacnet.needs.join()==='ship,place'&&cols.tacnet.want.place&&cols.tacnet.want.ship"), a.js("JSON.stringify([cols.tacnet.needs,cols.tacnet.want])"))
    a.js("flip('tacnet','place')")
    ok("and cannot switch it off", a.js("cols.tacnet.want.place"))
    a.shot("needs-1-new")
    hold(a)
    a.until("!!s.door", 8)
    ok("once it runs, nothing is left to choose", a.until("$('require').hidden", 3))
    a.js("tell('choose',{net:'tacnet',choice:{...cols.tacnet.want,place:false}})")
    sleep(0.6)
    ok("not even past the window", a.js("cols.tacnet.given.place&&cols.tacnet.want.place"), a.js("JSON.stringify(cols.tacnet.given)"))
    a.js("sheet('code-sheet')")
    sleep(0.2)
    ok("the sheet says it", "Everybody here has to share: ship and place" in a.js("$('code-sheet').innerText"), a.js("$('code-sheet').innerText"))
    a.shot("needs-2-sheet")
    a.js("shut()")
    invite = a.js("s.door.invite")
    # With the short code Bob learns it at the door.
    b.write("#squad-code", a.js("s.door.code"))
    b.click("#join button")
    b.until("cols.tacnet.terms!==null", 6)
    hold(b)
    ok("Bob is asked", b.until("s.sheets.at(-1)==='needs-sheet'", 8), words(b) + str(b.js("s.said")))
    ok("with all of it", "Ship and place." in b.js("$('needs-lines').innerText"), b.js("$('needs-lines').innerText"))
    b.shot("needs-3-asked")
    sleep(1)
    ok("and is not in it", a.js("inColumn('tacnet').length===0&&!(s.crew>0)") and b.js("!runs(cols.tacnet)&&live(cols.stations)"))
    b.click("#needs-no")
    ok("No leaves it", b.until("!cols.tacnet.due&&!s.sheets.length", 4))
    ok("with what he had before", b.js(own) == his, b.js(own) + his)
    b.write("#squad-code", a.js("s.door.code"))
    b.click("#join button")
    b.until("cols.tacnet.terms!==null", 6)
    sleep(3.2)
    hold(b)
    b.until("s.sheets.at(-1)==='needs-sheet'", 8)
    hold(b, 2.9, "#needs-go")
    ok("a hold takes him in", a.until("inColumn('tacnet').length===1", 12) and b.until("inColumn('tacnet').length===1", 8), words(b))
    ok("with his place", a.until("!!inColumn('tacnet')[0]?.ship", 6) and b.js("cols.tacnet.given.place"))
    ok("which is locked", b.js("document.querySelector('#rows .locked')?.title") == "Required by your squad" and b.until("document.querySelector('#rows .locked').textContent==='Sending, required'", 8))
    b.shot("needs-4-in")
    b.js(LEAVE)
    ok("after leaving it is as before", b.until("!cols.tacnet.due", 5) and b.js(own) == his, b.js(own) + his)
    # The invite says it at once.
    b.until("!runs(cols.tacnet)", 6)
    b.write("#squad-code", invite)
    b.click("#join button")
    b.until("cols.tacnet.terms!==null", 6)
    ok("an invite says it before the hold", b.js("$('squad-says').textContent").endswith("It requires you to share: ship and place.") or "requires you to share: ship and place" in b.js("$('squad-says').textContent"), b.js("$('squad-says').textContent"))
    b.shot("needs-5-invite")
    a.js(LEAVE)
    ok("Ada has her own choice back", a.until("!cols.tacnet.due", 5) and a.js(own) == mine, a.js(own) + mine)


def asked():
    """A stranger is invited into a squad that requires something: they see it before they say yes, and only once."""
    a, b, say = two_games()
    b.js("for(const key of ['ship','place'])cols.tacnet.want[key]&&flip('tacnet',key)")
    a.click("#new-squad")
    a.until("cols.tacnet.terms!==null")
    press(a, "#require [data-key=place]")
    a.until("cols.tacnet.terms!==null&&cols.tacnet.needs.length===1", 4)
    hold(a)
    hold(b)
    ok("both are on", a.until("!!s.door&&inColumn('stations').length===1", 12) and b.until("inColumn('stations').length===1", 12), words(a))
    a.js("openDuo(inColumn('stations')[0].id,'Bob')")
    sleep(0.3)
    ok("Ada sees what it means for Bob", "Place. They see this before they accept." in a.js("$('duo-lines').textContent"), a.js("$('duo-lines').textContent"))
    a.shot("asked-1-ada")
    hold(a, 2.9, "#duo-go")
    ok("Bob is asked", b.until("[...s.duos.values()].some(d=>d.step==='wants')", 6))
    b.js("openDuo(inColumn('stations')[0].id,'Ada')")
    sleep(0.8)
    says = b.js("$('duo-lines').textContent")
    ok("and sees it", "Place. You cannot switch this off while you are in their squad." in says and "Your callsign, name, condition, place and status." in says, says)
    b.shot("asked-2-bob")
    hold(b, 2.9, "#duo-go")
    ok("one hold is enough", a.until("inColumn('tacnet').length===1", 14) and b.until("inColumn('tacnet').length===1", 8), words(b) + b.js("JSON.stringify([s.sheets,cols.tacnet.needs])"))
    ok("with the place, and nothing else more", b.js("cols.tacnet.given.place&&!cols.tacnet.given.ship"), b.js("JSON.stringify(cols.tacnet.given)"))
    for w, sheet in ((a, "code-sheet"), (b, "agree")):
        w.js("speak('de')")
        w.js("readAll()" if sheet == "agree" else f"sheet('{sheet}')")
        sleep(0.3)
    b.js("$('show-list').click()")
    sleep(0.3)
    ok("the full list says it in German too", "Jedes Mitglied muss Folgendes teilen: Standort." in b.js("$('agree-list').textContent") and b.js("said.missing.size") == 0, b.js("[...said.missing].join(' | ')"))
    a.shot("asked-3-german")
    b.shot("asked-4-german")


def abandon():
    """Who leads closes the squad for everybody."""
    a, b, c, say = three_()
    b.js("sheet('code-sheet')")
    a.js("sheet('code-sheet')")
    sleep(0.3)
    ok("only Ada can", a.js("!$('abandon').hidden&&$('abandon').textContent==='Abandon squad'") and b.js("$('abandon').hidden"))
    b.js("shut();tell('abandon')")
    a.shot("abandon-1")
    a.click("#abandon")
    sleep(0.6)
    ok("it asks first", a.js("$('abandon').textContent") == "Really for everybody?" and a.js("!!s.door"))
    a.shot("abandon-2-ask")
    a.click("#abandon")
    for w, text in ((a, "You closed the squad for everybody."), (b, "Ada closed the squad for everybody."), (c, "Ada closed the squad for everybody.")):
        ok(text, w.until("!runs(cols.tacnet)&&!cols.tacnet.due", 8) and text in w.js("document.body.innerText"), w.js("s.said") + words(w))
    ok("the rest goes on", all(w.js("live(cols.stations)") for w in (a, b, c)))
    b.shot("abandon-3-b")
    b.click("#new-squad")
    ok("a new one can start", b.until("cols.tacnet.terms!==null&&cols.tacnet.starts", 5))


def lead():
    """Who leads hands that over, and who comes next when they are gone."""
    a, b, c, say = three_()
    ok("the server can do it", a.js("s.met.hands_over"))
    a.click("#team")
    sleep(0.3)
    a.click("#wing-more")
    sleep(0.4)
    ok("not for nobody", key_(a, "heir") is None)
    heir_(a, "Bob")
    ok("for one", key_(a, "heir") == "Make leader" and not key_(a, "heir", "disabled"), key_(a, "heir"))
    a.shot("lead-1")
    heir_(a, "Eve")
    ok("not for two", key_(a, "heir") is None)
    heir_(a, "Eve")
    heir_(a, "Bob")
    heir_(a, "Ada")
    ok("not for oneself", key_(a, "heir") is None)
    heir_(a, "Ada")
    heir_(a, "Bob")
    go = PAGE % "heir" + ".click()"
    a.js(go)
    sleep(0.1)
    a.js(go)
    sleep(0.5)
    ok("a double click only asks", key_(a, "heir") == "Really hand it over?" and a.js("!!s.nets.tacnet?.lead"), key_(a, "heir"))
    a.shot("lead-2-ask")
    sleep(3)
    ok("and that ends", key_(a, "heir") == "Make leader")
    a.js(go)
    sleep(0.6)
    a.js(go)
    ok("Bob leads", b.until("!!s.nets.tacnet?.lead", 6) and a.until("!!!s.nets.tacnet?.lead&&!mayMove()", 6))
    ok("and is told", "You are the squad leader now" in b.js("document.body.innerText"))
    sleep(0.3)
    a.shot("lead-3-a")
    ok("Ada has no such key", key_(a, "heir") is None and key_(a, "view-manage") is None)
    b.click("#team")
    sleep(0.3)
    b.click("#wing-more")
    sleep(0.4)
    heir_(b, "Eve")
    b.shot("lead-3-b")
    b.js(PAGE % "may" + ".click()")
    ok("Eve is an officer", c.until("mayMove()", 6))
    sleep(1)
    b.js(LEAVE)
    ok("Eve leads now, not Ada who is older", c.until("!!s.nets.tacnet?.lead", 8) and not a.js("!!s.nets.tacnet?.lead"), words(c))
    ok("and Bob is gone", a.until("inColumn('tacnet').length===1", 6))
    c.js(LEAVE)
    ok("then Ada", a.until("!!s.nets.tacnet?.lead", 8))
