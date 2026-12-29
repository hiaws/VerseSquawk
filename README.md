![VerseSquawk. Your squad can read you. The server can't. Three spacecraft linked by green signal lines in front of a gas giant.](docs/images/header.png)

# VerseSquawk

VerseSquawk reads Star Citizen's own telemetry and shows your squad live what you fly, how you are doing and, if you want, where you are. What you send to your squad and your friends is end-to-end encrypted: the server in between passes your messages on, but cannot read them. All stations is a public call to everybody on your shard.

> [!IMPORTANT]
> **This is a prototype.** What has not been tested yet is listed [below](#not-tested-yet).
>
> This project is unofficial and independent. It is neither endorsed nor supported by Roberts Space Industries or Cloud Imperium Games.

![The VerseSquawk window while transmitting: two squad members with ship, condition and location, the squad code, the log, and the monitor with the ship's instruments as the squad gets them.](docs/images/window.png)

*The window on air, with invented players.*

## What it does

- **See your squad.** Ship, status, health, hull, shields, fuel and alerts, and the location if they share it.
- **Join with a short code.** Read out something like `K7M2Q-83TF`, and your squad is in. They need the server's code too, but only once.
- **Find your friends.** Friends see each other on any server they share, without a squad code. For each one you decide what they get, from only your handle to everything the game says about you.
- **Know what you send.** The monitor shows your ship's instruments as your squad, friends or strangers get them, and who gets them now. Its advanced view shows everything the game says about you, and marks what goes to whom. The log has every message.
- **Pick up where you left off.** At the next start, one hold brings back the nets you were last on air with.
- **See everybody at once.** The [Board](board/README.md) is a second window for big groups, and an example of what the API can do.
- **Build on it.** A read-only API on your own computer offers your contacts in the shape of the game's telemetry. A demo mode fills it with as many made-up players as you like, so you can test an overlay alone, or see them in the Board. A mirror passes on your own telemetry unchanged, so tools made for the game work with it as they are.
- **Switch it from elsewhere.** If you allow it, other programs on your computer, such as one for a Stream Deck, can connect, transmit and cut. You allow it anew after each start.
- **Stay up to date.** Client and server tell you about a new version, and install it when you say so.

From the game it reads only the telemetry, the passphrase for it from the game's settings, and the shard from the game's log. It never presses anything in the game by itself. Only if you switch it on in the mirror, other programs on your computer can.

## The nets

| Net | Who can read you | Always sent | You choose |
|---|---|---|---|
| **All stations**, the call to everybody who listens | Strangers: everyone with VerseSquawk on your shard and server, up to 100 people | That somebody is there | Callsign, location |
| **IFF**, identification friend or foe | Only friends who added each other | In-game handle | Callsign, ship, location. For each friend also anything else |
| **Tacnet**, a squad's own radio net | Everyone who came in with the squad code, up to 32 people | Callsign, ship, status, condition. Your in-game handle, sealed for friends | Location, handle for everyone |

You can be on all nets at once. Each has its own agreement and its own off switch.

For All stations, VerseSquawk looks up your shard in the game's log. In the menu you are on none, and the window says *Comm array disconnected* until you enter the game world. The shard's ID never leaves your computer. If you change the shard, the transmission ends.

## You stay in control

1. **Read the terms, then hold the switch of the net to agree.** This connects you, also without the game running. The squad sees that somebody is there, but not who.
2. **Hold the big button to transmit.** If you let go early, nothing is sent.
3. **Press it once to stop.** To transmit again, you have to hold again.
4. **Hold the switch for a second to disconnect.**

Nothing is sent before you have held a button for it, and you have to agree again after every disconnect. Two things save you a hold, and the terms name both:

- **The game is back within 2 minutes,** for example after a crash. The transmission goes on by itself, with a sound. On All stations only on the same shard.
- **The last state at the next start.** The window lists what each net would send and to whom. You can leave nets out. One full hold connects them and puts them on air. It asks once: if you say no, it forgets them.

## Security

Each message is sealed in layers. Every stop on the way can open only the layer that is meant for it. Anyone can run a server, with or without a CDN in front, so neither of them gets the keys to read you.

![Diagram: a message is sealed with HTTPS, the server's own TLS, the squad key and the friends' key. An optional CDN or proxy opens only HTTPS, the server only its own TLS. Squad members open the squad key and read callsign, ship, status and condition. Only friends open the last layer with the in-game handle.](docs/images/security.png)

| Layer | Protects against | Built with |
|---|---|---|
| **HTTPS** | Others on your network. Used if the server's address starts with `https` | TLS |
| **Server's own TLS** | A CDN or proxy in front, or anyone who poses as the server | TLS 1.3 with a pinned, self-signed certificate |
| **Squad key** | The server, and people who are not in the squad | MLS (RFC 9420) through OpenMLS |
| **Listeners' keys**, on All stations | Recordings, and everybody who is not tuned in. Not strangers on your shard: see below | A new key for each listener and transmission (X25519), in a room worked out from the shard's ID (Argon2id) |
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

It sees internet addresses, times, temporary IDs, and who is in a squad together. Because messages go out when something changes, many in a short time look like a fight. It could also hold messages back. As built, it keeps squads in memory only and writes no log. So that a squad outlives a restart, its members keep a note signed by the server that says who is in it, and show it afterwards. The note has no key in it. Only its certificate, with the key to it, is on its disk, and the secret of a private server. Whoever runs a changed server could record what it sees, but still not read your messages.

A CDN or proxy sees internet addresses, times and amounts of data.

### Known weak points

**Nobody outside the project has reviewed the encryption.** OpenMLS had an outside audit, the `spake2` library did not, and the combination is our own. Our own audit of version 0.4 found 17 weak points. Version 0.5 fixes most of them. What remains:

- **All stations is public.** Whoever learns the ID of a shard can listen, without being on it. Everybody on a shard can find out its ID. You see how many listen, and nobody can open later what was said before they came.
- A dishonest server that knows the shard's ID could put its own keys in the place of the listeners' on All stations, and read along unseen.
- **Anybody can take any callsign.** VerseSquawk marks copies of your friends' and your squad's callsigns, but only friends are really recognised.
- **Every member of a squad can let others in,** and pass the code on. Only who has been in it the longest can take others out. The server says who that is, so a dishonest one could name somebody else, or shut members out by itself. It still cannot read anything or let anybody in.
- A dishonest server can hide that somebody has left, or not take them out. They can then go on reading. The clients notice after about 8 minutes and say so.
- A member with a changed program can throw another one out of the squad by a broken key change. They can come back with the code.
- A dishonest server together with members of the squad has better chances to guess the four secret characters: about 1 in 6,800, instead of 1 in 210,000.
- Whoever steals your permanent ID can open recordings of what you sent to friends.

## Build and try it

You need Windows and [Rust](https://rustup.rs). To transmit, you also need Star Citizen with telemetry switched on in its settings.

```powershell
powershell -ExecutionPolicy Bypass -File build.ps1
```

That puts the client into `dist\VerseSquawk`, and the server beside it. Start a server on your own computer. It shows a *server code*:

```powershell
dist\versesquawk-server.exe
```

Start the app and paste the server code. On the Tacnet page you then type a squad code to join, or leave it empty to start a new squad:

```powershell
dist\VerseSquawk\versesquawk.exe
```

For a second test client on the same computer, give it a folder and a port of its own:

```powershell
dist\VerseSquawk\versesquawk.exe --home second-client --api-port 8481
```

For a server that others can reach, or only those whom you give its code (`--private`), and for the terminal client and the API, see the [manual](docs/MANUAL.md). A CDN or proxy in front of the server is optional and has to support WebSocket. The server can tell visitors apart behind Cloudflare only. Behind any other, they all count as one address and share its limit of 40 connections.

## Updates

The client asks GitHub every 15 minutes whether there is a newer version, and the server every 6 hours. GitHub sees your internet address then, and nothing else about you. You can switch it off: in the client's settings, for the server with `--no-update-check`.

Nothing is installed by itself, and nothing without the signature of the project's own security key. So the GitHub account alone is not enough to send you a program. In the client you click *Update now*, and it takes the whole `.zip`. The server has versions and releases of its own, because it changes less often. In the [list of releases](https://github.com/hiaws/VerseSquawk/releases) they are called *VerseSquawk server*. A running server says when there is a newer one. To install it, run this and then start the server again:

```powershell
versesquawk-server.exe update
```

The client 0.5.0 cannot do that step, because it came in single files then. Download the newest `.zip` once by hand. A server from before 0.6.0 finds only 0.6.0 this way. If there is a newer client by then, download the server once by hand.

Client and server need not have the same version, but they have to speak the same protocol. If they do not, the client says so. The version before stays in the folder `old-version`.

## Not tested yet

Clients on two separate computers, the clients on Linux, and sharing from the running game. The server was tested on Linux behind Cloudflare, with two clients on one computer and recorded telemetry.

## Licence and credits

VerseSquawk is under the [MIT licence](LICENSE). All licences, also those of the libraries, are inside the programs: `versesquawk-terminal licences` or `versesquawk-server licences` shows them, and they are in [src/licences.txt](src/licences.txt). These parts come from others and keep their own terms:

- `src/http2.rs`, `src/hpack.rs` and part of `src/game.rs`, and the idea of the updates, come from The Star Parable (MIT, see `LICENSE-star-parable`).
- `src/telemetry.json` and `src/fields.json` are derived from the Star Citizen SDK and fall under its Developer Terms and Licence.
- The font is [Oxanium](https://github.com/sevmeyer/oxanium) (SIL Open Font License, see `src/window/oxanium-licence.txt`).
- The sounds were made with ElevenLabs and synthesized tones, the header picture with Nano Banana.

Star Citizen is a trademark of Cloud Imperium Games.
