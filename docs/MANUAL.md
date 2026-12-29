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
| **IFF** | Identification, friend or foe: how a military transponder tells friends from strangers | Only people who added you and whom you added. No invite | In-game handle | Callsign, ship, location. For each friend also anything else, see "What friends may see" |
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
- **Who hears you.** Your program works out a room from the shard's ID and the server's certificate (Argon2id, on purpose
  slowly). Only who has the same ID finds the same room. The ID opens no message.
- **Your messages are sealed for those who listen now.** Everybody on All stations has a key of their own, new for every
  transmission. You make a key for what you say and seal it for each listener. It changes with every message, and is
  replaced when somebody has left and every three minutes. So who comes later can open your last message and what follows,
  but nothing before. A recording opens nothing, even with the shard's ID.
- **Strangers can write what they want** into their callsign and location. *Mute* at a contact hides one of them until they
  start a new transmission, *Show again* brings all back. *Hide callsigns* shows everybody as *Stranger*, and is kept for the
  next start (in the terminal: `--hide-callsigns`). Your friends and your squad always stay visible. It happens only on your
  computer: nobody is told, and who is muted can still read what you say.
- **You see how many listen.** Who gets your key has to say that they are there. The window counts those who say nothing
  more as *silent*.
- **The server never gets the ID,** and neither the window nor the API shows it. Whoever learns it can listen like everybody
  on the shard, also the server's owner, but only from then on and as one of the listeners that you see.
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
- **Taking somebody out.** Only who leads can: whoever has been in the squad the longest, at first the one who started it. A
  contact who leads is marked *Lead*. Use the × at a contact, or *Take out* for those who are silent. The others read who did
  it. Whoever is out needs the new code.
- **When the one who leads goes,** the role passes to the next, and they are told. It passes on at once when they disconnect,
  and after 5 minutes when they have lost the connection.
- **Lost signal.** A contact turns grey as soon as the server says that the connection is gone, or after 35 seconds
  without a word. After 5 minutes it is gone. Cutting the transmission removes it at once. With nothing new to say, a
  program is silent for 15 seconds, so up to that is normal: see [MESSAGES.md](MESSAGES.md).
- **Lost connection.** Your place is kept for 5 minutes (`--seat SECONDS` at the server), and your program comes back by
  itself. Disconnecting gives the place up at once.
- **Another choice** of what you share needs a new agreement, but you keep your place meanwhile.
- **The end.** A squad with nobody in it is deleted.
- **If the server is restarted,** your squad goes on by itself, with the same code, and the log says so. The server has
  forgotten it, but every member's program has a note from the server that says who is in it, and shows it. That works within
  15 minutes after the start. In the first minute, nobody new can join. Somebody who was taken out has only an old note, and is
  out again as soon as one of you is back. There is no key in the note: your programs go on with the one they have. New notes
  come only when more than half of you are back. If the server is restarted again before that, a squad can be lost.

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

Once both of you have added each other while on air, you see each other as friends within a second or two.

### What friends may see

By default, all friends get the same on IFF: your handle, and callsign, ship and location if you switched them on. For each
friend you can choose differently. On the page of IFF, press *What friends may see*, or *Values* at a friend.

- There are 158 values in eight groups: everything the game says about you. Open a group and switch each one, or use *None*
  and *All*. The handle always goes along.
- **More needs your agreement:** hold *Hold to agree* until it is full. Until then nothing of it is sent. **Less counts at
  once,** also while you are on air.
- Point at a value to see what it says now: yours first, and below it your friend's, if they give it to you.
- *Match* sets your side to what your friend gives you. *Back to standard* gives them again what all friends get.
- Friends with a choice of their own are marked *Custom*. For them, the ship and location switches of IFF do not count, only
  what you chose here. The callsign switch still does.
- **Money, CrimeStat and contracts can be given too.** They are off until you switch them on, and the terms name them for
  each friend who gets them. Think of the shard and the location as well: they say where to find you.
