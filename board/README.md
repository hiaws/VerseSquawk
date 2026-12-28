# VerseSquawk Board

A second window for VerseSquawk that shows everybody you receive, from one person to a hundred. It is a small program of its own, made to be shipped next to VerseSquawk, and also an example of what others can build with VerseSquawk's local API.

It only reads. It opens no port, sends nothing to the internet, saves no settings, and changes nothing in VerseSquawk or the game.

## Start

Build it once (needs Rust 1.94 or newer), in this folder:

```powershell
cargo build --release
```

It is also in every release of VerseSquawk, and `build.ps1` in the folder above builds it with the others. Then start it. The order does not matter, it finds VerseSquawk by itself:

```powershell
.\target\release\versesquawk-board.exe
```

Without VerseSquawk, with made-up contacts. The window says "Simulated" all the time:

```powershell
.\target\release\versesquawk-board.exe --demo 100
```

| Option | Meaning |
|---|---|
| `--demo [1 to 200]` | Shows made-up contacts, 100 if you give no number |
| `--home FOLDER` | VerseSquawk's folder, if you started VerseSquawk with `--home` too |

You see others only while you transmit yourself. That is VerseSquawk's rule, not one of this window.

## What it shows

- **Tiles** get smaller as the group grows, so that 100 people fit in the window at its normal size. **List** has one line for each person.
- The three bars are health, hull and shields (the average of all sides).
- A filled tile is under attack. A bright frame means downed or dead. A dashed one means that the signal is lost, with the time since the last message.
- The numbers at the top are filters. You can also search for names, ships and places, and arrange by name, location, ship, or worst first.
- Click a person for everything they send: shields by side, fuel, stock, warnings, destination, and the raw values under the same names as in the game's telemetry.
- The window has the colours of your ship, and the opened contact those of theirs.

"Says they are" is what the other player's program claims. Nobody checks it.

## How it reads the API

[src/api.rs](src/api.rs) is all of it: read the address and password from `api.json` in VerseSquawk's folder, then ask `/v1/contacts` once a second. It asks for `/v1/telemetry` only while a contact is open. The password stays in the program and is not given to the page. The page may load nothing from the network, and shows names of other players as plain text only.

The Oxanium font is under the SIL Open Font License, see [oxanium-licence.txt](../src/window/oxanium-licence.txt). An unofficial fan project, not affiliated with Cloud Imperium Games.
