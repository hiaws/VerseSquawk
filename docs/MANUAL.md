# Manual

What is not in the [README](../README.md): every net in detail, a server for others, the mirror and the API.

## Try it

```powershell
powershell -ExecutionPolicy Bypass -File build.ps1
dist\versesquawk-server.exe
```

The server shows a *server code*. Start the client and paste it. On the page of the Tacnet, leave the squad code empty to
start a squad. All this works without the game. It has to run only to transmit:

```powershell
dist\VerseSquawk\versesquawk.exe
```

The same client without a window, in the terminal:

```powershell
dist\VerseSquawk\versesquawk-terminal.exe
```

The terminal client asks what to share, shows everything once more, and starts only when you type `SHARE`. Ctrl+C stops.

Your squad then needs two things from you: the server code once, and the *squad code* that the window shows, such as
`K7M2Q-83TF`. Or send them the invite, which has both in it.

For several clients on one computer, give each its own `--home FOLDER` and `--api-port PORT`. Without the game:

```powershell
python tools\fake_game.py --passphrase test --recording RECORDING.jsonl
dist\VerseSquawk\versesquawk.exe --game-port 2950
```

With `--game-port` alone the client asks for the passphrase (here `test`), so that the real one goes to the real game
only. Otherwise it reads it from the game's settings. The stand-in for the game needs Python with `grpcio`, the SDK's
generated Python files and a recording, which are not in this repository.

Both take the same options, and share the id, the friends and the trusted servers. The terminal client runs one net.

## The nets

The nets run independently, and in the window several at the same time. Each has its own connection, its own terms to agree
to, its own hold and cut, and its own temporary id. They can use different servers. Cutting one leaves the other on air.

| Net | What the name means | Who can read you | Always sent | You choose |
|---|---|---|---|---|
| **All stations** | The radio call to everybody who listens | Strangers: everyone on the same shard and server, up to 100 people | That somebody is there | Callsign, location |
| **IFF** | Identification, friend or foe: how a military transponder tells friends from strangers | Only people who added you and whom you added. No invite | In-game handle | Callsign, ship, location |
| **Tacnet** | Tactical network: a squad's own radio net | Everyone who was let in with the squad code or the invite, up to 32 people | Callsign, ship, status, condition | Location, in-game handle |

- On the Tacnet the handle is off for the squad. It always goes along sealed for your friends, and
  nobody else can open it or see who your friends are. The terms say so before you agree.
- **Condition** is health, seat, hull, shields, fuel, mode, countermeasures, warning lights, and alerts for missiles,
  incoming fire and damage. The game has no value for "in combat", so the alerts are what it does show.
- Somebody whom you hear on several nets is one contact. Between Tacnet and IFF this works for friends only. If you use
  All stations as well, your squad and friends also learn which contact there is you. The terms say so.
- The handle is what the other player's program says. Nobody checks it. A friend is one because of the code, not the name.

## All stations

- **Which shard.** The game writes it into its log, `Game.log`, whenever you enter the game world. Your program looks only
  for that in there. If it cannot find the log, *Game Telemetry Debug Info* helps, under *Options > Comms, FOIP, VR & Head
  Tracking*: then the telemetry says it too.
- **Comm array disconnected** means that you are on no shard, such as in the menu. You can stay connected. When you enter
  the game world, it connects by itself. It transmits by itself only if you held *Hold to restore* less than 2 minutes ago.
- **Who hears you.** Your program works out a room and a key from the shard's ID and the server's certificate
  (Argon2id, on purpose slowly). Only who has the same ID finds the same room.
- **The server never gets the ID,** and neither the window nor the API shows it. A server that learns the ID in another
  way, for example by playing on that shard, can read along. So can everybody else who learns it.
- **Treat it as public.** That is why only the callsign and the location can be sent there, and only if you want.
- **Another shard, or the menu, ends the transmission.** You have to hold the button again to be seen there. Only if the
  game itself was gone and is back on the same shard within 2 minutes, it goes on.