- It works on IFF only. On the Tacnet, a friend gets what the squad gets, and your handle.
- Your friend sees the values on this page. They are not in the API, and nobody else gets them.
- One friend at a time gets a message, every 2 seconds. So with five friends of their own choice, each one gets new values
  about every 10 seconds, and those who are not heard more rarely. Who has just come is first.
- Your permission for other programs on IFF ends when you change what a friend gets. Allow them again next to the terms.
- The choice is kept with your friends, encrypted for your Windows user, and is in their backup. In the terminal,
  `versesquawk-terminal friends` shows how many values somebody gets. To change it, use the window.

## Names

- **Every script is welcome,** and simple emoji. A name needs at least one letter or number.
- **What is taken out:** signs that nobody can see, more marks on a letter than any language needs, emoji that are put together
  from several, and signs that are as long as a sentence.
- **Not for callsigns:** *You*, *Friend* and *Server*, or what looks like them, because the window says these itself.
- **Two of the same name:** the second one shows as *Ada 2*. Your friends keep the name that you gave them.

## Copied callsigns

Anybody can take any callsign. If a contact has the same one as your friend, somebody in your squad, another contact or you,
or one that looks almost the same (`Rook` and `R00k`), a note at the contact says so. Only your own program compares, nothing
is sent for it, and nobody is blocked. A friend is still marked as a friend, and somebody who copies the name is not.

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

**A private server** lets in only who has its code:

```powershell
dist\versesquawk-server.exe --private --address https://squawk.example.org
```

- The code then has a secret in it, and so has every invite. Without it, a client is turned away before it can do anything.
  Without `--private`, the address and the certificate are enough, and those are no secret.
- To shut somebody out, stop the server, run `versesquawk-server new-code` and start it again. Everybody who is to stay needs
  the new code. They paste it on the first page, and keep their friends and settings.
- Everybody who has the code can pass it on. The server cannot tell who did.
- The secret is in the file `pass` in the server's folder, beside the certificate. Keep both when you move the server.

**Limits:** 1,024 connections, 40 of them for each address, and 4 squads for each address, 256 squads, 100 people on IFF and
100 on each shard, of whom at most 4 from one address. 256 shards, and at most 8 where nobody is from another address. Too
many knocks at a squad or too much data are refused as well.

**When it gets crowded:**

- 256 more connections are kept free for squad members who have lost theirs. They get back in even if the server is full.
- If all places are taken, a connection makes way that is on no net: connected, but not transmitting on IFF or All stations.
  Its program tries again by itself, after 16 seconds and then every 32, or at once if you transmit, and is back when there is room. It sends
  nothing about the player by that.
- An address can open 40 connections at once, and then one each second. So a household gets back in after a restart, but
  nobody can open them again and again.

**Updates:** The server has versions and releases of its own, and not every new client needs a new server. It asks GitHub at
the start and every six hours, and says when there is a newer one, but never installs it itself. `versesquawk-server update`
does that. It takes only versions that are signed with the project's own security key as a server. The new one runs from the
next start on. Squads go on after it. If client and server do not fit together, the client says so. Servers before 0.7.0 look
for updates among the clients' releases, where 0.7.0 is the last server.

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
- **The monitor** stands beside the console and shows what others get of you: *Squad* (Tacnet), *Friends* (IFF) or *Strangers*
  (All stations). It follows the net in front, and you can look at the others too. Green goes out now. Without green nobody
  gets it, and you see what would go out. The ring has the four sides of your shields: front is up, back is down. *Not sent*
  is what you do not share there. If you chose for a friend what they see, a button says how much that is and leads there.
- **A message goes out** when something changes, and every 15 seconds otherwise. The monitor counts down to the next one.
- ***Advanced*** turns the window into a wall with all instruments. Each says who gets it: a filled label gets it now, an
  outlined one would when you transmit there, a dashed one is sealed for your friends. A dark instrument stays on your computer.
  Money, CrimeStat and contract are covered. The nets and the big button are at the bottom. *Simple* leads back.
- ***All values*** on that wall lists everything that the game says about you, by name and value, and who gets it. Your money
  is in that list, so close it when you stream. These values are only read while the wall is open, and for friends to whom you
  give more than the standard.
