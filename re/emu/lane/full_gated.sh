#!/bin/bash
# lane/full_gated.sh <image folder> <tb commit> <full list> <run id>: a full product run started under the two-load
# gate (lib.sh); then every spoiled test (a 1-min sample over 30 in its window, lane/spoiled_tests.py) repeated
# alone under the same gate, at most 2 more tries (3 in all). Exit 1 when the run wrote no result.json, else 0.
# The soft part of a counted run (its list's run_part, 2026-12-01): spoiled_tests.py spoils only an error, a crash
# report, or a verdict moved against G7250_SPOIL_REF under load; load alone is printed as LOADED, not repeated.
. "$(dirname "$0")/lib.sh"
IMG=$1; TB=$2; FULL=$3; RUN=$4
gate
echo "gate passed $(date -u +%H:%M:%SZ) $(uptime) | $(lanecfg)"
bash lane/prun.sh "$IMG" "$TB" "$FULL" "$RUN"
rc=$?      # prun.sh ends with its tail: 0 even when the runner failed, so the result.json decides
# a run that wrote no result.json failed as a whole (no Renode, no image, a runner error): the lane fails with it
# (2026-11-30: the first soft part of fw-622f00c found no Renode in trees 5 to 8, and every lane still exited 0)
[ -f ".private/product-runs/$RUN/result.json" ] || { echo "no result.json for $RUN (prun exit $rc): lane failed"; exit 1; }
python3 lane/spoiled_tests.py "$RUN" > "$R/spoiled-$RUN.txt"
head -1 "$R/spoiled-$RUN.txt"
IDS=$(awk '$1 == "SPOILED" {print $2}' "$R/spoiled-$RUN.txt")
echo "spoiled: $IDS"
[ -n "$IDS" ] && MAXT=2 bash lane/diag_gated.sh "$IMG" "$TB" "$FULL" "$RUN-rep" $IDS
echo done
