# For developers

`build.ps1` tests and builds everything into `dist`. `cargo test` alone runs the tests. The wire protocol is described in
[docs/MESSAGES.md](docs/MESSAGES.md), everything else in the [manual](docs/MANUAL.md).

The tests of the window are on their own, because they take longer and need Windows: they start the real programs and use the window as a player does.
Nearly all of it is on a desktop of its own, so you see nothing of it and can go on with your work.

    python -m pip install -r tests/window/requirements.txt
    python tests/window/run.py

`run.py --list` says what there is, and `run.py wing friends` runs only these. With `--pictures FOLDER` you can look at what they saw. If you change
the window, run those that have to do with it, and all of them before a release. Those in `older.py` run together with the released 0.9.0. Put its
`verseband.exe`, `verseband-terminal.exe` and `verseband-server.exe` into a folder, and add `--old FOLDER`. On GitHub they start only by hand:
*Actions > Window > Run workflow*.

Two tests, `blink` and `calls`, watch the taskbar. They come last, and for less than a minute their windows come in front of yours. `--unseen` leaves them out.

- If a change makes old and new programs misunderstand each other, raise the number in `ALPN` in `src/relay.rs`. Then the
  client can say that one of the two is too old.
- After a change of the libraries, run `python tools/licences.py`. The licences are built into the programs, and `build.ps1`
  fails if they are out of date.
- Nothing from a real session belongs in this repository: no recordings, no names of players, no shard ids.

The server is a package of its own in `server`, with its own version. Most of the server's code is in
`src/relay.rs`, because the tests of the client need it. So a change in `src` can need a release of both.

## Another language

English stands in the code of the window and is the key for all others. Each language is one file, such as `src/window/lang/de.js`: `WORDS` is what the window says,
`SAYS` is what the program says. How a text is marked in the code is at the top of `src/window/lang.js`.

1. Copy `de.js` to `lang/XX.js` with the two letters of the language, and translate what is on the right of each colon. `{0}` and `{1}` stand for names and numbers and may change places.
2. Add it to `LANGS` in `src/window/lang.js`, to `src/window/index.html`, and to `FILES` in `src/bin/verseband.rs`.
3. `python tests/window/words.py XX` says what is missing or left over. `python tests/window/run.py texts tongue` goes through the window in every language.

