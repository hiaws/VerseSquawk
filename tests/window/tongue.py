import pathlib

import words as book
from driver import *


def texts():
    """Every text of the window is there in every language, with the same names and numbers in it. Without a window."""
    for name in book.languages():
        bad, n = book.wrong(name)
        ok(f"{name}: {n} texts", n > 500 and not bad, "\n".join(bad[:20]))


def tongue():
    """The language beside Settings: every page and sheet changes at once, all of it fits, and a restart keeps it."""
    a, b, say = two_games(friends=KNOW)
    ok("two players", together_(a, b))
    ok("English at first", a.js("lang") == "en" and a.js("$('tongue').textContent.trim()") == "EN", a.js("lang"))
    place = a.js("(()=>{const g=$('gear').getBoundingClientRect(),t=$('tongue').getBoundingClientRect();return t.left-g.right})()")
    ok("right of Settings", 0 <= place < 12, str(place))
    a.click("#tongue")
    sleep(0.3)
    a.shot("tongue-1-menu")
    a.click("#tongues [lang=de]")
    sleep(0.4)
    ok("German at once, and still on", a.js("$('gear').textContent") == "Einstellungen" and a.js("$('fire').textContent") == "Uplink beenden" and a.js("live(cols.tacnet)"), words(a))
    ok("the menu is gone", a.js("$('tongues').hidden&&$('tongue').textContent.trim()") == "DE")
    b.click("#mine")
    sleep(0.3)
    for one in ("[data-call=lfg]", "[data-what=industry]", "[data-what=mining]"):
        b.click(one)
        sleep(0.3)
    b.js("closePick()")
    ok("German for what others send", a.until("$('lists').textContent.includes('Gruppe gesucht')", 6), a.js("$('lists').innerText"))
    a.shot("tongue-2-german")
    b.js("tell('stop')")
    ok("and for what the program says", a.until("s.recent.some(r=>/^hat |^ist /.test(r.text))", 12), a.js("JSON.stringify(s.recent)"))
    walk = pathlib.Path(book.WINDOW.parents[1] / "tests/window/walk.js").read_text(encoding="utf-8")
    a.js(walk + f";const every={json.dumps(book.languages())};" + "window.walked=null;setTimeout(()=>{walk(50).then(async(one)=>{const all={};for(const to of every)Object.assign(all,Object.fromEntries(Object.entries(await walk(50,to)).map(([k,v])=>[to+' '+k,v])));window.walked=[one,all]}).catch((e)=>{window.walked=[{error:[e.stack]},{}]})},100);1")
    ok("walked", a.until("window.walked!==null", 30 + 30 * len(book.languages())))
    forgotten, tight = a.js("window.walked")
    # What the API calls its fields stays as it is.
    forgotten = {k: v for k, v in forgotten.items() if not k.startswith("guide") and k != "settings, API guide"}
    ok("nothing stays English", not forgotten, json.dumps(forgotten, ensure_ascii=False)[:900])
    ok("all of it fits", not tight, json.dumps(tight, ensure_ascii=False)[:900])
    a.js("speak('de')")
    sleep(0.4)
    a.p.kill()
    a.p.wait()
    sleep(1)
    next_ports()
    a = win(0)
    ok("German after a restart", a.until("lang==='de'&&$('to-home').textContent==='Startseite'", 10), a.js("lang"))
    a.shot("tongue-3-again")
