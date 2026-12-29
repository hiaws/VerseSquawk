#!/bin/sh
# Says for the Release workflow what a tag stands for: Client, Server or All. Fails if it fits no version.
#
#   sh tools/which.sh v0.6.0
#
# A client's release has the server as well if both have the same version. Servers up to 0.5.2 look for
# theirs there and nowhere else.
set -eu
cd "$(dirname "$0")/.."
version() { sed -n 's/^version = "\([0-9.]*\)".*/\1/p' "$1" | head -n 1; }
client=$(version Cargo.toml)
server=$(version server/Cargo.toml)
case "$1" in
    "server-v$server") echo Server ;;
    "v$client") if [ "$client" = "$server" ]; then echo All; else echo Client; fi ;;
    *) echo "The tag $1 fits neither the client $client nor the server $server." >&2; exit 1 ;;
esac
