from driver import *


def friends():
    """Adding a friend by the name in the game, and what the list says of them."""
    a, b, say = two_games(friends=((0, "Buddy", 1), (0, "Evie", 2), (1, "Adele", 0)))
    say("a", "-")
    ok("the name is gone", a.until("!s.now?.mine?.handle", 6))
    a.click("#add")
    sleep(0.4)
    ok("no adding without a name", "in-game name" in a.js("$('friend-says').textContent"), a.js("$('friend-says').textContent"))
    a.shot("friends-1-noname")
    say("a", "Ada_L")
    ok("and with one", a.until("$('friend-says').textContent.startsWith('Nobody to ask')", 6), a.js("$('friend-says').textContent"))
    ok("no codes left", "code" not in a.js("$('friend-sheet').innerText").lower())
    a.shot("friends-2-nobody")
    a.js("$('friend-sheet').querySelector('.shut').click()")
    ok("both are there", a.js("s.friends.join()") == "Buddy,Evie")
    ok("together", together_(a, b))
    ok("friends by name, with the handle under it", b.until("inColumn('iff').some(m=>m.name==='Adele'&&m.handle==='Ada_L')", 8), LIST(b, "iff"))
    b.shot("friends-3-list")
    ok("the line says it", "Ada · Ada_L" in b.js("$('lists').innerText"), b.js("$('lists').innerText")[:300].replace("\n", " / "))


def persist():
    """Relogs, another callsign and a restart: the friends stay."""
    a, b, say = two_games(friends=KNOW)
    ok("together", together_(a, b), words(a) + words(b))
    ok("friends see each other", a.until("inColumn('iff').length===1", 8) and b.until("inColumn('iff').length===1", 8))
    ok("the handle in both columns", b.until("inColumn('iff')[0]?.handle==='Ada_L'&&inColumn('tacnet')[0]?.handle==='Ada_L'", 6), see(b))
    (T / f"scene-{PART}-a.txt").write_text("silent")
    ok(
        "the game says nothing, so Bob sees no handle",
        b.until("inColumn('iff')[0]?.handle===undefined||inColumn('iff')[0]?.handle===null", 12),
        see(b),
    )
    say("a", "Ada_L")
    ok(
        "back with the handle",
        b.until("inColumn('iff').some(m=>!m.lost&&m.handle==='Ada_L')&&inColumn('tacnet').some(m=>!m.lost&&m.handle==='Ada_L')", 25),
        see(b) + words(a),
    )
    ok("and only once", b.js("inColumn('iff').length") == 1, LIST(b, "iff"))
    a.js("you.name.querySelector('.key').click()")
    a.write("#callsign", "Ida")
    a.click("#go-on")
    sleep(0.6)
    a.js("$('go-on').offsetParent&&$('go-on').click()")
    a.until("s.screen==='home'", 5)
    ok("another callsign stops all", a.js("!on()"), words(a))
    hold(a)
    ok(
        "Ada is back as Ida",
        b.until(
            "inColumn('iff').some(m=>!m.lost&&m.callsign==='Ida'&&m.name==='Adele')&&inColumn('tacnet').some(m=>!m.lost&&m.callsign==='Ida')", 25
        ),
        see(b) + words(a),
    )
    sleep(1)
    b.shot("persist-1-ida")
    t = time.time()
    r = b.until("inColumn('iff').length+inColumn('tacnet').length+inColumn('stations').length===2", 20)
    ok("nobody twice", r and time.time() - t < 3, f"{time.time()-t:.1f} s " + see(b))
    a.p.terminate()
    sleep(1.5)
    a2 = win(0, gport=G + 1)
    ok("the friend is there after a restart", a2.until("s.friends.join()==='Bobby'", 10), a2.js("JSON.stringify([s.screen,s.friends])"))
    a2.js("shut()")
    sleep(0.5)
    print("  ", words(a2))
    a2.js("$('last-no').offsetParent&&$('last-no').click()")
    sleep(0.6)
    hold(a2)
    ok(
        "and recognised again",
        b.until("inColumn('iff').some(m=>!m.lost)", 25) and a2.until("inColumn('iff').some(m=>!m.lost)", 10),
        see(b) + words(a2),
    )
    a2.shot("persist-2-again")


def stranger():
    """Friends with a stranger: ask, compare, and both have each other."""
    a, b, say = two_games()
    [hold(p) for p in (a, b)]
    ok("they see each other", a.until("inColumn('stations').length===1", 12) and b.until("inColumn('stations').length===1", 8), words(a) + words(b))
    ok("without a handle", a.js("inColumn('stations')[0].handle??null") is None)
    a.click("#lists section:nth-of-type(3) .who")
    sleep(0.3)
    a.shot("stranger-1-menu")
    a.js("[...$('menu').querySelectorAll('button')].find(b=>b.textContent==='Add friend').click()")
    sleep(0.4)
    a.shot("stranger-2-ask")
    ok("the sheet says what they get", "Ada_L" in a.js("$('duo').innerText"), a.js("$('duo').innerText"))
    hold(a, 3.6, "#duo-go")
    ok("Bob is asked", b.until("s.pals.size===1", 8), a.js("JSON.stringify([...s.pals])"))
    sleep(0.5)
    b.shot("stranger-3-list")
    a.shot("stranger-4-asked")
    ok("nothing covers his window", b.js("$('veil').hidden"))
    b.click(".person .ask")
    sleep(0.6)
    b.shot("stranger-5-answer")
    ok("he sees her handle", "Ada_L" in b.js("$('duo').innerText"), b.js("$('duo').innerText"))
    hold(b, 3.6, "#duo-go")
    ok(
        "a number on both sides",
        a.until("s.ally?.step==='compare'", 8) and b.until("s.ally?.step==='compare'", 8),
        a.js("JSON.stringify([s.ally,[...s.pals]])"),
    )
    sleep(0.9)
    a.shot("stranger-6-number")
    ok(
        "the same, and his handle",
        a.js("$('number').textContent") == b.js("$('number').textContent") and "Bob_B" in a.js("$('number-text').textContent"),
        a.js("$('number-text').textContent"),
    )
    a.click("#number-yes")
    b.click("#number-yes")
    ok(
        "friends",
        a.until("s.friends.join()==='Bob'", 8) and b.until("s.friends.join()==='Ada'", 8),
        a.js("s.friends.join()") + b.js("s.friends.join()"),
    )
    sleep(0.9)
    a.shot("stranger-7-done")
    a.click("#number-yes")
    b.click("#number-yes")
    sleep(0.6)
    print("  ", words(a))
    a.click("#fire")
    b.click("#fire")
    ok(
        "in the column of friends, with the handle",
        a.until("inColumn('iff').some(m=>m.handle==='Bob_B')&&!inColumn('stations').length", 14),
        see(a) + words(a),
    )
    a.shot("stranger-8-friends")