- ***Hide*** in the monitor takes it away, and *Monitor* above the log brings it back. The window remembers that.
- **The log** has every message as it is sent. It is only in the window's memory, at most 200 lines, and gone when you
  close it. The other *Hide* closes the terms and the log.
- **IFF** has your friends on its page. Add one by code there, or take one off the list with *Remove*. *Values*
  opens the page on which you choose what this friend gets.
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
- **It runs once.** If you start VerseSquawk again, the window that is already open comes to the front. Only a start with
  another folder for its settings (`--home`) opens a second one. Builds for development are not limited.
- **The scope shows who is there, not where.** No directions are sent. Nearer to the middle means heard more recently.
- **Dock** makes the window a strip, **Wide** puts the contacts and the log beside the controls, the needle keeps it above the game.

The window uses Windows' WebView2. Its page is part of the program: it opens no port, may load nothing from the network,
and gets VerseSquawk's own passphrase only when you make a new one, to show it once. The program decides what is sent, with the same code as the terminal client.

## What it promises

| Promise | How |
|---|---|
| The server cannot read anything | The squad's key is made among its members with MLS, and the server never has it. It also never gets the secret half of the code. On IFF, what you share is sealed with a key that only your friends can work out. |
| Your squad cannot read what is for friends | That part is sealed again, with a key that only your friends can work out. |
| Who comes later cannot read what was before, and who is out cannot read on | The key changes every time (MLS). |
| Nobody sits between you and a new friend | Both compare a six-digit number that any swapped key changes. |
| The shard's ID opens nothing on All stations | Every listener has a key pair of their own for each transmission (X25519). What is said is sealed for those who listen now. |
| Members cannot pretend to be each other | Every message is signed with the sender's temporary key (Ed25519). |
| Nobody can say that they are you on another net | Both temporary ids sign that they belong together. Without that, they stay two contacts. |
| Old messages cannot be played again | Each has a number and a time. The clocks may differ by 2 minutes. |
| The size gives nothing away | Every state has the same length, whatever is in it. So has what goes to a friend with a choice of their own. |
| A friend gets only what you chose for them | Who has a choice of their own gets a message that only they can open, and cannot open the one for the other friends. If you take something away, it is in no message from then on. |
| Only the server that you trust | Each has its own certificate. You are asked once. With another one, the client stops before it says anything. |
| The passphrase goes to the game only | Before it is sent, the program checks that it is StarCitizen.exe in the game's folder that listens there. Not if you type the passphrase or the port yourself. |
| Strangers cannot follow you | The temporary id is new for every connection on the Tacnet, and for every transmission on IFF and All stations. The permanent id goes only to people whom you add as friends, sealed for them. |
| Friends recognise you | Both must have added each other. Everybody else sees random bytes. |
| You notice silent readers | The window and the page count who is connected to the squad without saying who they are, as far as the server is honest. |
| You decide every time | No autostart. You agree to the terms once per connection, and every transmission needs its own full hold. The terminal needs a keyboard. There are three exceptions, and you agree to each: telemetry that is back within 2 minutes, one hold at the start that restores what the window lists, and one hold that lets your other programs connect and transmit until VerseSquawk closes. |
| Nothing is stored about the squad | The server has no log and no files but its certificate and, if it is private, its secret. Squads are in its memory only. The client keeps your id, friends and what each of them gets, trusted servers and the choices of your last transmission, encrypted for your Windows user. No values from the game are among them. |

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
| Passphrase | `authorization: Bearer …` | the same as the game's, or VerseSquawk's own |
| `TelemetryStream` | every frame | the same frames, byte by byte |
| `ListTriggerableActions` | yes | passed on to the game |
| `TriggerGameAction` | yes | refused with `PERMISSION_DENIED`, unless you allow it |

- Switch it on in the window's settings, or run `versesquawk-terminal mirror`. It is off at every start.
- **It has everything in it,** also your money and CrimeStat, which VerseSquawk sends to nobody, unless you choose it for a friend. That is why it asks
  for a passphrase, and why it is open to this computer only.