## Squads

- **Joining and leaving** happens on the page of the Tacnet. Type or paste a code or an invite there, or leave the field
  empty for a new squad, and hold the switch. *Leave squad* gives up your place, and the field is there again for the
  next one. An invite also works where the first page asks for the server.
- **The code.** The first five characters are the squad's name, given by the server. The last four are a secret that
  the server never gets. Your program proves that it knows them without showing them (SPAKE2).
- **Guessing.** After 5 wrong tries the short code is closed, and everybody in the squad is told about each. The invite
  still works, because its secret is long. Anybody in the squad can make a new code, and then the old code and the old
  invite open nothing.
- **Coming and going.** Whenever somebody comes in or is out, the squad gets a new key (MLS, RFC 9420). Who comes in
  cannot read what was sent before, and who is out cannot read what is sent later.
- **A new code whenever somebody goes.** Who left knows the old code, so it dies with their place, and so does the old
  invite. All members see the new one. Nobody has to do anything.
- **Taking somebody out.** Every member can, with the × at a contact, or *Take out* for those who are silent. The others
  read who did it. Whoever is out needs the new code.
- **Lost signal.** A contact turns grey as soon as the server says that the connection is gone, or after 35 seconds
  without a word. After 5 minutes it is gone. Cutting the transmission removes it at once. With nothing new to say, a
  program is silent for 15 seconds, so up to that is normal: see [MESSAGES.md](MESSAGES.md).
- **Lost connection.** Your place is kept for 5 minutes (`--seat SECONDS` at the server), and your program comes back by
  itself. Disconnecting gives the place up at once.
- **Another choice** of what you share needs a new agreement, but you keep your place meanwhile.
- **The end.** A squad with nobody in it is deleted. Squads are only in the server's memory, so a restart of the server
  ends them all, and everybody has to join a new one.

## Friends

**In the squad:** press *Add friend* at a contact. The other person accepts, and both windows show a six-digit number.
Read it out to each other, for example over voice chat. Only if both of you say that it is the same, the two programs
exchange the permanent ids.

If the server or somebody else swapped the keys on the way, the numbers differ. Each attempt has a chance of one in a
million to go unnoticed. The number protects you only if you really compare it, and over a channel where you know the
other's voice.

**By code:** exchange the friend codes on the page of IFF, with *Add a friend*. Both must add each other. Send them over a channel that you
trust, because here nothing is compared.

Your contact book is only on your computer, encrypted for your Windows user. For another computer or a new Windows, make a
backup in the window's settings or with `versesquawk-terminal friends backup FILE`. It is encrypted with a password of at least
10 characters. Whoever has the file and the password can pretend to be you towards your friends.

## A server for others

The server speaks HTTP and HTTPS (WebSocket) on one port. In your own network:

```powershell
dist\versesquawk-server.exe --listen 0.0.0.0:8470 --address http://192.168.1.20:8470
```

Behind Cloudflare, with a tunnel that points to `http://127.0.0.1:8470`:

```powershell
dist\versesquawk-server.exe --cloudflare --address https://squawk.example.org
```

- `--address` is what the codes tell the clients. `--cloudflare` accepts only requests that came through Cloudflare, and
  counts connections by the visitor's address instead of Cloudflare's. It refuses every connection that comes neither from
  this computer (the tunnel) nor from one of Cloudflare's own addresses, so that nobody can claim another address.
- With the normal proxy instead of a tunnel, use a port that Cloudflare supports (such as 443 or 8443 for HTTPS) and the
  mode "Full". "Full (strict)" does not accept the self-signed certificate.
- With another proxy between Cloudflare and the server, such as Caddy or nginx, that proxy has to run on the same computer
  or in the same container network namespace, pass on `CF-Connecting-IP`, and let only Cloudflare's addresses in itself.