def nohandle():
    """Who has no handle can neither ask nor accept, among strangers and in the squad. A no is not reported to a stranger."""
    a, b, say = two_games("-", "Bob_B")
    [hold(p) for p in (a, b)]
    ok("they see each other", a.until("inColumn('stations').length===1", 12) and b.until("inColumn('stations').length===1", 8))
    a.js("openDuo(inColumn('stations')[0].id,'Bob',true)")
    sleep(0.4)
    ok("Ada cannot ask", a.js("$('duo-go').disabled"), a.js("$('duo-note').textContent"))
    a.shot("nohandle-1")
    a.js("tell('ally',{net:'stations',id:inColumn('stations')[0].id})")
    sleep(1)
    ok("nor behind its back", b.js("s.pals.size") == 0)
    a.js("shut();s.ally=null")
    b.js("openDuo(inColumn('stations')[0].id,'Ada',true)")
    sleep(0.4)
    hold(b, 3.6, "#duo-go")
    ok("Bob asks", a.until("s.pals.size===1", 8))
    a.click(".person .ask")
    sleep(0.5)
    ok("Ada cannot accept yet", a.js("$('duo-go').disabled"), a.js("$('duo').innerText"))
    a.js("tell('answer',{net:'stations',id:s.duo.id,yes:true,number:null})")
    sleep(0.8)
    ok("also not behind its back", b.js("s.pals.values().next().value.step") == "asked")
    say("a", "Ada_L")
    ok("now she can", a.until("!$('duo-go').disabled", 6))
    sleep(0.8)
    a.click("#duo-no")
    sleep(1.2)
    ok(
        "a no is not reported",
        b.js("s.pals.values().next().value?.step") == "asked" and a.js("s.pals.size") == 0,
        str([p.js("JSON.stringify([[...s.pals],s.sheets,s.duo])") for p in (a, b)]),
    )
    b.js("shut()")
    say("a", "-")
    a.until("!s.now.mine.handle", 5)
    a.click("#new-squad")
    a.until("cols.tacnet.terms!==null")
    sleep(0.5)
    a.click("#fire")
    a.until("!!s.door", 8)
    b.write("#squad-code", a.js("s.door.code"))
    b.click("#join button")
    b.until("cols.tacnet.terms!==null", 6)
    sleep(0.5)
    b.click("#fire")
    ok("in one squad", b.until("inColumn('tacnet').length===1", 12), words(a) + words(b))
    b.click("#lists section:nth-of-type(2) .who")
    sleep(0.3)
    ok(
        "Bob cannot add her",
        b.js("[...$('menu').querySelectorAll('button')].find(b=>b.textContent==='Add friend').disabled"),
        b.js("$('menu').innerText"),
    )
    b.shot("nohandle-2")
    b.js("closeMenu();tell('ally',{net:'tacnet',id:inColumn('tacnet')[0].id})")
    ok(
        "nor behind its back",
        b.until("s.ally?.step==='over'", 4) and "Their in-game" in b.js("$('number-text').textContent") and a.js("!s.ally"),
        b.js("$('number-text').textContent"),
    )
    sleep(0.8)
    b.click("#number-yes")
    say("a", "Ada_L")
    ok("with it he can", b.until("inColumn('tacnet')[0].handle==='Ada_L'", 6))
    b.js("befriend(inColumn('tacnet')[0])")
    ok("Ada is asked", a.until("s.ally?.step==='wants'", 6))


