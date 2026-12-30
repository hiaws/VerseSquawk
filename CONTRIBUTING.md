# For developers

`build.ps1` tests and builds everything into `dist`. `cargo test` alone runs the tests. The wire protocol is described in
[docs/MESSAGES.md](docs/MESSAGES.md), everything else in the [manual](docs/MANUAL.md).

- If a change makes old and new programs misunderstand each other, raise the number in `ALPN` in `src/relay.rs`. Then the
  client can say that one of the two is too old.
- After a change of the libraries, run `python tools/licences.py`. The licences are built into the programs, and `build.ps1`
  fails if they are out of date.
- Nothing from a real session belongs in this repository: no recordings, no names of players, no shard ids.

The server is a package of its own in `server`, with its own version. Most of the server's code is in
`src/relay.rs`, because the tests of the client need it. So a change in `src` can need a release of both.

## A release of the client

1. Set the new `version` in `Cargo.toml`, and run `cargo check`.
2. Add a section for the version at the top of `CHANGELOG.md`, written for players.
3. Run `build.ps1` and try `dist\Verseband`.
4. Commit, then push a tag with the same version, such as `v0.6.1`. The Release workflow builds everything and makes a
   draft release.
5. Read the draft on GitHub. Then sign and publish it, with your security key plugged in:
   `powershell -ExecutionPolicy Bypass -File tools\publish.ps1 0.6.1`. From then on, everybody is told about it.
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
  it, and among them are `verseband.exe`, `verseband-terminal.exe` and `MANUAL.md`. A folder with the last one, or with the `THIRD-PARTY-LICENCES.txt` of 0.5.2, gets everything, others only
  what they have
- the file `verseband-terminal-linux-x86_64` in a release of the client
- the files `verseband-server.exe` and `verseband-server-linux-x86_64` in a release of the server
- the same files once more with `VerseSquawk` and `versesquawk` in all these names, also inside the `.zip`: 0.7.0 and older ask for these. `build.ps1` and
  `release.yml` make them. The name of the signature is the old one for everybody
- the file `Verseband-examples.zip` in a release of the client. The client of the same version gets it from there, so what is in it may change together with
  `src/apps.rs`
- at least one of the keys in `release-keys.pub`, until everybody has a version with a newer one
- that each program answers `--version` with its name and version, and exits
- that the server, called with `--try` before its other options, says `ready` as its last word and exits, or fails. It changes nothing then

**Servers install a new version by themselves,** most of them within six hours. A server that no longer understands the clients that people have would cut
them off. So before a change of the protocol, publish the client first, and let the server understand both for a while.
`OLDEST` in `src/fit.rs` says what the oldest client and server are that still work with this version. Raise it only when they really do
not work any more. The name `versesquawk-about/1` and what a server answers there must never change.

## The keys for releases

*Update now* installs only what was signed with a key in `release-keys.pub`. GitHub has none of these keys, so nobody can
send out a program with the account alone. There are two: one for everyday use, and a spare one kept somewhere else.

A new key, in a FIDO2 security key:

    ssh-keygen -t ed25519-sk -O application=ssh:versesquawk -O verify-required -C release -f %USERPROFILE%\.ssh\versesquawk-release

The line in the `.pub` file goes into `release-keys.pub`. If a key is lost or stolen, take it out, and sign the next release
with the other one. Versions from before still accept the old key until they are updated.
