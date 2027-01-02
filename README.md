![Verseband. See your people, and let them see you. Three spacecraft linked by green signal lines in front of a gas giant.](docs/images/header.png)

# Verseband

Verseband reads Star Citizen's own telemetry and shows your friends and your squad live what you fly, how you are doing and where you are, as much of it as you choose. What you send to your squad and your friends is end-to-end encrypted: the server in between passes your messages on, but cannot read them. Strangers on the same server see your callsign, and more only if you want: that part is public.

*Verseband was called VerseSquawk until 0.7.0.*

> [!IMPORTANT]
> **This is a prototype.** What has not been tested yet is listed [below](#not-tested-yet).
>
> This project is unofficial and independent. It is neither endorsed nor supported by Roberts Space Industries or Cloud Imperium Games.

![The Verseband window while the uplink is on. At the top, what friends, the squad and everybody else get. Below it, who is there in three columns, and what has just happened. One squad member needs help and is marked red.](docs/images/window.png)

*The window on air, with invented players.*

![The page Operation. At the top, everybody in your own squad. Below it, who needs help in the whole wing, and a card for each other squad with where its people are.](docs/images/operation.png)

*A large squad on the page Operation.*

## What it does

- **Three groups, one window.** Friends, your squad and strangers on the same server. For each you choose what they get, in one table.
- **See who is there.** Ship, health, hull, shields, alerts and the place, as far as they share it. Who needs help is red and comes first. Who is on another shard is greyed and marked *Different shard*.
- **See how far they are.** For who shares the place, is on your shard and in your system: *31.9 Gm*, *69 Mm*, or *Near* below 1 Mm (1,000 km). It is the distance between the two places, so not exact. Your own program works it out, and apps get it too.
- **Join a squad with a short code.** Read out something like `K7M2Q-83TF`, and they are in. They need the server's code too, but only once.
- **Split up a large squad.** Up to 100 people with one code can go into squads of their own, Alpha to Juliett. Yours is open with everything, the others are one line each.
- **Run a whole operation.** The page *Operation* keeps your squad on top and shows who needs help, who has arrived at the rally point and who is on the way. The leader and the officers they choose set the rally point and put people into squads.
- **Agree on what a squad shares.** Whoever starts a squad can require ship, condition, place or status from everybody in it. You see that before you join, and it never changes later.
- **Find your friends.** Friends see each other on any server they share, without a squad code. For each one you can choose something else, up to everything the game says about you.
- **Know what you send.** Green means that somebody can see it now. *Read all* has the exact list.
- **Say what you are up to.** *Looking for group: Mining*, *Can help: Medical*. You choose from a list, and who sees it. Nobody can write texts with it.
- **Change it while it runs.** What you switch off stops at once. What you switch on waits for one click on *Refresh uplink*.
- **Pick up where you left off.** At the next start, one hold brings back what you last had on air.
- **Be on several servers.** Up to 5 at once, such as your org's and a friend's. Each gets a name from you and choices of its own. You are in one squad at a time.
- **See everybody at a glance.** *Panel*, beside the uplink, opens a [window for your second screen](examples/README.md): ships with hull and shields, who needs help, and a map. It also has a small overlay for the game.
- **Ask your AI.** "Who in my squad needs help?" An AI app on your computer, such as Claude, can see who is online through a built-in MCP server. It usually sends what it reads to its provider, so connecting one is up to you.
- **Build on it.** A read-only API, always open on your own computer, offers your contacts in the shape of the game's telemetry. *Settings > API guide* gets you started with examples to copy. A demo mode fills it with as many made-up players as you like, so you can test an overlay alone. A mirror at the same address passes on your own telemetry and the game's actions unchanged, so tools made for the game work with it as they are. With the game's passphrase they get only that, and nobody else's data. The panel is made with it, and you can [change its look](examples/README.md#make-it-yours) without programming tools.
- **Switch it from elsewhere.** If you allow it, apps on your computer, such as one for a Stream Deck, can stop your uplink and restart what you started yourself.
- **In English or German.** Two letters at the top switch the language.
- **Stay up to date.** The client tells you about a new version, and installs it when you say so. A server does it by itself, unless you switch that off.

From the game it reads only the telemetry, the passphrase for it from the game's settings, and the shard from the game's log, and there also whether your helmet is on, but only while you give that to a friend. It never presses anything in the game by itself. Apps on your computer can use the game's actions through the mirror, if you have switched these on in the game.

## Who gets what

| | Who they are | Always sent | You choose |
|---|---|---|---|
| **Friends** | Only people who added each other | Callsign, in-game name | Ship, condition, place, status, flight and weapons, money and record. For each friend also something else |
| **Squad** | Everyone who came in with the squad code, up to 100 people | Callsign, in-game name | Ship, condition, place, status |
| **Strangers** | Everyone with Verseband on the same server, on any shard, up to 100 people | Callsign | Place, status |

All of them also see whether you are on their shard, but not which one it is. Verseband looks it up in the game's log. The ID itself never leaves your computer, only a mark made from it. In the menu you are on no shard.

**A squad with a stranger:** click their name, then *Invite to squad*. They see your in-game name first, and you see theirs once they accept. If they have a squad already, they can invite you into it instead. Both of you hold a button for it, and the squad code goes over by itself.

Inside, these are three separate connections: IFF, Tacnet and All stations. The API, the terminal client and the rest of this page call them that.

## You stay in control

1. **Hold the big button to start the uplink.** By that you agree to all that says *Ready*. If you let go early, nothing is sent.
2. **Click it once to stop.** To start again, you have to hold again.
3. **Less counts at once, more needs a click.** Nobody gets more than you have agreed to.

**Friends stay connected without the game.** They see your callsign, your status and *Not in game*, until you stop the uplink.

Two things save you a hold, and *Read all* names both:

- **The game is back within 2 minutes,** for example after a crash. The squad and strangers see you again by themselves, with a sound.
- **Apps on your computer,** only if you have switched that on. They can restart what you started, until you stop it or close Verseband.

## Security

Each message is sealed in layers. Every stop on the way can open only the layer that is meant for it. Anyone can run a server, with or without a CDN in front, so neither of them gets the keys to read you.

![Diagram: a message is sealed with HTTPS, the server's own TLS, the squad key and the friends' key. An optional CDN or proxy opens only HTTPS, the server only its own TLS. Squad members open the squad key and read the callsign, the in-game name and, if chosen, ship, condition and place. Only friends open the last layer, by which they recognise each other.](docs/images/security.png)

| Layer | Protects against | Built with |
|---|---|---|
| **HTTPS** | Others on your network. Used if the server's address starts with `https` | TLS |
| **Server's own TLS** | A CDN or proxy in front, or anyone who poses as the server | TLS 1.3 with a pinned, self-signed certificate |
| **Squad key** | The server, and people who are not in the squad | MLS (RFC 9420) through OpenMLS |
| **Listeners' keys**, on All stations | Recordings, and everybody who is not tuned in. Not strangers on the server: see below | A new key for each listener and transmission (X25519) |
| **Friends' key** | Squad members who are not your friends | X25519 and XChaCha20-Poly1305 |
| **Signature** | Squad members who pretend to be you | Ed25519, with a temporary key |

On IFF there is no squad key. Everything you share there is in the friends' layer. What you choose for one friend is sealed for that friend alone.

### How somebody joins

The server never gets the last four characters of the code. Newcomer and member prove to each other that they know them, without showing them (SPAKE2). Each try allows only one guess.

```mermaid
sequenceDiagram
    participant N as Newcomer
    participant S as Server
    participant M as Squad member
    N->>S: I want to join K7M2Q
    N->>M: First half of the proof
    M->>N: Second half of the proof
    Note over N,M: With the same code, both now have the same key.<br/>The server cannot work it out
    N->>M: Proof that I know 83TF, and my public keys, sealed
    alt Code is right
        M->>N: The way into the squad, sealed
        M->>S: Key change for the others, sealed
    else Code is wrong
        M->>N: Refused, and the squad is told
        Note over M: After 5 wrong tries<br/>the code is closed
    end
```

Everything between newcomer and member goes through the server.

### What the server still knows

It sees internet addresses, times, the version of each client, temporary IDs, and who is in a squad together. Because messages go out when something changes, many in a short time look like a fight. It could also hold messages back. As built, it keeps squads in memory only and writes no log. So that a squad outlives a restart, its members keep a note signed by the server that says who is in it, and show it afterwards. The note has no key in it. Only its certificate, with the key to it, is on its disk, and the secret of a private server. Whoever runs a changed server could record what it sees, but still not read your messages.

A CDN or proxy sees internet addresses, times and amounts of data.

### Known weak points

**Nobody outside the project has reviewed the encryption.** OpenMLS had an outside audit, the `spake2` library did not, and the combination is our own. Our own audit of version 0.4 found 17 weak points. Version 0.5 fixes most of them. What remains:

- **All stations is public.** Everybody on the server can listen, on any shard, and so can the server's owner. You see how many listen, and nobody can open later what was said before they came.
- **Your shard can be guessed.** Whoever sees you and tries out all shard IDs, slowly on purpose, can find out which one you are on. A changed program can also claim to be on another one.
- A dishonest server could put its own keys in the place of the listeners' on All stations, and read along unseen.
- **Anybody can take any callsign.** Verseband marks copies of your friends' and your squad's callsigns, but only friends are really recognised.
- **In-game names can be spoofed,** also when a stranger asks you for a squad. A dishonest server can stand between the two of you and read both names. It can also take the squad code and join. So invite strangers only on servers whose owner you trust. With friends, a number that you both compare rules that out.
- **Every member of a squad can let others in,** and pass the code on. Only who leads it can take others out. The server says who that is, so a dishonest one could name somebody else, or shut members out by itself. It still cannot read anything or let anybody in.
- A dishonest server can hold messages back. If that begins while you are connected, the window says *Delayed*. If it does so from the first message on, news that are up to 2 minutes old look new.
- A dishonest server can hide that somebody has left, or not take them out. They can then go on reading. The clients notice after about 8 minutes and say so.
- A member with a changed program can throw another one out of the squad by a broken key change. They can come back with the code.
- A dishonest server together with members of the squad has better chances to guess the four secret characters: about 1 in 6,800, instead of 1 in 210,000.
- Whoever steals your permanent ID can open recordings of what you sent to friends.

## Build and try it

You need Windows and [Rust](https://rustup.rs). To transmit, you also need Star Citizen with telemetry switched on in its settings.

```powershell
powershell -ExecutionPolicy Bypass -File build.ps1
```

That puts the client into `dist\Verseband`, and the server beside it. Start a server on your own computer. It shows a *server code*:

```powershell
dist\verseband-server.exe
```

Start the app, paste the server code, and start a squad or type the code of one:

```powershell
dist\Verseband\verseband.exe
```

For a second test client on the same computer, give it a folder and a port of its own:

```powershell
dist\Verseband\verseband.exe --home second-client --api-port 8481
```

For a server that others can reach, or only those whom you give its code (`--private`), and for the terminal client and the API, see the [manual](docs/MANUAL.md). A CDN or proxy in front of the server is optional and has to support WebSocket. The server can tell visitors apart behind Cloudflare only. Behind any other, they all count as one address and share its limit of 40 connections.

## Updates

The client and the server ask GitHub every 15 minutes whether there is a newer version. GitHub sees your internet address then, and nothing else about you. You can switch it off: in the client's settings, for the server with `--no-update-check`.

Nothing is installed without a signature by one of the project's own keys, and GitHub has none of them. So the GitHub account alone is not enough to send you a program. In the client nothing is installed by itself: you click *Update now*, and it takes the whole `.zip`. **The server installs new versions by itself** and starts again with them. With `--no-auto-update` it only tells you. The server has versions and releases of its own, because it changes less often. In the [list of releases](https://github.com/hiaws/VerseSquawk/releases) they are called *Verseband server*. To install one by hand, as you have to with 0.7.0, run this and then start the server again:

```powershell
verseband-server.exe update
```

In 0.7.0 the program is still called `versesquawk-server.exe`. An updated one keeps its file name.

The client 0.5.0 cannot do that step, because it came in single files then. Download the newest `.zip` once by hand. If a server from before 0.7.0 finds nothing newer, download it once by hand, too.

Client and server need not have the same version. They tell each other theirs, and if one is too old for the other, the client says which one needs the update. The version before stays in the folder `old-version`.

## Not tested yet

What is new since 0.10.0 was tested with an imitation of the game, not yet in the running game. Sharing from the running game itself worked with 0.9.0. Nobody has tried the clients on Linux with the game, real Stream Deck software, or a server under heavy load.

## Licence and credits

Verseband is under the [MIT licence](LICENSE). All licences, also those of the libraries, are inside the programs: `verseband-terminal licences` or `verseband-server licences` shows them, and they are in [src/licences.txt](src/licences.txt). These parts come from others and keep their own terms:

- `src/http2.rs`, `src/hpack.rs` and part of `src/game.rs`, and the idea of the updates, come from The Star Parable (MIT, see `LICENSE-star-parable`).
- `src/telemetry.json` and `src/fields.json` are derived from the Star Citizen SDK and fall under its Developer Terms and Licence.
- `src/places.csv` has the names and positions of places in the game. They are derived from the game's files, which belong to Cloud Imperium.
- `examples/panel/page/ships` has drawings of the ships, made from the game's models. They are inside `verseband-panel.exe`, too. The shapes belong to Cloud Imperium and are not under the MIT licence.
- The font is [Oxanium](https://github.com/sevmeyer/oxanium) (SIL Open Font License, see `src/window/oxanium-licence.txt`).
- The sounds were made with ElevenLabs and synthesized tones, the header picture with Nano Banana.

Star Citizen is a trademark of Cloud Imperium Games.
