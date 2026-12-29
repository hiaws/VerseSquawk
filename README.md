![VerseSquawk. Your squad can read you. The server can't. Three spacecraft linked by green signal lines in front of a gas giant.](docs/images/header.png)

# VerseSquawk

VerseSquawk reads Star Citizen's own telemetry and shows your squad live what you fly, how you are doing and, if you want, where you are. Everything is end-to-end encrypted: the server in between passes your messages on, but cannot read them.

> [!IMPORTANT]
> **This is a prototype.** What has not been tested yet is listed [below](#not-tested-yet).
>
> This project is unofficial and independent. It is neither endorsed nor supported by Roberts Space Industries or Cloud Imperium Games.

![The VerseSquawk window while transmitting: two squad members with ship, condition and location, the squad code, and a live log of what is sent.](docs/images/window.png)

*The window on air, with invented players.*

## What it does

- **See your squad.** Ship, status, health, hull, shields, fuel and alerts, and the location if they share it.
- **Join with a short code.** Read out something like `K7M2Q-83TF`, and your squad is in. They need the server's code too, but only once.
- **Find your friends.** Friends see each other on any server they share, without a squad code.
- **Know what you send.** The window shows every value before you agree, and logs every message while you are on air.
- **See everybody at once.** The [Board](board/README.md) is a second window for big groups, and an example of what the API can do.
- **Build on it.** A read-only API on your own computer offers your contacts in the shape of the game's telemetry. A demo mode fills it with made-up players, so you can test an overlay alone. A mirror passes on your own telemetry unchanged, so tools made for the game work with it as they are.
- **Stay up to date.** Client and server tell you about a new version, and install it when you say so.

From the game it reads only the telemetry, the passphrase for it from the game's settings, and the shard from the game's log. It never presses anything in the game by itself. Only if you switch it on in the mirror, other programs on your computer can.

## The nets

| Net | Who can read you | Always sent | You choose |
|---|---|---|---|
| **Tacnet**, a squad's own radio net | Everyone who came in with the squad code, up to 32 people | Callsign, ship, status, condition. Your in-game handle, sealed for friends | Location, handle for everyone |
| **IFF**, identification friend or foe | Only friends who added each other | In-game handle | Callsign, ship, location |
| **All stations**, the call to everybody who listens | Strangers: everyone with VerseSquawk on your shard and server, up to 100 people | That somebody is there | Callsign, location |

You can be on all nets at once. Each has its own agreement and its own off switch.

For All stations, VerseSquawk looks up your shard in the game's log. In the menu you are on none, and the window says *Comm array disconnected* until you enter the game world. The shard's ID never leaves your computer. If you change the shard, the transmission ends.

## You stay in control

1. **Read the terms, then hold the button to agree.** This connects you. The squad sees that somebody is there, but not who.
2. **Hold again to transmit.** If you let go early, nothing is sent.
3. **Press once to stop.** To transmit again, you have to hold again.
4. **Hold *Disconnect* for a second to leave.** It is right beside the big button.

Nothing starts by itself, and you have to agree again after every disconnect.

## Security

Each message is sealed in layers. Every stop on the way can open only the layer that is meant for it. Anyone can run a server, with or without a CDN in front, so neither of them gets the keys to read you.

![Diagram: a message is sealed with HTTPS, the server's own TLS, the squad key and the friends' key. An optional CDN or proxy opens only HTTPS, the server only its own TLS. Squad members open the squad key and read callsign, ship, status and condition. Only friends open the last layer with the in-game handle.](docs/images/security.png)

| Layer | Protects against | Built with |
|---|---|---|
| **HTTPS** | Others on your network. Used if the server's address starts with `https` | TLS |
| **Server's own TLS** | A CDN or proxy in front, or anyone who poses as the server | TLS 1.3 with a pinned, self-signed certificate |
| **Squad key** | The server, and people who are not in the squad | MLS (RFC 9420) through OpenMLS |
| **Shard key** | The server, as long as it does not know the shard's ID. Not strangers: see below | A key worked out from the shard's ID (Argon2id) |
| **Friends' key** | Squad members who are not your friends | X25519 and XChaCha20-Poly1305 |
| **Signature** | Squad members who pretend to be you | Ed25519, with a temporary key |

On IFF there is no squad key. Everything you share there is in the friends' layer.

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

It sees internet addresses, times, temporary IDs, and who is in a squad together. Because messages go out when something changes, many in a short time look like a fight. It could also hold messages back. As built, it keeps squads in memory only and writes no log. Only its certificate, with the key to it, is on its disk. Whoever runs a changed server could record what it sees, but still not read your messages.

A CDN or proxy sees internet addresses, times and amounts of data.

### Known weak points

**Nobody outside the project has reviewed the encryption.** OpenMLS had an outside audit, the `spake2` library did not, and the combination is our own. Our own audit of version 0.4 found 17 weak points. Version 0.5 fixes most of them. What remains:

- **All stations is public.** Whoever learns the ID of a shard can listen, without being on it. Everybody on a shard can find out its ID.
- **Every member of a squad has the same rights.** Each can let others in and take others out.
- A dishonest server can delay the moment when somebody who left stops reading along. The clients notice within minutes.
- A dishonest server together with members of the squad has better chances to guess the four secret characters: about 1 in 6,800, instead of 1 in 210,000.
- Whoever steals your permanent ID can open recordings of what you sent to friends.

## Build and try it

You need Windows, [Rust](https://rustup.rs) and Star Citizen with telemetry switched on in its settings.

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

For a server that others can reach, the terminal client and the API, see the [manual](docs/MANUAL.md). A CDN or proxy in front of the server is optional and has to support WebSocket. The server can tell visitors apart behind Cloudflare only. Behind any other, they all count as one address and share its limit of 40 connections.

## Updates

The client asks GitHub every 15 minutes whether there is a newer version, and the server every 6 hours. GitHub sees your internet address then, and nothing else about you. You can switch it off: in the client's settings, for the server with `--no-update-check`.

Nothing is installed by itself, and nothing without the signature of the project's own security key. So the GitHub account alone is not enough to send you a program. In the client you click *Update now*, and it takes the whole `.zip`. For the server you run:

```powershell
versesquawk-server.exe update
```

Version 0.5.0 cannot do that step, because the client came in single files then. Download the `.zip` of 0.5.2 once by hand.

Client and server have to speak the same protocol. If they do not, the client says so. The version before stays in the folder `old-version`.

## Not tested yet

Clients on two separate computers, the clients on Linux, and sharing from the running game. The server was tested on Linux behind Cloudflare, with two clients on one computer and recorded telemetry.

## Licence and credits

VerseSquawk is under the [MIT licence](LICENSE). These parts come from others and keep their own terms:

- `src/http2.rs`, `src/hpack.rs` and part of `src/game.rs`, and the idea of the updates, come from The Star Parable (MIT, see `LICENSE-star-parable`).
- `src/telemetry.json` is derived from the Star Citizen SDK and falls under its Developer Terms and Licence.
- The font is [Oxanium](https://github.com/sevmeyer/oxanium) (SIL Open Font License, see `src/window/oxanium-licence.txt`).
- The sounds were made with ElevenLabs and synthesized tones, the header picture with Nano Banana.

Star Citizen is a trademark of Cloud Imperium Games.