- **Cloudflare cannot read along.** Inside the WebSocket runs the server's own TLS, and clients check its self-signed
  certificate as before. Cloudflare sees internet addresses, times and amounts of data.

**Limits:** 40 connections and 4 squads for each address, 256 squads, 100 people on IFF and 100 on each shard, of whom at
most 4 from one address. Too many knocks at a squad or too much data are refused as well.

**Updates:** The server has versions and releases of its own, and not every new client needs a new server. It asks GitHub at
the start and every six hours, and says when there is a newer one, but never installs it itself. `versesquawk-server update`
does that. It takes only versions that are signed with the project's own security key as a server. The new one runs from the
next start on, and all squads end then. If client and server do not fit together, the client says so. Servers before 0.6.0 look
for updates among the clients' releases, where 0.6.0 is the last server.

## The window

1. **Type your callsign and the server's code** on the first page. The game does not have to run.
2. **Choose a net and what the others may see.** The optional parts are off. The Tacnet has a field for the squad's code.
3. **Read the terms and hold the net's switch to agree.** The dark window comes to life with it, and goes dark again if you
   let go. Then it connects to the server, checks its certificate and goes into the squad. The squad sees that somebody is
   there, but not who.
4. **Hold the big button to transmit.** Let go early, and nothing was sent. "Transmitting" comes when the first message
   is really out. This needs the game.
5. **Press it to cut.** You can transmit again with another full hold, until you disconnect. Another choice of what you
   share needs a new agreement.
6. **Hold the switch for one second** to disconnect. In the dock, there is a button for it. Let go early, and nothing
   happens. Cutting the transmission never needs a hold.

- **The net buttons** show how each net is, also when another one is in front: connected, on air, paused or link lost. The
  switch, the big button, the terms and the choices belong to the net in front. The contacts and the monitor are for all nets.
- **The monitor** says for every net what goes to whom, and what you do not share there. Below that is the log: every
  message as it is sent, with its number and its sealed size. A message goes out when something changes, and every 15
  seconds otherwise. The log is only in the window's memory, at most 200 lines, and gone when you close it.
- **Advanced** makes the window wider and lists everything that the game says about you: name, value, and the nets that it
  goes to. A bright net gets it now, a dim one when you transmit there. What has no net never leaves your computer. Your
  money is in that list too, so close it when you stream. It is only read while it is open.
- ***Hide*** closes the terms and the monitor, and the window gets smaller.
- **IFF** has your friends on its page. Add one by code there, or take one off the list with *Remove*.
- **The squad code is covered** until you click it, so that it does not show in a stream. *Copy code* works without showing it.
- **On air** the button breathes, and a wave leaves the scope with every message.

### If the game goes away

The transmission pauses, and the others see that your signal is lost. If the telemetry is back within 2 minutes, it goes
on by itself, and you hear it. After that you have to hold the button again. All stations goes on only on the same shard.
A press on the big button ends the waiting. The terms say this before you agree.

### The last state at the next start

When you go on air, the program remembers which nets you were connected to, which of them were on air, and what you shared
on each. At the next start the window offers this once:

- It lists every net with what it would send and to whom, and the terms of each. Nothing is connected or sent yet.
- Switch off what you do not want back. For the Tacnet, type the code of a squad to join it. Otherwise it starts a new
  one, because the code from last time opens nothing any more.
- **Hold to restore** counts as your agreement for the nets that are switched on. It connects them, and puts those on air
  that were on air. If the game is not there yet, it waits for it for up to 2 minutes. Let go early, and nothing happened.
- **No, start normally** forgets it. It is not offered again until you have been on air again.

Windows' setting for fewer animations makes the start a short fade.

### Good to know

- **The colours follow your ship.** The game names the vehicle by class, such as `DRAK_Cutlass_Black`, and the part
  before the first `_` is the maker. On foot it is neutral. The class stays on your computer. The colours are guesses,
  not official ones. Green always means that somebody can see you.