def odd():
    """The other ways in which a friendship can go wrong."""
    a, b, say = two_games(friends=((0, "Bob", 2),))
    ok("Eve is called Bob here", a.js("s.friends.join()") == "Bob")
    a.click("#new-squad")
    a.until("cols.tacnet.terms!==null")
    hold(a)
    a.until("!!s.door", 8)
    b.write("#squad-code", a.js("s.door.code"))
    b.click("#join button")
    b.until("cols.tacnet.terms!==null", 6)
    hold(b)
    guided = lambda: (
        a.until("inColumn('tacnet').some(m=>!m.lost&&!m.friend&&m.handle)", 12),
        a.js("befriend(inColumn('tacnet')[0])"),
        ok(
            "Bob is asked at once",
            b.until("s.ally?.step==='wants'", 6),
            "A " + see(a) + a.js("JSON.stringify(s.ally)") + "\n  B " + see(b) + b.js("JSON.stringify([s.ally,s.sheets])") + words(b),
        ),
        sleep(0.8),
        b.click("#number-yes"),
        a.until("s.ally?.step==='compare'", 6),
        b.until("s.ally?.step==='compare'", 6),
        sleep(0.8),
        a.click("#number-yes"),
        b.click("#number-yes"),
        a.until("s.ally?.step==='done'", 8),
        b.until("s.ally?.step==='done'", 8),
        sleep(0.8),
        a.click("#number-yes"),
        b.click("#number-yes"),
        sleep(0.4),
    )
    guided()
    ok(
        "a taken name gets a number, and nobody goes",
        a.js("s.friends.join()") == "Bob,Bob 2" and b.js("s.friends.join()") == "Ada",
        a.js("s.friends.join()") + " " + b.js("s.friends.join()"),
    )
    [p.click("#fire") for p in (a, b) if p.js("s.mode==='refresh'")]
    ok("the right one is here", a.until("inColumn('iff').some(m=>m.friend_name==='Bob 2')", 12), see(a) + words(a))
    b.js("tell('unfriend',{name:'Ada'})")
    ok("Bob removes Ada, and she sees a member", a.until("inColumn('tacnet').some(m=>!m.friend)&&!inColumn('iff').some(m=>!m.lost)", 12), see(a))
    guided()
    ok(
        "and back under the same names",
        a.js("s.friends.join()") == "Bob,Bob 2" and b.js("s.friends.join()") == "Ada",
        a.js("s.friends.join()") + " " + b.js("s.friends.join()"),
    )
    [p.click("#fire") for p in (a, b) if p.js("s.mode==='refresh'")]
    ok(
        "friends again",
        a.until("inColumn('iff').some(m=>!m.lost&&m.friend_name==='Bob 2')", 12) and b.until("inColumn('iff').some(m=>!m.lost)", 6),
        see(a) + see(b) + words(b),
    )
    a.js("tell('give',{name:'Bob 2',values:[1],lets:null,agreed:true})")
    sleep(3)
    t = time.time()
    say("a", "-", "foot||")
    b.until("!inColumn('iff')[0]?.handle", 8)
    say("a", "Ada_L")
    ok(
        "a friend with values of their own gets the handle too",
        b.until("inColumn('iff')[0]?.handle==='Ada_L'&&inColumn('tacnet')[0]?.handle==='Ada_L'", 12),
        see(b),
    )
    print("  after", round(time.time() - t, 1), "s", a.js("JSON.stringify([s.friends])"))
    a.click("#halt") if a.js("!!$('halt')?.offsetParent") else a.click("#fire")
    sleep(1)
    b.click("#squad")
    sleep(0.3)
    b.js("shut()")


def early():
    """A stranger asks in the very moment in which they see somebody."""
    a, b, say = two_games()
    hold(a)
    b.mouse("mousePressed", "#fire")
    a.js(
        "window.t0=0;window.tick=setInterval(()=>{const m=inColumn('stations')[0];if(m){clearInterval(tick);window.t0=performance.now();window.sawMe=1;tell('ally',{net:'stations',id:m.id})}},10)"
    )
    sleep(1.5)
    b.mouse("mouseReleased", "#fire")
    ok("asked at once", a.until("window.t0>0", 12))
    ok("and it gets there", b.until("s.pals.size===1", 21), a.js("JSON.stringify([...s.pals])") + see(b))
    ok("with the handle", b.js("[...s.pals.values()][0]?.handle") == "Ada_L")


def alias():
    """Another name in the game: a new id, no friends, and nobody sees the new name with the old person. A friend with another callsign is news."""
    a, b, say = two_games(friends=KNOW)
    hold(a)
    hold(b)
    ok("Bob sees Ada", b.until("inColumn('iff')[0]?.handle==='Ada_L'", 14), see(b))
    sleep(1)
    prof = lambda: a.js("JSON.stringify([s.friends.length,s.fresh])")
    ok("one friend, no message", prof() == "[1,false]", prof())
    spy = "window.spied=[];setInterval(()=>{for(const m of s.contacts)if(/Ada_New/.test(JSON.stringify(m)))spied.push(m.friend_name??m.name)},40);1"
    b.js(spy)
    say("a", "-")
    sleep(2)
    say("a", "Ada_L")
    sleep(4)
    ok("the menu changes nothing", prof() == "[1,false]", prof())
    say("a", "Ada_New")
    ok("another name: no friends, and it says so", a.until("s.fresh&&!s.friends.length&&!!document.querySelector('.fresh')", 9), prof())
    ok("all is off", a.until("!on()", 4), words(a))
    sleep(0.4)
    a.shot("alias-1-fresh")
    ok("Bob has lost Ada", b.until("!inColumn('iff').some(m=>!m.lost)", 14), see(b))
    ok("and has no alert", not b.js("!!document.querySelector('.fresh')||s.recent.some(r=>/name/.test(r.text))"), b.js("JSON.stringify(s.recent)"))
    ok("the callsign stays", a.js("s.callsign") == "Ada")
    a.click(".fresh .key")
    ok("OK closes it", a.until("!document.querySelector('.fresh')", 3))
    hold(a)
    ok("Ada starts again", a.until("cols.stations.state==='live'", 10), words(a))
    ok("and is a stranger to Bob", b.until("inColumn('stations').some(m=>m.name==='Ada'&&!m.friend_name&&!m.handle)", 12), see(b))
    ok("Bob never saw the new name", b.js("spied.length") == 0, b.js("JSON.stringify(spied)"))
    a.click("#fire")
    a.until("!on()", 6)
    a.click("#close")
    a.p.wait(12)
    sleep(0.5)
    next_ports()
    a = win(0, gport=G + 1)
    a.until("s.screen==='home'", 8)
    a.js("noLast()")
    sleep(5)
    ok("the same name after a restart is no news", prof() == "[0,false]", prof())
    a.click("#close")
    a.p.wait(12)
    say("a", "Ada_L")
    sleep(0.5)
    next_ports()
    a = win(0, gport=G + 1)
    ok("another one is, after a restart too", a.until("s.fresh", 14), prof())


