# For developers

`build.ps1` tests and builds everything into `dist`. `cargo test` alone runs the tests. The wire protocol is described in
[docs/MESSAGES.md](docs/MESSAGES.md), everything else in the [manual](docs/MANUAL.md).

- If a change makes old and new programs misunderstand each other, raise the number in `ALPN` in `src/relay.rs`. Then the
  client can say that one of the two is too old.
- Nothing from a real session belongs in this repository: no recordings, no names of players, no shard ids.

## A release

1. Set the new `version` in `Cargo.toml` and in `board/Cargo.toml`, and run `cargo check` in both folders.
2. Add a section for the version at the top of `CHANGELOG.md`, written for players.
3. Run `build.ps1` and try `dist\VerseSquawk`.
4. Commit, then push a tag with the same version, such as `v0.5.2`. The Release workflow builds everything and makes a
   draft release.
5. Read the draft on GitHub. Then sign and publish it, with your security key plugged in:
   `powershell -ExecutionPolicy Bypass -File tools\publish.ps1 0.5.2`. From then on, everybody is told about it.
   Do not publish it on GitHub's page: without the signature, nobody can install it.

Only a public repository can offer updates: the programs ask GitHub without signing in.

Versions that people already have install the new one, so some things must never change:

- the tag `vX.Y.Z`, and that the latest release is the newest one
- the files `SHA256SUMS` and `SHA256SUMS.sig`, and that the signature has the namespace `versesquawk-release-X.Y.Z`
- the file `VerseSquawk-windows.zip` with the client. All its files are in the folder `VerseSquawk`, without folders in
  it, and among them are `versesquawk.exe`, `versesquawk-terminal.exe`, `versesquawk-board.exe` and
  `THIRD-PARTY-LICENCES.txt`. A folder with the last one gets everything, others only what they have
- the files `versesquawk-server.exe`, `versesquawk-server-linux-x86_64` and `versesquawk-terminal-linux-x86_64`
- at least one of the keys in `release-keys.pub`, until everybody has a version with a newer one
- that each program answers `--version` with its name and version, and exits

## The keys for releases

*Update now* installs only what was signed with a key in `release-keys.pub`. GitHub has none of these keys, so nobody can
send out a program with the account alone. There are two: one for everyday use, and a spare one kept somewhere else.

A new key, in a FIDO2 security key:

    ssh-keygen -t ed25519-sk -O application=ssh:versesquawk -O verify-required -C release -f %USERPROFILE%\.ssh\versesquawk-release

The line in the `.pub` file goes into `release-keys.pub`. If a key is lost or stolen, take it out, and sign the next release
with the other one. Versions from before still accept the old key until they are updated.