- **The scope shows who is there, not where.** No directions are sent. Nearer to the middle means heard more recently.
- **Dock** makes the window a strip, **Wide** puts the monitor beside the controls, the needle keeps it above the game.

The window uses Windows' WebView2. Its page is part of the program: it opens no port, may load nothing from the network,
and never gets the API's password. The program decides what is sent, with the same code as the terminal client.

## What it promises

| Promise | How |
|---|---|
| The server cannot read anything | The squad's key is made among its members with MLS, and the server never has it. It also never gets the secret half of the code. On IFF, what you share is sealed with a key that only your friends can work out. |
| Your squad cannot read what is for friends | That part is sealed again, with a key that only your friends can work out. |
| Who comes later cannot read what was before, and who is out cannot read on | The key changes every time (MLS). |
| Nobody sits between you and a new friend | Both compare a six-digit number that any swapped key changes. |
| Members cannot pretend to be each other | Every message is signed with the sender's temporary key (Ed25519). |
| Old messages cannot be played again | Each has a number and a time. The clocks may differ by 2 minutes. |
| The size gives nothing away | Every state has the same length, whatever is in it. |
| Only the server that you trust | Each has its own certificate. You are asked once. With another one, the client stops before it says anything. |
| The passphrase goes to the game only | Before it is sent, the program checks that it is StarCitizen.exe in the game's folder that listens there. Not if you type the passphrase or the port yourself. |
| Strangers cannot follow you | The temporary id is new for every connection on the Tacnet, and for every transmission on IFF and All stations. The permanent id goes only to people whom you add as friends, sealed for them. |
| Friends recognise you | Both must have added each other. Everybody else sees random bytes. |
| You notice silent readers | The window and the page count who is connected to the squad without saying who they are, as far as the server is honest. |
| You decide every time | No autostart. You agree to the terms once per connection, and every transmission needs its own full hold. The terminal needs a keyboard. Two exceptions are in the terms: telemetry that is back within 2 minutes, and one hold at the start that restores what the window lists. |
| Nothing is stored about the squad | The server has no log and no files but its certificate. Squads are in its memory only. The client keeps your id, friends, trusted servers and the choices of your last transmission, encrypted for your Windows user. No values from the game are among them. |

## The two ids

- **Permanent:** `versesquawk-terminal id` shows your friend code. `versesquawk-terminal id --reroll` makes a new one and deletes your
  friends, who no longer recognise you either.
- **Temporary:** made for every connection or transmission, and the only id that the server and the squad see. The callsign comes with
  it, encrypted.

See "Friends" above, or use `versesquawk-terminal friends add NAME CODE`. Your friend must add you too.

## The mirror

Your own telemetry for other programs on this computer, exactly as the game sends it. A program that is made for the
game's telemetry only needs another port:

| | The game | The mirror |
|---|---|---|
| Address | `127.0.0.1:2942` | `127.0.0.1:2943`, or `--mirror-port PORT` |
| Service | `sc.game.telemetry.v1.GameTelemetryService` (gRPC, HTTP/2 without TLS) | the same |
| Passphrase | `authorization: Bearer …` | the same as the game's |
| `TelemetryStream` | every frame | the same frames, byte by byte |
| `ListTriggerableActions` | yes | passed on to the game |
| `TriggerGameAction` | yes | refused with `PERMISSION_DENIED`, unless you allow it |

- Switch it on in the window's settings, or run `versesquawk-terminal mirror`. It is off at every start.
- **It has everything in it,** also your money and CrimeStat, which VerseSquawk never sends to others. That is why it asks
  for the game's passphrase, and why it is open to this computer only.
- Any number of programs share one connection to the game. If the game ends, they get `UNAVAILABLE`, as from the game.
- Actions, such as the landing gear, are a switch of their own (`mirror --actions`). VerseSquawk never presses anything.
- It needs no server and no net. Nothing leaves your computer.

## The API on this computer

