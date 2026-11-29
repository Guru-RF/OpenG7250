#!/bin/bash
# lane/full_gated.sh <image folder> <tb commit> <full list> <run id>: a full product run started under the two-load
# gate (lib.sh); then every spoiled test (a 1-min sample over 30 in its window, lane/spoiled_tests.py) repeated
# alone under the same gate, at most 2 more tries (3 in all).
. "$(dirname "$0")/lib.sh"
IMG=$1; TB=$2; FULL=$3; RUN=$4
gate
echo "gate passed $(date -u +%H:%M:%SZ) $(uptime) | $(lanecfg)"
bash lane/prun.sh "$IMG" "$TB" "$FULL" "$RUN"
python3 lane/spoiled_tests.py "$RUN" > "$R/spoiled-$RUN.txt"
head -1 "$R/spoiled-$RUN.txt"
IDS=$(awk '$1 == "SPOILED" {print $2}' "$R/spoiled-$RUN.txt")
echo "spoiled: $IDS"
[ -n "$IDS" ] && MAXT=2 bash lane/diag_gated.sh "$IMG" "$TB" "$FULL" "$RUN-rep" $IDS
echo done
