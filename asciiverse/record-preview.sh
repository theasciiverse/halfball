#!/bin/sh
# Records asciiverse/halfball.cast, the 100x30 catalog preview, with hub's
# castrec.py: two computers at 8-ball, one of them clearing the table, seen
# across the turned table, down the cue, from above and turned again.
# No sound device is offered, so nothing is heard while it records.
set -e
cd "$(dirname "$0")/.."
here=$(pwd)
castrec=$(cd "${HUB:-../../hub}/tools" && pwd)/castrec.py
cargo build --release
tmp=$(mktemp -d)
cp target/release/halfball "$tmp/"
(cd "$tmp" && PATH="$tmp:$PATH" HOME="$tmp" ALSA_CONFIG_PATH=/dev/null \
  python3 "$castrec" "$here/asciiverse/halfball.cast" . \
  "w10;r20:e:0.06;w9;kv;w12;kv;w9;kv;r16:q:0.06;w14;s$(printf '\003');w0.5" \
  -- halfball --watch --around --fps 20 --seed "${1:-6}")
rm -rf "$tmp"