Use the words that people know from the game and from Windows in that language, and one word for one thing. For German: *du*, whole neutral sentences, buttons as
infinitives (*Anzeigen*, *Ausblenden*, *Erneut versuchen*), *Ein*/*Aus*, *gedrückt halten*, *Rufzeichen*, *Spielername*, *Standort*, and the game's own *kampfunfähig*, *Köder*,
*Bergbau*, *Bergung*, *Geschütz*, *Quantenflug*. What people agree to has to say exactly the same as in English.

If you change an English text, its key in every language changes, too. Until somebody has translated it again, it is shown in English, and the test `texts` fails.

## A release of the client

1. Set the new `version` in `Cargo.toml`, and run `cargo check`.
2. Add a section for the version at the top of `CHANGELOG.md`, written for players.
3. Run `build.ps1` and try `dist\Verseband`.
4. Commit, then push a tag with the same version, such as `v0.6.1`. The Release workflow builds everything and makes a
   draft release.
5. Read the draft on GitHub. Then sign and publish it, with your security key plugged in:
   `powershell -ExecutionPolicy Bypass -File tools\publish.ps1 0.6.1`. From then on, everybody is told about it.
   It stops if a file was not built by the Release workflow on GitHub's machines from the commit that you have under this tag.
   Then do not sign, and find out who changed the draft.
   Do not publish it on GitHub's page: without the signature, nobody can install it.

The server is in it as well if both have the same version, because servers up to 0.5.2 look there for theirs. All newer ones need
a release of the server, see below.

## A release of the server

The same steps, with these differences:

- The version is in `server/Cargo.toml`, and `cargo check --manifest-path server/Cargo.toml` puts it into the lock file.
- The section in `CHANGELOG.md` is called `## Server 0.6.1`, written for those who run one.
- `build.ps1 -What Server` builds only the server.
- The tag is `server-v0.6.1`.
- To sign and publish: `powershell -ExecutionPolicy Bypass -File tools\publish.ps1 0.6.1 -Server`. It never becomes GitHub's
  latest release, because the clients look there for theirs.

Only a public repository can offer updates: the programs ask GitHub without signing in.

Versions that people already have install the new one, so some things must never change:

- the tag `vX.Y.Z` for the client, and that GitHub's latest release is the newest client and never a server
- the tag `server-vX.Y.Z` for the server, and nothing else with a tag that begins with `server-v`
- the files `SHA256SUMS` and `SHA256SUMS.sig` in both, and that the signature has the namespace `versesquawk-release-X.Y.Z` or
  `versesquawk-server-release-X.Y.Z`
- the file `Verseband-windows.zip` with the client. All its files are in the folder `Verseband`, without folders in
  it, and among them are `verseband.exe`, `verseband-terminal.exe`, `verseband-panel.exe` and `MANUAL.md`. Every `.exe` answers
  `--version`, or the update is refused. A folder with `MANUAL.md`, or with the `THIRD-PARTY-LICENCES.txt` of 0.5.2, gets everything,
  others only what they have
- the file `verseband-terminal-linux-x86_64` in a release of the client
- the files `verseband-server.exe` and `verseband-server-linux-x86_64` in a release of the server
- the same files once more with `VerseSquawk` and `versesquawk` in all these names, also inside the `.zip`: 0.7.0 and older ask for these. `build.ps1` and
  `release.yml` make them. The name of the signature is the old one for everybody
- at least one of the keys in `release-keys.pub`, until everybody has a version with a newer one
- that each program answers `--version` with its name and version, and exits
- that the server, called with `--try` before its other options, says `ready` as its last word and exits, or fails. It changes nothing then

**Servers install a new version by themselves,** most of them within 15 minutes, and those before 0.10.2 within six hours. A server that no longer
understands the clients that people have would cut them off. So before a change of the protocol, publish the client first, and let the server understand both for a while.
`OLDEST` in `src/fit.rs` says what the oldest client and server are that still work with this version. Raise it only when they really do
not work any more. The name `versesquawk-about/1` and what a server answers there must never change.

## The keys for releases

*Update now* installs only what was signed with a key in `release-keys.pub`. GitHub has none of these keys, so nobody can
send out a program with the account alone. What you sign counts too, so `publish.ps1` checks where the files come from. The code itself is
what you have on your computer: look at it before you push the tag.

There are two keys: one for everyday use, and a spare one kept somewhere else. The first is in a FIDO2 security key and needs its PIN and a touch. **The spare
one is an ordinary key file until it is replaced:** whoever has a copy of it, and its passphrase if there is one, can sign.

A new key, in a FIDO2 security key:

    ssh-keygen -t ed25519-sk -O application=ssh:versesquawk -O verify-required -C release -f %USERPROFILE%\.ssh\versesquawk-release

The line in the `.pub` file goes into `release-keys.pub`. The other file is no secret, but the security key cannot sign without it. So keep a copy of both.

To replace the spare one, with a second security key:

1. Plug in only the second one, and set a PIN for it if it has none (*Windows Settings > Accounts > Sign-in options > Security key*).
2. Make the key as above, with `versesquawk-release-spare` as the name of the file. Copy both files to a USB stick that stays with the second security key.
3. Add the new line to `release-keys.pub` and leave the old ones.
4. Try it: put any file `a.txt` and a list `SHA256SUMS` of it into a new folder, and run `tools\publish.ps1 0.0.1 -Folder THAT -Key %USERPROFILE%\.ssh\versesquawk-release-spare`.
5. Only if that worked, take out the line of the old spare key. Release that version, signed with the everyday key.
6. Keep the old file until nearly everybody has that version. Until then their programs accept it, and it is the only way to reach them if the everyday key is lost. Then destroy
   all copies.

If a key is lost or stolen, take it out, and sign the next release
with the other one. Versions from before still accept the old key until they are updated.
