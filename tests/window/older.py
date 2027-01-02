"""Together with the released 0.9.0. These need `--old FOLDER`, with its three programs."""

from driver import *
from hands import did, give_, openrisk, pair, takerisk
from squads import PAGE, heir_, key_, manage_


def mixed():
    """Remote control with a friend who has 0.9.0."""
    # Ada has 0.9.0 and gives four rights there, Bob is new.
    a, b = pair("scene-mixed.txt", first=OLD_WINDOW)
    openrisk(a)
    takerisk(a)
    ok("0.9.0: risk taken", a.until("hands.risk", 3))
    sleep(0.3)
    q = lambda at, r: a.js(f"document.querySelectorAll('.right')[{at}].querySelectorAll('button')[{r}].click()")
    a.js("volume(25,true)")
    q(1, 2)
    q(4, 1)
    q(6, 1)
    sleep(0.3)
    give_(a)
    before = "off,yes,off,off,ask,off,ask"
    ok("0.9.0: given", a.until(f"may('Bobby').join()==='{before}'", 3), a.js("may('Bobby').join()"))
    mine = a.js("s.mine")
    a.click("#to-home")
    sleep(0.4)
    hold(a)
    hold(b)
    ok("both on", a.until("cols.iff.state==='live'", 8) and b.until("cols.iff.state==='live'", 8), words(a))
    b.click("#advanced")
    b.click("#people .body .key")
    all18 = before + ",off" * 18
    ok(
        "new reads old",
        b.until(f"adv.theirs.get('Adele')?.lets?.rights.join()==='{all18}'", 16),
        b.js("JSON.stringify(adv.theirs.get('Adele')?.lets)"),
    )
    b.js("[...document.querySelectorAll('.presses .key')].find(k=>k.textContent.includes('Landing gear')).click()")
    ok("new presses old", poll(lambda: len(did()) == 1, 6) and "landing" in str(did()), str(did()))
    # The same profile goes on with the new version.
    a.click("#close")
    a.p.wait(12)
    next_ports()
    a = win(0)
    ok("the profile opens", a.until("s.screen==='home'&&cols.iff.terms!==null", 10))
    a.until("s.sheets.includes('last')", 5)
    a.js("noLast()")
    sleep(0.5)
    ok(
        "same person, same friend, same rights",
        know()(0) == mine and a.js("s.friends.length===1") and a.js("may('Bobby').join()") == all18,
        a.js("may('Bobby').join()"),
    )
    ok("the later ones wait for a yes", a.js("hands.risk&&hands.later.join()==='16,17,18,22'"))
    a.click("#advanced")
    a.click("#people .body .key")
    sleep(0.3)
    a.js("document.querySelector('.risk .key').click()")
    sleep(0.3)
    a.js("document.querySelector('h4.part.bad').scrollIntoView()")
    sleep(0.3)
    a.shot("mixed-1-again")
    ok(
        "only those are shut",
        a.js("[...document.querySelectorAll('.right button:disabled')].map(x=>x.dataset.right).join()")
        == "16 ask,16 yes,17 ask,17 yes,22 ask,22 yes,18 ask,18 yes",
    )
    a.js("tell('give',{name:'Bobby',values:null,lets:hands.actions.map(()=>'yes'),agreed:true})")
    sleep(0.8)
    ok(
        "nor by a message of the page",
        a.js("may('Bobby').map((r,i)=>r==='yes'?'':i).filter(String).join()") == "16,17,18,22",
        a.js("may('Bobby').join()"),
    )
    takerisk(a)
    ok("the yes keeps what was there", a.until("!hands.later.length&&may('Bobby').filter(r=>r==='yes').length===21", 3), a.js("may('Bobby').join()"))
    a.js("volume(25,true)")
    tap(a, 16, "yes")
    sleep(0.3)
    give_(a)
    ok("now it can be given", a.until("may('Bobby')[16]==='yes'", 3))
    # And 0.9.0 still opens what the new one has written.
    a.click("#close")
    a.p.wait(12)
    b.click("#close")
    b.p.wait(12)
    next_ports()
    a = win(0, program=OLD_WINDOW)
    ok(
        "0.9.0 opens it again",
        a.until("s.screen==='home'&&s.friends.length===1", 10)
        and a.js("s.mine") == mine
        and a.js("may('Bobby').length===7&&may('Bobby').every(r=>r==='yes')"),
        a.js("may('Bobby').join()"),
    )