def called():
    """A friend with another callsign is news, also after a restart, and nothing else."""
    a, b, say = two_games(friends=KNOW)
    hold(a)
    hold(b)
    ok("Bob sees Ada", b.until("inColumn('iff')[0]?.handle==='Ada_L'", 14), see(b))
    sleep(1)
    ok("the first time is no news", not b.js("s.recent.some(r=>r.text.includes('called'))"))
    b.click("#fire")
    b.until("!on()", 6)
    b.click("#close")
    b.p.wait(12)
    a.js("you.name.querySelector('.key').click()")
    a.write("#callsign", "Ida")
    a.click("#go-on")
    sleep(0.6)
    a.js("$('go-on').offsetParent&&$('go-on').click()")
    a.until("s.screen==='home'", 5)
    hold(a)
    next_ports()
    b = win(1, gport=G + 2)
    b.until("s.screen==='home'", 8)
    b.js("noLast()")
    sleep(0.4)
    hold(b)
    ok("both are on", a.until("cols.iff.state==='live'", 8) and b.until("cols.iff.state==='live'", 8), words(a) + words(b))
    ok(
        "the news",
        b.until("s.recent.some(r=>r.name==='Adele'&&r.text==='is called Ida now')", 14),
        b.js("JSON.stringify(s.recent)") + see(b) + words(b) + "\n A " + see(a) + words(a) + a.js("s.callsign") + a.js("s.screen"),
    )
    ok("still a friend", b.js("s.friends.length") == 1)


def differ():
    """The numbers are not the same: nobody joins, and both are told."""
    a, b, say = two_games()
    hold(a)
    hold(b)
    both = a.until("inColumn('stations').length===1", 12) and b.until("inColumn('stations').length===1", 8)
    ok("they see each other", both, words(a) + see(a) + "\n B " + words(b) + see(b))
    a.js("openDuo(inColumn('stations')[0].id,'Bob')")
    sleep(0.5)
    a.shot("differ-0-ask")
    hold(a, 3.6, "#duo-go")
    b.until("asking().length===1", 8)
    b.click(".person .ask")
    sleep(0.6)
    b.shot("differ-1-answer")
    hold(b, 3.6, "#duo-go")
    ok("a number", a.until("s.ally?.step==='compare'", 8) and b.until("s.ally?.step==='compare'", 8))
    sleep(0.9)
    b.shot("differ-2-number")
    b.js("tell('overture',{id:s.ally.id,wish:'same',number:'000 0000'})")
    sleep(0.6)
    ok("another number is no yes", b.js("s.ally.step") == "compare")
    a.click("#number-yes")
    a.until("s.ally?.step==='waiting'", 3)
    a.shot("differ-3-waiting")
    b.click("#number-no")
    ok(
        "Bob is warned",
        b.until("s.ally?.step==='over'&&$('number-text').textContent.includes('do not match')", 4),
        b.js("$('number-sheet').innerText"),
    )
    b.shot("differ-4-no")
    ok(
        "Ada is told",
        a.until("s.ally?.step==='over'&&$('number-text').textContent.includes('did not confirm')", 4),
        a.js("$('number-sheet').innerText"),
    )
    sleep(0.8)
    a.click("#number-yes")
    b.click("#number-yes")
    sleep(1)
    ok(
        "nobody joined",
        a.js("!inColumn('tacnet').length&&!s.duos.size&&!s.sheets.length&&!s.ally&&!s.joins")
        and b.js("cols.tacnet.state==='off'&&!s.duos.size&&!s.sheets.length&&!s.ally&&!s.joins"),
        words(b) + b.js("JSON.stringify([[...s.duos],s.sheets,s.ally,s.joins])"),
    )


def offgame():
    """Friends stay connected without the game."""
    a, b, say = two_games(friends=KNOW)
    ports = (G + 1, G + 2)
    a.until("s.now?.game", 5)
    quit_ = lambda *ps: [stopgame(p) for p in ps]
    quit_(*ports)
    ok("both games are closed", a.until("s.now&&!s.now.game", 12) and b.until("s.now&&!s.now.game", 12))
    a.js("s.said='';render()")
    sleep(0.6)
    a.shot("off-1-ready")
    ok("it can start for friends", a.js("s.mode==='start'&&!$('fire').disabled") and "friends can see you" in words(a), words(a))
    hold(a)
    ok("live without the game", a.until("cols.iff.state==='live'", 8), words(a))
    sleep(0.5)
    ok(
        "the table is honest",
        "ship" not in a.js("$('sums').innerText").lower() and "Only the callsign" in a.js("$('sums').innerText"),
        a.js("$('sums').innerText"),
    )
    ok("strangers wait", a.js("cols.stations.state") == "up" and "without the game" in words(a), words(a))
    print("  ", words(a))
    hold(b)
    ok("Bob sees Ada away", b.until("inColumn('iff').some(m=>m.status==='not in game'&&!m.lost)", 12), see(b))
    ok(
        "and nothing else",
        b.js("(m=>!m.ship&&!m.place&&!m.condition&&!m.handle&&m.shard!=='same')(inColumn('iff')[0])"),
        b.js("JSON.stringify(inColumn('iff')[0])"),
    )
    b.shot("off-2-friend")
    a.shot("off-3-own")
    a.js("tell('status',{intent:{call:'lfg'}})")
    ok("the status arrives", b.until("inColumn('iff')[0]?.intent?.call==='lfg'", 8), see(b))
    use(f"scene-{PART}-a.txt")
    fake(ports[0], 100)
    ok("the game is there, strangers too", a.until("cols.stations.state==='live'&&s.now.game", 15), words(a))
    ok("Bob sees the ship", b.until("!!inColumn('iff')[0]?.ship&&inColumn('iff')[0].status!=='not in game'", 12), see(b))
    quit_(ports[0])
    ok("closed again: away, not lost", b.until("inColumn('iff')[0]?.status==='not in game'&&!inColumn('iff')[0].lost", 14), see(b))
    ok("strangers pause", a.until("cols.stations.pause>0&&live(cols.iff)", 5) and "Strangers see you if" in words(a), words(a))
    a.shot("off-4-closed")
    a.js("hear.gameover({net:'stations'})")
    sleep(0.4)
    ok(
        "after 2 minutes friends go on",
        a.js("live(cols.iff)&&cols.stations.state==='up'&&changed()===0") and "Friends see your callsign" in words(a),
        words(a),
    )
    use(f"scene-{PART}-a.txt")
    say("a", "Ada_L")
    fake(ports[0], 60)
    ok("the name after the restart", b.until("inColumn('iff')[0]?.handle==='Ada_L'", 15), see(b))
    a.click("#fire")
    ok("one click stops it", a.until("!on()", 8), words(a))


