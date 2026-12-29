# VerseSquawk Board

A second window for VerseSquawk that shows everybody you receive, from one person to a hundred. It is a small program of its own, made to be shipped next to VerseSquawk, and also an example of what others can build with VerseSquawk's local API.

It only reads. It opens no port, sends nothing to the internet, saves nothing but [the passphrase](#the-passphrase), and changes nothing in VerseSquawk or the game. The one exception are the [buttons for your nets](#buttons-for-your-nets), which are not there until you turn them on in VerseSquawk.

## Start

Build it once (needs Rust 1.94 or newer), in this folder:

```powershell
cargo build --release
```

It is also in every release of VerseSquawk, and `build.ps1` in the folder above builds it with the others. Then start it. The order does not matter, it finds VerseSquawk by itself:

```powershell
.\target\release\versesquawk-board.exe
```

The first time, it asks for [the passphrase](#the-passphrase).

Without VerseSquawk, with made-up contacts. The window says "Simulated" all the time:

```powershell
.\target\release\versesquawk-board.exe --demo 100
```

| Option | Meaning |
|---|---|
| `--demo [1 to 200]` | Shows made-up contacts, 100 if you give no number |
| `--home FOLDER` | VerseSquawk's folder, if you started VerseSquawk with `--home` too |

You see others only while you transmit yourself. That is VerseSquawk's rule, not one of this window.

## The passphrase

VerseSquawk lets a program in only with its own passphrase. Make it in VerseSquawk, under *Settings > For developers*, and paste it here. It is shown there only once. If you make a new one, this window asks again.

The Board saves it in the folder `VerseSquawk Board`, next to VerseSquawk's own, and Windows encrypts it for your Windows account. A program that runs under your account can still read it. *Forget passphrase*, in the view **Everything**, deletes it.

## What it shows

- **Tiles** get smaller as the group grows, so that 100 people fit in the window at its normal size. **List** has one line for each person.
- **Everything** has every value of everybody, see below.
- The three bars are health, hull and shields (the average of all sides).
- A filled tile is under attack. A bright frame means downed or dead. A dashed one means that the signal is lost, with the time since the last message.
- The numbers at the top are filters. You can also search for names, ships and places, and arrange by name, location, ship, or worst first.
- Click a person for everything they send: shields by side, fuel, stock, warnings, destination, and the raw values under the same names as in the game's telemetry.
- The window has the colours of your ship, and the opened contact those of theirs.

"Says they are" is what the other player's program claims. Nobody checks it.

## Everything

This view shows every value that the API has of the others, one strip for each callsign, in up to four groups: **Squad + friend**, **Squad**, **Friend** and **All stations**.

- A value that has just changed lights up for a moment. **Just in** at the bottom lists the changes, the newest first. It stands still while the pointer is on it.
- A dash means that this was not sent. Friends outside your squad send less than your squad, and strangers send hardly anything.
- A value that this window does not know is written out under its own name. So nothing is left out, also after an update of VerseSquawk.
- What a friend shows you beyond the standard, with *What friends may see*, is not in the API. You see it in VerseSquawk's own window only.
- Put the pointer on a value to see where a program of your own finds it: the call, such as `GET /v1/contacts`, and the path, such as `contacts[].condition.craft.hull`. Where the game's own telemetry has a place for it, that one in `/v1/telemetry` is there too.

## Buttons for your nets

With buttons, you can connect, transmit, cut and disconnect from here, in the view **Everything**. They are not there by default.

1. In VerseSquawk, open *Settings > For developers > Control from other programs* and turn it on. It uses the same passphrase.
2. To connect and transmit, allow it in VerseSquawk next to the terms of that net, after each start of VerseSquawk. To cut and disconnect always works.

*Cut* works at once. For the others, hold the button until it is full. If you cut in VerseSquawk itself, you have to allow it there again.

## How it uses the API

[src/api.rs](src/api.rs) is all of it: read the address from `api.json` in VerseSquawk's folder, then ask `/v1/contacts` once a second with the passphrase. It sends the passphrase only while that file is there, and only to this computer. It asks for `/v1/telemetry` only while a contact is open. The page gives the passphrase to the program and never gets it back. [src/key.rs](src/key.rs) keeps it. [src/control.rs](src/control.rs) is all of the buttons, and an example for a program that switches the nets. The page may load nothing from the network, and shows names of other players as plain text only.

The Oxanium font is under the SIL Open Font License, see [oxanium-licence.txt](../src/window/oxanium-licence.txt). An unofficial fan project, not affiliated with Cloud Imperium Games.