def mixed2():
    """The same the other way round."""
    # The other way round: Ada is new and gives much, Bob has 0.9.0.
    a, b = pair("scene-mixed2.txt", second=OLD_WINDOW)
    openrisk(a)
    takerisk(a)
    a.until("hands.risk", 3)
    sleep(0.3)
    [tap(a, at, "yes") for at in (0, 1, 15, 16, 17)]
    sleep(0.3)
    give_(a)
    ok("given", a.until("may('Bobby').filter(r=>r==='yes').length===5", 3))
    a.js("want('Bobby',new Set(adv.items.map((_,i)=>i)))")
    sleep(0.4)
    a.click("#to-home")
    sleep(0.4)
    hold(a)
    hold(b)
    ok("both on", a.until("cols.iff.state==='live'", 8) and b.until("cols.iff.state==='live'", 8), words(a))
    a.click("#advanced")
    a.click("#people .body .key")
    sleep(0.5)
    give_(a) if a.js("!!document.querySelector('.waits .hold,.waits .holds')") else None
    print("  ", a.js("given('Bobby').size"))
    b.click("#advanced")
    b.click("#people .body .key")
    ok(
        "0.9.0 sees the two it knows",
        b.until("adv.theirs.get('Adele')?.lets?.rights.join()==='yes,yes,off,off,off,off,off'", 16),
        b.js("JSON.stringify(adv.theirs.get('Adele')?.lets)"),
    )
    ok("and all values", b.until("adv.theirs.get('Adele').set.length>150", 12), b.js("adv.theirs.get('Adele').set.length"))
    b.js("[...document.querySelectorAll('.presses .key')].find(k=>k.textContent.includes('Lights')).click()")
    ok("old presses new", poll(lambda: len(did()) == 1, 6) and "v_lights" in str(did()), str(did()))
    ok("Bob hears", b.until("$('people').textContent.includes('The game took it')", 8))


def mute():
    """A stranger is muted from the menu of the name. Callsigns that 0.9.0 has hidden are back."""
    a, b, say = two_games(first=OLD_WINDOW)
    a.click("#callsigns") if a.js("!!$('callsigns').offsetParent") else a.js("$('callsigns').onclick()")
    sleep(1)
    ok("0.9.0 hides them", a.js("s.nocallsigns"))
    a.click("#close")
    a.p.wait(12)
    next_ports()
    a = win(0, gport=G + 1)
    a.until("s.screen==='home'", 8)
    a.js("noLast()")
    sleep(0.4)
    hold(a)
    hold(b)
    names = lambda: a.js("[...document.querySelectorAll('#lists section:nth-of-type(3) .who b')].map(e=>e.textContent).join()")
    ok("the name is there again", a.until("inColumn('stations').some(m=>m.name==='Bob')", 12), names())
    sleep(0.4)
    ok("no button below", a.js("$('unmute').hidden"))
    a.click("#lists section:nth-of-type(3) .who")
    sleep(0.3)
    a.shot("mute-1-menu")
    labels = a.js("[...$('menu').querySelectorAll('button')].map(b=>b.textContent).join()")
    ok("the menu has it", labels == "Invite to squad,Add friend,Show what they send,Mute", labels)
    a.js("[...$('menu').querySelectorAll('button')].at(-1).click()")
    ok("gone, and the way back is there", a.until("!inColumn('stations').length&&!$('unmute').hidden", 6), names())
    sleep(0.3)
    a.shot("mute-2-muted")
    ok("Bob does not notice", b.js("inColumn('stations').length") == 1)
    a.click("#unmute")
    ok("back again", a.until("inColumn('stations').some(m=>m.name==='Bob')&&$('unmute').hidden", 8), names())