def menu():
    """The game runs, but the player is still in its menu: friends stay, nothing old is shown, and both ways in and out work."""
    a, b, say = two_games(friends=KNOW)
    quiet = lambda k: (T / f"scene-{PART}-{k}.txt").write_text("silent")
    iff = lambda p, what, secs=14: p.until(f"(m=>m&&!m.lost&&({what}))(inColumn('iff')[0])", secs)
    say("a", "-", "foot||")
    a.until("s.now&&!s.now.mine?.handle", 8)
    hold(a)
    hold(b)
    ok("in the menu, and the friend is seen", iff(b, "!m.handle&&!m.ship"), see(b) + words(a))
    ok("she sees Bob with all", iff(a, "m.ship&&m.handle==='Bob_B'"), see(a))
    a.shot("menu-1-own")
    b.shot("menu-2-friend")
    print("  ", words(a))
    say("a", "Ada_L")
    ok("into the world", iff(b, "m.ship&&m.handle==='Ada_L'"), see(b))
    say("a", "-", "foot||")
    ok("back in the menu: no old ship, no old name", iff(b, "!m.ship&&!m.handle"), see(b))
    quiet("a")
    sleep(8)
    ok("a menu that says nothing: still there", iff(b, "!m.ship&&!m.handle"), see(b) + words(a))
    print("  ", see(b), words(a))
    ok(
        "and it says why",
        "No data from the game" in b.js("$('lists').innerText") and "No signal" not in b.js("$('lists').innerText"),
        b.js("$('lists').innerText"),
    )
    b.shot("menu-3-silent")
    say("a", "Ada_L")
    ok("into the world again", iff(b, "m.ship&&m.handle==='Ada_L'", 25), see(b) + words(a))
    quiet("a")
    quiet("b")
    sleep(8)
    ok("both in a silent menu, both there", iff(a, "true") and iff(b, "true"), see(a) + see(b))
    stopgame(G + 1)
    ok("closed from the menu", iff(b, "m.status==='not in game'"), see(b))
    say("a", "-", "foot||")
    use(f"scene-{PART}-a.txt")
    fake(G + 1, 60)
    ok("started into the menu", iff(b, "m.status!=='not in game'&&!m.handle", 18), see(b))
    say("a", "Ada_L")
    say("b", "Bob_B")
    ok("and both play again", iff(b, "m.ship&&m.handle==='Ada_L'", 25) and iff(a, "m.ship&&m.handle==='Bob_B'"), see(a) + see(b))
    ok("the friendship is untouched", a.js("s.friends.join()") == "Bobby" and b.js("s.friends.join()") == "Adele")


def both():
    """A friend in the squad: what the squad does not get takes nothing away."""
    a, b, say = two_games(friends=KNOW)
    together_(a, b)
    ok("friends and squad", all(p.until("inColumn('iff').some(m=>m.group&&m.nets.includes('iff'))", 12) for p in (a, b)), see(a))
    # Ada's own message for friends can take a while to get to somebody new. Until then, what the squad gets hides that.
    sleep(16)
    full = "(m=>[m.ship,m.condition?.hp,m.condition?.craft?.hull,m.condition?.craft?.shields?.length])(inColumn('iff')[0]??{})"
    ok("all of it at first", b.until(full + ".every(Boolean)", 10), b.js(f"JSON.stringify({full})"))
    print("  ", b.js(f"JSON.stringify({full})"), b.js("inColumn('iff')[0].nets.join()"))
    a.js("flip('tacnet','ship')")
    sleep(4)
    ok("the squad gets no ship, the friend still does", b.js(full + ".every(Boolean)"), b.js(f"JSON.stringify({full})"))
    a.js("flip('tacnet','condition')")
    sleep(4)
    ok("nor condition", b.js(full + ".every(Boolean)"), b.js(f"JSON.stringify({full})"))
    b.shot("both-1")
    a.js("want('Bobby',new Set([...given('Bobby')].filter(at=>adv.items[at].path!=='vehicle.state.annunciators.misl')))")
    ok("one value less", a.until("custom('Bobby')", 4))
    sleep(4)
    ok("the rest stays", b.js(full + ".every(Boolean)"), b.js(f"JSON.stringify({full})"))

    mine = read_api("h0", "/v1/access")
    his = read_api("h1", "/v1/access")
    site = mine["to_others"][0]
    miss, hull = "vehicle.state.annunciators.misl", "vehicle.state.health"
    ok(
        "the API says what the squad gets",
        [site["nets"]["tacnet"][k] for k in ("ship", "condition", "place")] == ["not_set", "not_set", "allow"]
        and site["nets"]["iff"]["ship"] == "allow",
        str(site["nets"]),
    )
    ok(
        "and Bobby",
        (site["friends"][0]["friend_name"], site["friends"][0]["values"][miss], site["friends"][0]["values"][hull]) == ("Bobby", "not_set", "allow"),
    )
    got = his["from_friends"][0]
    ok(
        "Bob's API says the same",
        (got["friend_name"], got["values"][miss], got["values"][hull], len(got["values"])) == ("Adele", "not_set", "allow", 159),
        str(his)[:300],
    )
    ok("no values in it", "Cutlass" not in str(his) + str(mine) and "Ada_L" not in str(his))
    b.js("openMenu(inColumn('tacnet')[0].id,'tacnet',document.querySelector('#list-tacnet .who, .person .who'))")
    b.js("showOne(inColumn('tacnet')[0],'tacnet')")
    sleep(1)
    ok("from the squad to all values", b.js("adv.open==='iff Adele'&&document.querySelectorAll('.given span').length>20"), b.js("adv.open"))
    b.shot("both-2-values")