While a net is connected, `%LOCALAPPDATA%\VerseSquawk\api.json` holds `url` and `token`. Read only, and every request needs
`Authorization: Bearer <token>`. The token is a new one every time. Without a transmission there is nobody in it, not even
you.

In the window, *Settings > For developers* has a switch for the API, its port, an example to copy, and the demo. The port
and the switch are kept. `--api-port` and `--no-api` count more, for that start.

**The demo** fills the API with made-up players, so that you can test your program without a squad, a server or the game:
in the window under *For developers*, or without a window with `versesquawk-terminal demo`. It never starts by itself.

- In the window you choose how many friends, squad members and strangers there are, up to 30 each. *Calm* means that
  everybody is well, *Battle* that everybody fights, and *Everything* is a bit of all.
- *Demo in the Board* starts the demo and opens the [Board](../board/README.md) with it.

- Nothing is sent or received. While it is on, only made-up players are in the API, and your real ones are not. The window
  goes on showing the real ones.
- `demo` is `true` in `/v1/contacts`, and in every `transponder` in `/v1/telemetry`. All callsigns begin with *Demo*.
- With *Everything* and the numbers that are set at first, they show every case within three and a half minutes:

| Who | What they show |
|---|---|
| Demo Falcon, Demo Raven | Pilot, who is a friend, and gunner in one ship: a missile, fire, damage, falling shields and hull, warnings, repairs |
| Demo Comet | On foot, EVA, hurt, downed, dead, and back |
| Demo Granite | Flying, quantum travel with destination and countdown, landed |
| Demo Nomad | A friend on all three nets, and still one entry |
| Demo Lantern | A friend on IFF only |
| Demo Ember | In the squad, but shares only the callsign |
| Demo Harbor | Loses the connection, is gone, and comes back with another id |
| Demo Onyx, and one without a name | Strangers on All stations |
| `nets` | Silent and away members, and an IFF server that cannot be reached for a moment |

**`GET http://127.0.0.1:8480/v1/telemetry`** has everybody by their temporary id, in the shape of the game's own telemetry
(`TelemetryStreamResponse` of the Star Citizen SDK 5.0.4). So `<id>.vehicle.state.name` is that player's ship:

```json
{
  "q3Vx…": {
    "transponder": { "callsign": "Bob", "handle": "Bob_L", "me": false, "demo": false,
                     "friend": true, "friend_name": "Bobby", "group": true, "nets": ["tacnet", "iff"],
                     "age_s": 1, "lost": false, "status": "flying", "alert": null, "warnings": [] },
    "actor": { "vitals": { "health": { "current": 87, "max": 100 }, "oxygen": { "current": null, "max": null } } },
    "vehicle": { "state": { "name": "Drake Cutlass Black", "class_name": null, "health": 0.9 } },
    "turret": null
  }
}
```

