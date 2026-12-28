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
4. Commit, then push a tag with the same version, such as `v0.5.0`. The Release workflow builds everything and makes a
   draft release.
5. Read the draft on GitHub and publish it as the latest release, or push a tag such as `publish-v0.5.0`. From then on,
   everybody is told about it.

Only a public repository can offer updates: the programs ask GitHub without signing in.

Versions that people already have install the new one, so some things must never change:

- the tag `vX.Y.Z`, and that the latest release is the newest one
- the files `SHA256SUMS`, `versesquawk.exe`, `versesquawk-terminal.exe`, `versesquawk-board.exe` and
  `versesquawk-server.exe`, and `versesquawk-server-linux-x86_64` and `versesquawk-terminal-linux-x86_64`
- that each program answers `--version` with its name and version, and exits