def late():
    """The label for old news. The real delay is in tests/clients.rs."""
    a, b, say = two_games(friends=KNOW)
    together_(a, b)
    a.until("inColumn('iff').length===1", 10)
    ok("nothing at first", a.js("inColumn('iff')[0].late_s") == 0 and not a.js("document.body.innerText.includes('Delayed')"))
    a.js("window.keep=on_.contacts,on_.contacts=(m)=>{m.contacts.forEach(c=>{c.late_s=22});keep(m)}") if a.js("typeof on_!=='undefined'") else a.js(
        "s.contacts.forEach(m=>{m.late_s=22});render()"
    )
    ok(
        "the label",
        a.js("document.querySelector('#lists').innerText.includes('Delayed by 22 s')"),
        a.js("document.querySelector('#lists').innerText"),
    )
    a.shot("late-1")
    a.js("s.contacts.forEach(m=>{m.lost=true});render()")
    ok("not for who is lost", not a.js("document.querySelector('#lists').innerText.includes('Delayed')"))


def same_(a, b, shot=""):
    ok(
        "a number on both",
        a.until("s.ally?.duo&&s.ally.step==='compare'", 8) and b.until("s.ally?.duo&&s.ally.step==='compare'", 8),
        a.js("JSON.stringify([s.ally,[...s.duos]])") + b.js("JSON.stringify([s.ally,[...s.duos]])"),
    )
    sleep(0.9)
    ok(
        "the same one",
        a.js("$('number').textContent") == b.js("$('number').textContent") != "" and a.js("s.sheets.at(-1)==='number-sheet'"),
        a.js("$('number-sheet').innerText"),
    )
    if shot:
        a.shot(shot)
    b.click("#number-yes")
    sleep(0.8)
    ok("one yes is not enough", a.js("s.ally?.step") == "compare" and b.js("s.ally?.step") == "waiting", b.js("JSON.stringify(s.ally)"))
    a.click("#number-yes")