- **[VerseSquawk's own passphrase](#versesquawks-own-passphrase)** works here too. When the game makes a new passphrase, ours
  stays the same: the streams end with `UNAVAILABLE`, and the next try works. A new one of ours ends the streams that came with
  the old one with `UNAUTHENTICATED`. Whoever has it can read all of your telemetry while the mirror is on.
- Any number of programs share one connection to the game. If the game ends, they get `UNAVAILABLE`, as from the game.
- Actions, such as the landing gear, are a switch of their own (`mirror --actions`). VerseSquawk presses nothing by itself.
- It needs no server and no net. Nothing leaves your computer.

## VerseSquawk's own passphrase

One passphrase for all of your programs on this computer. It opens the API, the control and the mirror. The game's own
passphrase opens the mirror only.

- Make it in the window, under *Settings > For developers*, or with `versesquawk-terminal passphrase` while the window is
  closed. The first click on something that needs one, such as the switch of the API, makes it as well.
- **It is shown once.** VerseSquawk keeps only its hash, encrypted for your Windows user. If you have lost it, make a new one.
- **A new one ends the old one at once**, everywhere: all programs that use it need the new one, and what they may do on your
  nets ends. Programs with the game's passphrase stay on the mirror. What runs in a terminal keeps the old one until you
  start it again.
- **Whoever has it** can read who is there, cut your nets while the control is on, and read all of your telemetry while the
  mirror is on, also your money. To connect and transmit, they still need your yes in the window.
- Without a passphrase, the API and the control stay closed. The nets do not need one.
- A backup of your friends does not contain it.

## The API on this computer

It is open while a net is connected or the demo is on, if there is [a passphrase](#versesquawks-own-passphrase). Then
`%LOCALAPPDATA%\VerseSquawk\api.json` holds the address as `url`, and no secret. Read only, and every request needs
`Authorization: Bearer <passphrase>`. Without a transmission there is nobody in it, not even you.

**Send the passphrase only while the file is there, and only to `127.0.0.1`.** At any other time, something else could listen
on that port. A `401` means that there is a new passphrase.

The address without a path is a simple page for your browser. It asks for the passphrase, and forgets it when you close or
reload it. If the browser offers to save it, decline.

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
    "transponder": { "name": "Bobby", "callsign": "Bob", "handle": "Bob_L", "me": false, "demo": false,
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
    "tacnet": { "server": "http://127.0.0.1:8470", "connected": true, "on_air": true, "silent": 0, "away": 0,
                "muted": 0, "lead": true },
    "iff": null,
    "stations": null
  },
  "me": { "id": "…", "name": "Ada", "callsign": "Ada", "nets": ["tacnet"], "group": true, "friend": false, "…": "as below" },
  "contacts": [
    { "id": "…", "name": "Bobby", "callsign": "Bob", "handle": "Bob_L", "ship": "…", "place": "…", "status": "flying",
      "condition": { "hp": 87, "role": "pilot", "craft": { "hull": 90, "shields": [100, 50], "mode": "SCM" } },
      "friend": true, "friend_name": "Bobby", "note": null, "group": true, "lead": false, "nets": ["tacnet"], "age_s": 1, "lost": false }
  ]
}
```

**Who is who**

| Field | What it says |
|---|---|
| `name` | What to show. No two contacts have the same. Your name for a friend, or else the callsign, with a number if it is taken |
| `lead` | They have been in the squad the longest, and can take others out. At `nets.tacnet`: whether that is you |
| `friend` | You added each other. `friend_name` is the name you gave them, and the only one here that nobody can fake |
| `note` | Their callsign is the same as somebody else's or looks like it, such as *Same callsign as your friend Rook*. Else `null`. It is a text to show, and may change |
| `group` | They are in your squad |
| `nets` | On which nets they are heard now, or were heard last if `lost` is true |

- **Treat every text as text.** `name`, `callsign`, `handle`, `place` and all others come from other people's programs. We
  take out signs that cannot be seen, but `<`, `&` and quotes are allowed. In a web page, use `textContent` and never
  `innerHTML`. An overlay that does otherwise lets a stranger on your shard run code in it.
- **Muted strangers are not in the API.** `nets.stations.muted` says how many there are. If callsigns are hidden, a stranger's
  `callsign` is empty and `name` is *Stranger*, *Stranger 2* and so on.
- `friend` and `group` do not depend on each other, or on a net: both, one or none can be true. A program that asks these
  two goes on working when another net comes. Strangers on All stations have both `false`.
- **One person, one entry.** If somebody is known on several nets, the values are put together. The id is then the one of
  the Tacnet, or else of IFF.
- Temporary ids change. To know a friend again, use `friend_name`. Strangers cannot be known again, on purpose.
- `lost` is true when the connection is gone or nothing was heard for 35 seconds, and `age_s` says for how long. Up to 15 is
  normal. `silent` are connected to the squad
  without transmitting, or listen on All stations and say nothing. `away` have lost the connection and still have their place.
- A net is `null` while it is off. `me` is `null` while you do not transmit on any.

## Control from other programs

For a Stream Deck and the like: other programs on this computer can switch the nets. It is off by default, and never presses
anything in the game. Not tested yet with the Stream Deck software itself.

1. *Settings > For developers > Control from other programs*: switch it on. If there is no
   [passphrase](#versesquawks-own-passphrase) yet, the window makes one and shows it once. Paste it into the settings of the
   other program.
2. At the end of the terms of a net, hold **Hold to allow other programs** with the mouse. That is for this net and these
   terms, until you close VerseSquawk. *Hold to restore* can do it for all nets that it lists.
3. From then on, the other program can connect and transmit there as often as you press its keys.

- **After every start you allow it again.** The switch, the port and the passphrase are kept, but never what other programs
  may do. It also ends with another choice of what you share, another callsign, server or certificate, a restored backup, a
  new passphrase, and when you switch the control off.
- **If you cut or disconnect in the window,** other programs are paused on that net until you click *Allow again*. A cut by
  them does not do that.
- **You hear it whenever another program puts you on air**, also with VerseSquawk's sound off. The log says what other
  programs did.
- **The player at the window comes first.** Their hold ends one from outside, and a cut from anywhere ends every hold.
- A corner on the button of a net shows that other programs may switch it. While you are on air and in the settings, there
  is a *Cut* button at the top.
- Only one VerseSquawk at a time has the control. A second one says so.
- The [Board](../board/README.md) can be such a program. It asks for the passphrase once, and its view *Everything* has
  buttons for your nets while the control is on. It keeps the passphrase encrypted for your Windows user.

| They can | It needs |
|---|---|
| Read how each net is, cut, bring up the window, dock it, keep it above others | the passphrase |
| Disconnect | a hold of 1 second |
| Connect, transmit | your yes in the window, and a hold of 2.6 seconds for each |

They can do nothing else: no choices, callsign, server, squad codes, friends, updates or settings. A squad whose code you typed
has to be joined in the window. They cannot switch off the sound either.

**What it does not protect against:** a program that runs as you. That one can read the passphrase where the other program
keeps it. It protects you from websites, other users of the computer, and mistakes. The hold stops a slip, not a script that waits.

### For whoever writes such a program

`%LOCALAPPDATA%\VerseSquawk\control.json` holds `url`, and not the passphrase. It is there only while the control is open, so
**send the passphrase only while the file is there**. Every request needs `Authorization: Bearer <passphrase>`, and every `POST`
needs `Content-Type: application/json` and a body. It is the same passphrase as for the API.

```
GET  /v1/control                    how each net is
GET  /v1/control/events             the same as a stream (SSE), at once and at every change
POST /v1/control/cut                {"net":"tacnet"}, or {} for all
POST /v1/control/hold               {"net":"tacnet","do":"connect"}, or "transmit" or "disconnect"
POST /v1/control/hold/<id>/finish   {}
POST /v1/control/window             {"do":"show"}, {"do":"dock","on":true} or {"do":"pin","on":true}
```

- **The nets** are `tacnet`, `iff` and `stations`. To disconnect, there is also `all`. Each has:
  - `state`: `off`, `connecting`, `connected`, `on_air`, `paused` (the game is gone), `waiting` (restored, waits for the
    game) or `link_lost`.
  - `grant`: `none`, `given` or `paused`.
  - `heard_by`: how many can read you now, or `null` if you are not on air.
- **A hold has two requests.** Send `hold` when the key goes down. The answer has the hold's `hold`, `ready_ms` and `until_ms`. Send
  `finish` when the key goes up. It counts between those two times, only once. Whoever can send only one request per press
  needs two presses.
- **What is refused** answers with a word in `error` and a sentence in `text`: `not_granted`, `suspended`, `terms_changed`,
  `not_connected`, `already`, `too_early`, `too_late`, `called_off`, `busy`, `no_game`, `no_shard`, `too_many`, `unauthorized`,
  `forbidden`, `bad_request`, `not_found`.
- 10 requests per second and 4 streams at the same time. A cut is never limited.
- For a Stream Deck plugin: send from its Node part, because requests from a web page are refused. Keep the passphrase in the
  global settings. The settings of a single key are part of profiles that people pass on.

An example for PowerShell, which cuts everything:

```powershell
$url = (Get-Content "$env:LOCALAPPDATA\VerseSquawk\control.json" | ConvertFrom-Json).url
Invoke-RestMethod "$url/cut" -Method Post -ContentType 'application/json' -Body '{}' -Headers @{ Authorization = "Bearer $pass" }
```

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

- **Every member of a squad can let others in** and pass the code on. Only taking out is for the one who leads. That one
  cannot give the role away, except by leaving.
- **A member with a changed program** can throw another one out by a broken key change. They can come back with the code.
- **The server says who leads.** A dishonest one could name somebody else. It can shut members out anyway. It cannot let
  anybody in or read anything.
- **Traffic between friends has no forward secrecy.** Somebody who records it and later steals a permanent id can read the
  handle in it, and on IFF everything. A new id does not help for old recordings.
- **All stations stays a public call.** Every stranger on the shard can listen, and so can whoever runs the server if they
  find out the shard's ID. You see how many listen, but not who the silent ones are.
- **A dishonest server that knows the shard's ID** could also put its own keys in the place of the listeners', and read
  along without being counted as one more. No program can notice that by itself. A signed note from Cloud Imperium that a
  key belongs to a player on a shard would close most of this gap. The game offers no such thing today.
- **Enough computers can always crowd out a public server.** 25 addresses with 4 places each fill IFF, or one shard, and 13
  can take all rooms for shards. There are no accounts and no captchas, on purpose. A private server avoids it.
- **A copied callsign is only marked.** Nobody can check who somebody is, except for your friends.
- **IFF has room for 100 people per server.** The server cannot tell friends from strangers, so all are in one room.
- **A dishonest server** can hide that somebody has gone, or ignore that you take them out, so that they go on reading. Who
  shows no sign of life for about 8 minutes is named in the log. Then start a new squad. It can also hide wrong tries at the code from the
  squad. With the help of all others in a full squad, that makes about 1 in 6,800 instead of 1 in 210,000.
- If VerseSquawk crashes or is killed, `api.json` and `control.json` stay until its next start. A program that then sends the
  passphrase to that address could give it to whatever listens there now, such as a program of another user of this computer.
- One passphrase opens the API, the control and the mirror. A program that should only show contacts gets one that can do more.
- The alerts for missiles, fire and damage were checked against recordings without a fight only.
- If you use two nets on one server, it can tell from the address and the times that both are you.
- The server sees *when* something changes. Many messages in a short time look like a fight.
- The server can tell that you chose something of your own for some friend, because then a second kind of message goes out on
  IFF. It cannot tell for whom, for how many, or what.
- **What a friend got, they have.** You can stop giving, but not take back. A changed program could also save it.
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
names in the monitor's list of all values, with `tools/fields.py`. The icon is drawn by `tools/icon.py`.

The window's sounds were made with ElevenLabs sound effects and mixed with synthesized tones. Its font is Oxanium
(SIL Open Font License, `src/window/oxanium-licence.txt`).

All these licences and those of the libraries are built into the programs: `versesquawk-terminal licences` shows them.
`tools/licences.py` collects them in `src/licences.txt`.
