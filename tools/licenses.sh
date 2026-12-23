#!/bin/sh
# Half Ball is GPL-2.0-only: fails if a dependency offers nothing it can use
# (Apache-2.0 alone, GPL-3.0, MPL without the exception, ...).
cd "$(dirname "$0")/.." && cargo metadata --format-version 1 --locked | python3 -c '
import json, re, subprocess, sys
meta = json.load(sys.stdin)
used = {l.split()[0] for l in subprocess.run(["cargo", "tree", "-e", "normal,build", "--target", "all", "--prefix", "none"], capture_output=True, text=True, check=True).stdout.splitlines() if l}
ok = re.compile(r"\b(MIT|MIT-0|BSD-2-Clause|BSD-3-Clause|0BSD|Zlib|ISC|Unlicense|BSL-1.0|CC0-1.0|WTFPL|GPL-2.0-only)\b")
bad = [(p["name"], p["license"]) for p in meta["packages"] if p["name"] in used and not any(ok.search(part) for part in re.split(r" OR |/", p["license"] or "") if " AND " not in part or "Apache" not in part)]
print(len(used), "crates looked at;", "not usable: %s" % bad if bad else "all usable")
sys.exit(bool(bad))'
