# Examples

Apps that use [Verseband's API](../docs/MANUAL.md#the-api-on-this-computer). Take them as they are, or as a start for your own.
They are under the MIT licence, like Verseband. Only the [ship drawings](panel/page/ships/README.md) are not: their shapes belong to Cloud Imperium.

## The panel

![The panel on its own, and slim beside another window. All players are made up.](../docs/images/panel.png)

*The panel on its own, and slim beside another window. All players are made up.*

Who is online, with ship, place, health, hull and shields. Who needs help stands out in red.

- **You:** your ship turns on a table, with the sides of its shield around it. On foot, it is your heartbeat.
- **Everybody else:** a ship in its shield. It empties as the hull goes down.
- **Down, but not dead:** a flat line with a blinking *AID*, above all other trouble. It lights up three times when it happens.
- **Dead:** a skull for 15 seconds. After that, it no longer counts as needing help.
- **Map:** Stanton, Pyro and Nyx from above, with everybody who shares their place.

It comes with Verseband: click *Panel* beside the uplink. Another click hides it, and the overlay stays. The panel needs no key then, and closes with
Verseband.

**Without that,** for example to start it by itself:

1. Start Verseband, then `verseband-panel.exe` in the same folder.
2. On Verseband's main page, under *API*, click *Make a key* or *New key*, and paste it into the panel. *New key* ends the old
   one, so other apps need the new one too.

The panel only reads. It cannot start your uplink or press anything in the game. If you paste a key and want it, Windows remembers the key, in its
Credential Manager. *Forget the API key* in the panel, under *Colours*, removes it.

**Colours:** 16 themes, or your own accent. *Match my ship* changes them with the maker of your ship.
*No moving effects* keeps everything still. Minimised, the panel draws nothing.

### The overlay

![The overlay over a game, with three people who need help. All players are made up.](../docs/images/overlay.png)

*The overlay, and its settings in the panel. All players are made up.*

A short list over the game: who is there, and how their ship or health is. Whoever needs help comes first, in red, with what is wrong
and where. Somebody who is down but can still be helped up is above all others, and lights up when they go down. With nobody to show, there is
nothing on the screen.

Open it with the *Overlay* button at the top of the panel. There you also choose who is in it, how much of the background can be seen,
and its size. It has the colours of the panel. *Move it* lets you drag it. At all other times, every click goes through to the game.

- Star Citizen has to run in **Borderless**. In Fullscreen it can cover the overlay.
- It is an ordinary window that stays on top. It does not touch the game.
- The panel has to run. You can hide or minimise it.

### Beside Spooner Systems

If [Spooner Systems](https://github.com/citizenspooner/SpoonerSystems-Beta) is running, the panel offers *Snap to Spooner Systems*.
It then becomes slim, sits at the edge of that window and moves with it. If Spooner Systems fills the screen, a small tab stays at the
edge, and a click opens it. When you close Spooner Systems, the panel is free again.

Nothing in Spooner Systems is changed or read. The panel only looks where its window is. The two projects are not connected, so
please do not report problems with the panel there.

For any other program: `verseband-panel.exe --snap-to Other.exe`

### Make it yours

The look is a web page. It is inside the program, but a folder `page` next to `verseband-panel.exe` is taken instead. Copy
[the one of your version](https://github.com/hiaws/VerseSquawk/tags) there, from `examples/panel` in the source. Change it with any text editor, then press F5 in the panel. F12 shows
the browser's tools. You need no Rust for it. No update touches your folder, so after one, look whether the new `page` has more. Without the folder, the panel is as it was.

| File | What is in it |
|---|---|
| `themes.js` | The colours. A theme is one line with three of them |
| `panel.css` | The look |
| `panel.js` | What is shown. `show()` gets the answer of the API once a second |
| `overlay.html`, `.css`, `.js` | The overlay. It opens in a browser, too |
| `shared.js` | The words for a place, a state and a time, for both |
| `stage.js` | The turning ship and the heartbeat |
| `map.js`, `places.js` | The map, and where the places are |
| `symbols.js` | The small signs |
| `ships.js` | Finds the drawing for a ship, and has a plain one for all others |
| `ships` | The drawings of the ships, see below |
| `index.html` | The parts of the window. Open it in a browser to work with sample data |
| `sample.js` | The sample data, in the form of the API's answer |

- **More people to test with:** switch on *Simulate players* in Verseband, under *Settings > Demo mode*.
- **Names and places come from other players.** Only put them in as text, as `make()` does, and never with `innerHTML`.
- The page can load only its own files, and it never gets the key. `main.rs` asks the API, and `overlay.rs` is the overlay's window.

### Other ship drawings

The drawings are in the folder `ships` inside of `page`. A ship without one is shown as a plain ship. To add or change one:

- `shapes.js`: every ship from above, nose up, as one SVG path on a grid of 1024. The name is the ship's name in small letters with
  hyphens: `Object.assign(SHIPS, { "drake-cutlass-black": "M253 24l-6 65…" });`
- `drake-cutlass-black.js`: the lines for the turning ship, each a row of x (right), y (forward), z (up):
  `hologram("drake-cutlass-black", { "lines": [[0, 480, 0, -48, 300, 14], …] });`

These lines show through the hull. For a ship that hides what is behind it, give it lines of its own for every angle. `unpack` in
`stage.js` describes that form.

The shapes of the ships in the game belong to Cloud Imperium, also in the drawings that come with the panel. Keep that in mind before you
share them.

To change the program itself, you need [Rust](https://rustup.rs) and [the source](https://github.com/hiaws/VerseSquawk):

```powershell
cargo run --release --example verseband-panel
```

## Your own app

Any language that can fetch a web address will do. This is all it takes in Python:

```python
import json, os, urllib.request

key = input("API key: ")
# This file is only there while the API is open. Send the key only then.
with open(os.path.expandvars(r"%LOCALAPPDATA%\Verseband\api.json")) as file:
    url = json.load(file)["url"]
request = urllib.request.Request(url, headers={"Authorization": "Bearer " + key})
for who in json.load(urllib.request.urlopen(request))["contacts"]:
    print(who["name"], "-", who["ship"] or "no ship", "-", who["place"] or "place not shared")
```

The [manual](../docs/MANUAL.md#the-api-on-this-computer) explains every field.

Unofficial. Not made or endorsed by Cloud Imperium.
