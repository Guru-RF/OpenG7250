#!/bin/bash
# lane/prun.sh <image folder> <tb commit> <list> <run id>: one product run of <image folder>/g7250.elf (under the
# product-image folder) with the bench extract .private/tb-<tb commit> (lane/tb_extract.sh), the 1-min load
# recorded every 5 s in <logs>/load-<run id>.txt. No gate here: the callers gate.
# After the run: .private/product-runs/<run id>/run-info.json (lane/run_info.py): the bench and emulator commits.
. "$(dirname "$0")/lib.sh"
IMG=$1; TB=$2; LIST=$3; RUN=$4
[ -f "$IMAGES/$IMG/g7250.elf" ] || { echo "no $IMAGES/$IMG/g7250.elf"; exit 2; }
[ -d ".private/tb-$TB/testbench" ] || { echo "no bench extract .private/tb-$TB (lane/tb_extract.sh $TB)"; exit 2; }
export G7250_TESTBENCH="$E/.private/tb-$TB/testbench"
export G7250_LOG_RING=${G7250_LOG_RING:-0x2401E700}
# a part list of a split run (lane/mklist.py --lanes) that is not the fixed-port lane: never offer the fixed host
# ports 1024 and 7250 (only one runner per host may)
if python3 -c "import json, sys; sys.exit(0 if json.load(open(sys.argv[1])).get('lane_no_fixed_ports') else 1)" "$LIST" 2>/dev/null; then
  export G7250_NO_FIXED_PORTS=1
  echo "lane list without the fixed host ports: G7250_NO_FIXED_PORTS=1"
fi
sampler "$R/load-$RUN.txt"
a=$(date +%s)
python3 harness/g7250emu/product_run.py "$IMAGES/$IMG/g7250.elf" "$LIST" --run-id "$RUN" > ".private/run-$RUN.out" 2>&1
rc=$?
echo "exit $rc"
# what the run really ran (bench commit and extract against git, emulator commit, image, lane), beside its result.json
python3 lane/run_info.py "$RUN" "$IMG" "$TB" "$LIST" "$rc" "$a"
tail -4 ".private/run-$RUN.out"
