#!/bin/bash
# lane/diag_gated.sh <image folder> <tb commit> <full list> <prefix> <id>...: each test alone, one run per test.
# Each run starts under the two-load gate (lib.sh). A run with a 5 s sample over 30 is spoiled and repeated alone,
# at most MAXT tries per test (default 3); spoiled tries don't count.
. "$(dirname "$0")/lib.sh"
IMG=$1; TB=$2; FULL=$3; P=$4; shift 4
for id in "$@"; do
  L=".private/tests-$P-$id.json"
  python3 - "$FULL" "$id" "$L" <<'EOF'
import json, sys
d = json.load(open(sys.argv[1]))
d["tests"] = [t for t in d["tests"] if t["id"] == sys.argv[2]]
assert len(d["tests"]) == 1, sys.argv[2]
json.dump(d, open(sys.argv[3], "w"), indent=1)
EOF
  for t in $(seq 1 "${MAXT:-3}"); do
    gate
    run="$P-$id-t$t"
    echo "$run start $(date +%s) $(uptime) | $(lanecfg)" >> "$R/$P-load.txt"
    a=$(date +%s)
    bash lane/prun.sh "$IMG" "$TB" "$L" "$run" > "$R/$run.prun.txt" 2>&1
    b=$(date +%s)
    st=$(python3 - ".private/product-runs/$run/result.json" <<'EOF' 2>&1 | tail -1
import json, sys
r = json.load(open(sys.argv[1])); e = r["results"][0]
print(e["status"], sum(c["ok"] for c in e.get("checks", [])), "of", len(e.get("checks", [])), "crash", len(r.get("emulator_crash_reports") or []))
EOF
)
    sp=$(python3 lane/window_load.py "$R/load-$run.txt" "$a" "$b")
    echo "$run $st load $sp" | tee -a "$R/$P-load.txt"
    case "$sp" in *clean) break;; esac
    [ "$t" = "${MAXT:-3}" ] && echo "$id spoiled in all its tries"
  done
done
leakcheck