def duo():
    """A squad with a stranger, from the menu of the name."""
    a, b, c = win(0), win(1), win(2)
    ok("set up", setup(a, "Ada", SC) and setup(b, "Bob", SC) and setup(c, "Eve", SC))
    ok(
        "the name is fixed for friends and squad",
        [says(a, 1, n) for n in (1, 2, 3)] == ["Always", "Always", "Callsign only"] and a.js("!document.querySelector('#rows .grid button.always')"),
        says(a, 1, 1),
    )
    a.shot("duo-0-table")
    for w in (a, b, c):
        hold(w)
    ok("all are on", all(w.until("cols.stations.state==='live'&&inColumn('stations').length===2", 12) for w in (a, b, c)), words(a))
    ok("and nobody knows a name", a.js("s.contacts.every(m=>!m.handle)"))

    def who(w, name):
        id = w.js(
            f"(()=>{{const m=inColumn('stations').find(m=>m.name==='{name}');const b=[...document.querySelectorAll('#lists section')[2].querySelectorAll('.who')].find(e=>e.textContent==='{name}');b.id='who-{name}';return m.id}})()"
        )
        w.click(f"#who-{name}")
        sleep(0.15)
        return id

    items = lambda w: w.js("[...$('menu').children].map(e=>e.textContent+(e.disabled?' (off)':'')).join(' | ')")
    who(a, "Bob")
    ok("the menu of a stranger", items(a) == "Form a squad | Add friend | Show what they send | Mute", items(a))
    a.shot("duo-1-menu")
    a.call("Input.dispatchKeyEvent", type="keyDown", key="Escape", code="Escape", windowsVirtualKeyCode=27)
    ok("Escape closes it", a.js("$('menu').hidden&&!s.menu"))
    who(a, "Bob")
    a.js("$('menu').children[2].click()")
    sleep(0.4)
    ok(
        "what they send",
        a.js("s.screen==='people'&&!!document.querySelector('#people .body.open .facts')&&adv.open.startsWith('stations ')"),
        a.js("adv.open"),
    )
    a.shot("duo-1-sends")
    a.click("#to-home")
    sleep(0.3)
    who(a, "Bob")
    a.js("$('menu').children[1].click()")
    sleep(0.3)
    ok("add friend", a.js("s.sheets.at(-1)==='duo'&&$('duo-title').textContent==='Be friends with Bob'"))
    a.js("shut()")
    who(a, "Bob")
    a.click("#menu .key")
    sleep(0.3)
    ok(
        "the sheet says what they see",
        a.js("$('duo-lines').textContent.includes(s.now.mine.handle)&&!$('duo-go').disabled"),
        a.js("$('duo').textContent"),
    )
    a.shot("duo-1-ask")
    hold(a, 0.8, "#duo-go")
    sleep(0.4)
    ok("half a hold asks nobody", a.js("!s.duos.size&&!cols.tacnet.due") and b.js("!s.duos.size"))
    hold(a, 2.9, "#duo-go")
    ok("asked", a.until("[...s.duos.values()].some(d=>d.step==='asked')", 4), a.js("$('duo').textContent"))
    ok("the squad starts", a.until("cols.tacnet.state==='live'&&!!s.door", 8), words(a))
    a.shot("duo-2-asked")
    ok(
        "Bob is asked and sees the name",
        b.until("[...s.duos.values()].some(d=>d.step==='wants'&&d.handle===s.now.mine.handle)", 4),
        b.js("JSON.stringify([...s.duos])"),
    )
    ok("Eve hears nothing", c.js("!s.duos.size"))
    ok("no sheet jumps up", b.js("!s.sheets.length"))
    sleep(0.4)
    b.shot("duo-3-row")
    ok("the request has a button", b.js("document.querySelector('.person .ask.wait')?.textContent") == "Answer squad request")
    who(b, "Ada")
    b.click("#menu .key")
    sleep(0.3)
    b.shot("duo-4-answer")
    ok("Bob is warned", b.js("$('duo-lines').textContent.includes('in-game name now, and so does')"), b.js("$('duo').textContent"))
    hold(b, 0.8, "#duo-go")
    ok("half a hold says nothing", a.js("[...s.duos.values()][0].step") == "asked")
    hold(b, 2.9, "#duo-go")
    same_(a, b, "duo-4-number")
    ok(
        "they are in one squad",
        a.until("inColumn('tacnet').some(m=>m.name==='Bob')", 12)
        and b.until("cols.tacnet.state==='live'&&inColumn('tacnet').some(m=>m.name==='Ada')", 6),
        words(b) + a.js("JSON.stringify([...s.duos])"),
    )
    ok(
        "both see the name",
        a.js("inColumn('tacnet')[0].handle===s.now.mine.handle") and b.js("inColumn('tacnet')[0].handle===s.now.mine.handle"),
        a.js("JSON.stringify(s.contacts)"),
    )
    sleep(0.5)
    a.shot("duo-5-squad")
    ok("no sheet is left", b.js("!s.sheets.length"))
    # Eve asks Ada, who is in a squad: a no is not told. Then she asks Bob and calls it off.
    ok("once each", a.until("inColumn('stations').length===1", 6), a.js("JSON.stringify(s.contacts)"))
    sleep(4.2)
    ok("nothing is left over", a.js("!s.duos.size") and b.js("!s.duos.size"), a.js("JSON.stringify([...s.duos])"))
    a.js("document.querySelectorAll('#lists section')[1].querySelector('.who').click()")
    sleep(0.2)
    ok("the menu of the squad", items(a) == "Add friend | Move to squad | Show what they send", items(a))
    a.shot("duo-5-menu")
    a.js("closeMenu()")
    who(c, "Ada")
    c.click("#menu .key")
    sleep(0.3)
    hold(c, 2.9, "#duo-go")
    a.until("asking().length===1", 4)
    who(a, "Eve")
    a.click("#menu .key")
    sleep(0.7)
    ok(
        "keeping the squad comes first",
        a.js(
            "!$('duo-choice').hidden&&$('duo-yours').ariaPressed==='true'&&!$('duo-lines').textContent.includes('You leave')&&$('duo-go').textContent==='Hold to invite'"
        ),
        a.js("$('duo').textContent"),
    )
    a.shot("duo-6-choice")
    a.click("#duo-theirs")
    sleep(0.7)
    ok("Ada is told that she would leave", a.js("$('duo-lines').textContent.includes('You leave your current squad')"), a.js("$('duo').textContent"))
    a.shot("duo-6-leave")
    a.click("#duo-no")
    sleep(0.6)
    ok("the no ends it here", a.js("!s.duos.size&&!s.sheets.length"))
    ok("and is not told", c.js("[...s.duos.values()][0].step") == "asked")
    a.js("openDuo('x','Nobody')")
    sleep(0.2)
    ok(
        "the squad that runs is meant",
        a.js("$('duo-lines').textContent.includes('join your squad')&&$('duo-go').disabled"),
        a.js("$('duo').textContent"),
    )
    a.click("#duo .shut")
    c.click("#duo-no")
    ok("called off", c.until("!s.duos.size", 3))
    who(c, "Bob")
    c.click("#menu .key")
    sleep(0.7)
    hold(c, 2.9, "#duo-go")
    ok("Bob is asked, too", b.until("asking().length===1", 4))
    who(b, "Eve")
    b.click("#menu .key")
    sleep(0.6)
    b.click("#duo-theirs")
    sleep(0.6)
    hold(b, 2.9, "#duo-go")
    same_(c, b)
    ok(
        "Bob changes to Eve",
        c.until("inColumn('tacnet').some(m=>m.name==='Bob')", 15) and a.until("!inColumn('tacnet').length", 8),
        words(b) + words(c),
    )
    c.shot("duo-7-eve")
    # Ada asks Eve, who keeps the squad with Bob and invites Ada into it.
    sleep(4.2)
    before = c.js("cols.tacnet.squad+s.door.code")
    who(a, "Eve")
    a.click("#menu .key")
    sleep(0.7)
    hold(a, 2.9, "#duo-go")
    ok("Eve is asked", c.until("asking().length===1", 4))
    who(c, "Ada")
    c.click("#menu .key")
    sleep(0.7)
    hold(c, 2.9, "#duo-go")
    ok("Ada is invited", a.until("[...s.duos.values()].some(d=>d.step==='invites')", 4), a.js("JSON.stringify([...s.duos])"))
    sleep(0.7)
    a.shot("duo-8-invited")
    ok(
        "Ada hears who gets the name",
        a.js(
            "$('duo-lines').textContent.includes('Everybody in their squad sees')&&$('duo-choice').hidden&&$('duo-go').textContent==='Hold to join'"
        ),
        a.js("$('duo').textContent"),
    )
    ok("nobody is moved yet", c.js("inColumn('tacnet').length") == 1)
    hold(a, 2.9, "#duo-go")
    same_(c, a)
    ok(
        "three in Eve's squad",
        c.until("inColumn('tacnet').length===2", 15)
        and a.until("inColumn('tacnet').length===2", 6)
        and c.js("cols.tacnet.squad+s.door.code") == before,
        words(a) + words(c),
    )
    c.shot("duo-9-three")
    ok("all still on", all(w.js("live(cols.stations)&&live(cols.tacnet)") for w in (a, b, c)), words(b))