def oldask():
    """A friend request to a stranger who still has 0.9.0: they notice nothing, and the uplink stays."""
    a, b, say = two_games(second=OLD_WINDOW)
    hold(a)
    hold(b)
    ok("they see each other", a.until("inColumn('stations').length===1", 12) and b.until("inColumn('stations').length===1", 8))
    a.js("openDuo(inColumn('stations')[0].id,'Bob',true)")
    sleep(0.4)
    hold(a, 3.6, "#duo-go")
    sleep(4)
    ok("the old one goes on", b.js("cols.stations.state==='live'&&inColumn('stations').some(m=>!m.lost)&&$('veil').hidden"), words(b))
    ok("and she waits", a.js("[...s.pals.values()][0]?.step") == "asked")
    a.click("#duo-no")
    ok("called off", a.until("!s.pals.size&&live(cols.stations)", 5))
    b.js("openDuo(inColumn('stations')[0].id,'Ada')")
    sleep(0.4)
    hold(b, 3.6, "#duo-go")
    ok("a squad request from the old one is named as that", a.until("s.said.includes('older version')", 8) and a.js("!s.duos.size"), a.js("s.said"))
    a.shot("oldask-1")


def oldsquad():
    """A squad request to a stranger with 0.9.0: they notice nothing, and no code goes there."""
    a, b, say = two_games(second=OLD_WINDOW)
    hold(a)
    hold(b)
    ok("they see each other", a.until("inColumn('stations').length===1", 12) and b.until("inColumn('stations').length===1", 8))
    a.js("openDuo(inColumn('stations')[0].id,'Bob')")
    sleep(0.5)
    hold(a, 3.6, "#duo-go")
    sleep(3)
    ok(
        "the old one does not notice a squad request",
        a.js("[...s.duos.values()][0]?.step") == "asked" and b.js("cols.stations.state==='live'&&s.duos.size<=1&&$('veil').hidden"),
        a.js("JSON.stringify([...s.duos])"),
    )
    sleep(2)
    ok("and got no squad", b.js("cols.tacnet.state") == "off")
    a.click("#duo-no")
    ok("called off", a.until("!s.duos.size&&live(cols.stations)", 5))


def wing9():
    """In a wing with somebody who still has 0.9.0."""
    a, b, say = two_games(second=OLD_WINDOW)
    ok("together", together_(a, b), words(a) + words(b))
    a.click("#team")
    sleep(0.3)
    a.click("#wing-rows [data-squad=alpha] .go")
    a.click("#wing-rows [data-squad=alpha] .icon-key")
    sleep(0.2)
    a.js("$('wing-wheel').querySelector('[data-what=mixed]').onclick()")
    sleep(5)
    ok("0.9.0 still has all of Ada", b.js("(m=>!!m&&!m.lost&&!!m.ship&&!!m.condition&&m.handle==='Ada_L')(inColumn('tacnet')[0])"), see(b))
    ok("Bob has no squad", a.js("wing()&&inColumn('tacnet').length===1&&inTeam(inColumn('tacnet')[0])===null&&!inColumn('tacnet')[0].lost"), see(a))
    a.shot("wing9-1")
    a.js("openWing($('team'),inColumn('tacnet')[0])")
    sleep(0.3)
    a.click("#wing-rows [data-squad=golf] .go")
    ok(
        "the wing says why nothing happens",
        a.until("document.body.innerText.includes('did not move. They may have an older version')", 9),
        a.js("document.body.innerText")[-300:],
    )
    a.shot("wing9-2")
    ok("0.9.0 is still in it", b.js("live(cols.tacnet)&&!inColumn('tacnet')[0].lost"), words(b))
    say("a", "Ada_L", "AEGS_Gladius|Gladius|made_up_1")
    ok("and hears what is new", b.until("inColumn('tacnet')[0]?.ship==='Gladius'", 14), see(b) + b.js("inColumn('tacnet')[0]?.ship"))
    manage_(a)
    heir_(a, "Bob")
    a.js(PAGE % "heir" + ".click()")
    sleep(0.6)
    a.js(PAGE % "heir" + ".click()")
    ok("0.9.0 gets the lead", b.until("document.body.innerText.includes('You are the squad leader now')", 6))
    sleep(3)
    ok("and both stay", b.js("live(cols.tacnet)&&!inColumn('tacnet')[0].lost") and a.js("live(cols.tacnet)&&!!!s.nets.tacnet?.lead"), words(b))