(Shortened: every field of the game's is there.)

- What was not sent is `null`, and `…_UNSPECIFIED` where the game has named states, such as
  `ACTOR_CREW_ROLE_UNSPECIFIED`. So `false` and `0` always mean what they say.
- A part of which nothing was sent is `null` as a whole, such as `turret`. The game leaves it out in that case.
- Health is in percent, so `max` is 100. `shields.level` is the mean of the sides. `eta_seconds` comes in steps of ten.
- `transponder` is ours. It has what the game's telemetry has no place for. See below for `friend`, `group` and `nets`.
- It is JSON to be fetched, with new values as they arrive. For your own telemetry as the game's gRPC stream, there is the
  mirror.

**`GET http://127.0.0.1:8480/v1/contacts`** has the same people in short, and how each net is:

```json
{
  "version": 5,
  "demo": false,
  "nets": {
    "tacnet": { "server": "http://127.0.0.1:8470", "connected": true, "on_air": true, "silent": 0, "away": 0 },
    "iff": null,
    "stations": null
  },
  "me": { "id": "…", "callsign": "Ada", "nets": ["tacnet"], "group": true, "friend": false, "…": "as below" },
  "contacts": [
    { "id": "…", "callsign": "Bob", "handle": "Bob_L", "ship": "…", "place": "…", "status": "flying",
      "condition": { "hp": 87, "role": "pilot", "craft": { "hull": 90, "shields": [100, 50], "mode": "SCM" } },
      "friend": true, "friend_name": "Bobby", "group": true, "nets": ["tacnet"], "age_s": 1, "lost": false }
  ]
}
```

**Who is who**

| Field | What it says |
|---|---|
| `friend` | You added each other. `friend_name` is the name you gave them, and the only one here that nobody can fake |
| `group` | They are in your squad |
| `nets` | On which nets they are heard now, or were heard last if `lost` is true |

- `friend` and `group` do not depend on each other, or on a net: both, one or none can be true. A program that asks these
  two goes on working when another net comes. Strangers on All stations have both `false`.
- **One person, one entry.** If somebody is known on several nets, the values are put together. The id is then the one of
  the Tacnet, or else of IFF.
- Temporary ids change. To know a friend again, use `friend_name`. Strangers cannot be known again, on purpose.
- `lost` is true when the connection is gone or nothing was heard for 35 seconds, and `age_s` says for how long. Up to 15 is
  normal. `silent` are connected to the squad
  without transmitting, `away` have lost the connection and still have their place.
- A net is `null` while it is off. `me` is `null` while you do not transmit on any.

## If Cloud Imperium wants less

Two parts can be left out of the program entirely. Leave out both, or name the one to keep:

```powershell
cargo build --release --no-default-features
cargo build --release --no-default-features --features friends
```

- `friends`: the permanent id and the friends list
- `remote-servers`: servers on other computers

These builds have no window. Add it with `--features window`.

## Not solved

- **Every member of a squad has the same rights,** also to let others in and take others out. There is no leader.
- **Traffic between friends has no forward secrecy.** Somebody who records it and later steals a permanent id can read the
  handle in it, and on IFF everything. A new id does not help for old recordings.
- **All stations is as public as the shard's ID,** see above.
- **IFF has room for 100 people per server.** The server cannot tell friends from strangers, so all are in one room.
- **A dishonest server** can hide for some minutes that somebody was taken out, and can hide wrong tries at the code from the
  squad. With the help of all others in a full squad, that makes about 1 in 6,800 instead of 1 in 210,000.
- `api.json` holds the password of the local API. If you move it out of your own folder with `--home`, other users of the
  computer may be able to read it.
- The alerts for missiles, fire and damage were checked against recordings without a fight only.
- If you use two nets on one server, it can tell from the address and the times that both are you.
- The server sees *when* something changes. Many messages in a short time look like a fight.
- The server sees internet addresses, times, and who is in a squad together. It could also hold back messages,
  and close the short code by trying wrong ones.
- Nobody outside has reviewed the encryption. OpenMLS had an outside audit, the `spake2` library
  did not. The combination is ours.
- The consent text names no contact for support and privacy yet, which the SDK's licence asks for.
- Not tested: between clients on two computers, the clients on Linux, sharing from the real game, and through its long
  loading screens.

## Tests

`cargo test` runs the unit tests, the attacks on the server in `tests/attacks.rs`, and the real client against the real
server in `tests/clients.rs`. `src/http2.rs`, `src/hpack.rs` and part of
`src/game.rs` come from The Star Parable (MIT, `../LICENSE-star-parable`).

`src/telemetry.json`, the empty frame of the local API, comes from the SDK with `tools/shape.py`, and `src/fields.json`, the
names in the advanced monitor, with `tools/fields.py`. The icon is drawn by `tools/icon.py`.

The window's sounds were made with ElevenLabs sound effects and mixed with synthesized tones. Its font is Oxanium
(SIL Open Font License, `src/window/oxanium-licence.txt`).

All these licences and those of the libraries are built into the programs: `versesquawk-terminal licences` shows them.
`tools/licences.py` collects them in `src/licences.txt`.