def fix():
    """Several faults that were found once and must not come back."""
    import base64, hashlib

    know(*KNOW)
    a, b = win(0), win(1)
    setup(a, "Ada", SC)
    setup(b, "Bob", SC)
    un = lambda t: base64.urlsafe_b64decode(t + "=" * (-len(t) % 4))
    raw = un(SC.strip().split(".")[1])[:-4]
    adr = raw[32:].replace(str(SP).encode(), str(SP + 100).encode())
    body = raw[:32] + bytes(32) + b"K7M2Q" + adr
    inv = "tpi3." + base64.urlsafe_b64encode(body + hashlib.sha256(b"tpi3" + body).digest()[:4]).decode().rstrip("=")
    a.write("#squad-code", inv)
    a.click("#join button")
    ok("asks about the other server", a.until("s.sheets.includes('trust-sheet')", 5), a.js("$('squad-says').textContent"))
    a.click("#trust-sheet .two .shut")
    sleep(0.5)
    ok("no is no dead end", a.js("!cols.tacnet.due&&!pending()&&!$('fire').disabled"), words(a))
    a.until("cols.iff.terms!==null")
    hold(a)
    hold(b)
    ok("both on", a.until("cols.iff.state==='live'", 8) and b.until("cols.iff.state==='live'", 8), words(a))
    ok("friends get the name", b.until("s.contacts.some(m=>m.friend&&m.handle)", 8))
    a.js("want('Bobby',new Set([...given('Bobby')].filter(at=>at>1)))")
    sleep(6)
    ok(
        "less for one still gives the name",
        a.js("s.gives.get('Bobby')&&given('Bobby').has(0)&&!given('Bobby').has(1)&&!waits('Bobby').length")
        and b.js("s.contacts.some(m=>m.friend&&m.handle&&!m.place)"),
        a.js("JSON.stringify([...given('Bobby')])"),
    )
    a.js("want('Bobby',null)")
    sleep(0.5)
    a.click("#new-squad")
    a.until("more().includes('tacnet')", 5)
    a.js("flip('tacnet','ship')")
    sleep(0.5)
    a.until("more().includes('tacnet')", 5)
    sleep(0.8)
    a.click("#fire")
    a.until("cols.tacnet.state==='live'", 8)
    sleep(4)
    b.write("#squad-code", a.js("s.door.code"))
    b.click("#join button")
    b.until("more().includes('tacnet')", 5)
    sleep(0.8)
    b.click("#fire")
    b.until("cols.tacnet.state==='live'", 10)
    a.until("inColumn('tacnet').length===1", 6)
    ok(
        "Ada was there before Bob",
        b.until("inColumn('tacnet').length===1", 8) and b.js("!came(inColumn('tacnet')[0])"),
        b.js("JSON.stringify([[...s.came],cols.tacnet.since,performance.now()])"),
    )
    a.click("#squad")
    sleep(0.4)
    a.click("#members button")
    sleep(1.4)
    ok(
        "the question stays",
        a.js("$('members').querySelector('button').textContent") == "Really?" and "ago" in a.js("$('members').textContent"),
        a.js("$('members').textContent"),
    )
    ok("Stop is there with a sheet open", a.js("!$('halt').hidden&&!$('halt').closest('[inert]')"))
    a.shot("fix-1-sheet")
    a.click("#code-sheet .shut")
    a.js("s.fold=false;render()")
    a.click(cell(2, 2))
    sleep(0.9)
    a.mouse("mousePressed", "#fire")
    a.js("flip('stations','place')")
    sleep(0.2)
    a.mouse("mouseReleased", "#fire")
    sleep(0.5)
    ok("a click only for what was shown", a.js("s.mode==='refresh'&&waiting().length===2"), words(a))
    a.click("#undo")
    sleep(0.5)
    a.js("ally({step:'wants',id:'x',name:'Cy'})")
    sleep(0.3)
    a.click("#halt")
    ok("Stop under a question", a.until("!on()", 6), words(a))
    ok("the question ends", a.until("s.ally&&s.ally.step==='over'", 5))
    a.shot("fix-2-over")
    sleep(0.9)
    a.click("#number-yes")
    ok("and closes", a.js("$('veil').hidden&&!s.ally"))
    a.js("tell('backup',{password:'made up words'})")
    a.until("you.file.says.textContent.startsWith('Written')", 8)
    f = a.js("you.file.says.textContent")[len("Written to ") :]
    data = base64.b64encode(Path(f).read_bytes()).decode()
    sleep(0.8)
    hold(a)
    a.until("cols.iff.state==='live'", 8)
    a.js("tell('restore',{data:'%s',password:'not these words'})" % data)
    sleep(2.5)
    ok("a wrong password stops nothing", a.js("cols.iff.state==='live'"), words(a) + a.js("you.file.says.textContent"))
    a.js("tell('restore',{data:'%s',password:'made up words'})" % data)
    ok("restored, and off", a.until("!on()&&you.file.says.textContent.startsWith('Restored')", 8), words(a) + a.js("you.file.says.textContent"))
    a.until("!pending()", 4)
    sleep(0.8)
    hold(a)
    ok("on after a restore", a.until("cols.iff.state==='live'&&cols.stations.state==='live'", 8), words(a))