def needs9():
    """Who still has 0.9.0 does not get into a squad that requires something: their window could not show it."""
    a, b, say = two_games(second=OLD_WINDOW)
    a.click("#new-squad")
    a.until("cols.tacnet.terms!==null")
    press(a, "#require [data-key=place]")
    a.until("cols.tacnet.terms!==null&&cols.tacnet.needs.length===1", 4)
    hold(a)
    a.until("!!s.door", 8)
    b.write("#squad-code", a.js("s.door.code"))
    b.click("#join button")
    b.until("cols.tacnet.terms!==null", 6)
    hold(b)
    ok("0.9.0 stays out", b.until("document.body.innerText.includes('Invalid answer from the squad')||!!cols.tacnet.problem", 10) and not b.js("runs(cols.tacnet)"), words(b) + str(b.js("cols.tacnet.problem")))
    ok("and the squad has nobody new", a.js("live(cols.tacnet)&&!inColumn('tacnet').length"), words(a))
    ok("the rest of it goes on", b.js("live(cols.stations)"), words(b))


def off9():
    """Bob still has 0.9.0."""
    a, b, say = two_games(second=OLD_WINDOW, friends=KNOW)
    a.until("s.now?.game", 5)
    stopgame(G + 1)
    ok("Ada's game is closed", a.until("s.now&&!s.now.game", 12))
    hold(a)
    ok("live without the game", a.until("cols.iff.state==='live'", 8), words(a))
    hold(b)
    ok("0.9.0 sees that Ada is away", b.until("s.contacts.some(m=>m.friend_name==='Adele'&&m.status==='not in game'&&!m.lost)", 14), see(b))
    ok("and nothing else", b.js("(m=>!m.ship&&!m.place&&!m.condition&&!m.handle)(s.contacts.find(m=>m.friend_name==='Adele'))"))
    b.shot("off9-old")
    ok("Ada sees all of Bob", a.until("!!inColumn('iff')[0]?.ship", 10), see(a))
    use(f"scene-{PART}-a.txt")
    fake(G + 1, 60)
    ok("back in the game", b.until("!!s.contacts.find(m=>m.friend_name==='Adele')?.ship", 16), see(b))
    stopgame(G + 1)
    ok("away again, not lost", b.until("(m=>m?.status==='not in game'&&!m.lost)(s.contacts.find(m=>m.friend_name==='Adele'))", 16), see(b))
    a.js("want('Bobby',new Set([...given('Bobby')].slice(0,3)))")
    sleep(6)
    ok("also with values of their own", b.js("(m=>m?.status==='not in game'&&!m.lost&&!m.ship)(s.contacts.find(m=>m.friend_name==='Adele'))"), see(b))


def lead9():
    """A server of 0.9.0 cannot do it."""
    a, b, say = two_games()
    ok("together", together_(a, b), words(a) + words(b))
    ok("an old server", a.js("!s.met.hands_over"), a.js("JSON.stringify(s.met)"))
    a.click("#team")
    sleep(0.3)
    a.click("#wing-more")
    sleep(0.4)
    heir_(a, "Bob")
    ok(
        "the key says why",
        key_(a, "heir", "disabled") and key_(a, "heir") == "Make leader: needs a newer server",
        key_(a, "heir"),
    )
    a.shot("lead9-1")
    a.js("tell('lead',{id:inColumn('tacnet')[0].id})")
    a.js(PAGE % "may" + ".click()")
    ok("the right works there, too", b.until("mayMove()", 6))
    sleep(4)
    ok(
        "and nobody is thrown out",
        a.js("live(cols.tacnet)&&!!s.nets.tacnet?.lead&&!inColumn('tacnet')[0].lost") and b.js("live(cols.tacnet)"),
        words(a),
    )
    a.js(LEAVE)
    ok("then the oldest leads", b.until("!!s.nets.tacnet?.lead", 8))


lead9.on_old_server = True
