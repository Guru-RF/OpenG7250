#!/bin/bash
# lane/prun.sh <image folder> <tb commit> <list> <run id>: one product run of <image folder>/g7250.elf (under the
# product-image folder) with the bench extract .private/tb-<tb commit> (lane/tb_extract.sh), the 1-min load
# recorded every 5 s in <logs>/load-<run id>.txt. No gate here: the callers gate.
. "$(dirname "$0")/lib.sh"
IMG=$1; TB=$2; LIST=$3; RUN=$4
[ -f "$IMAGES/$IMG/g7250.elf" ] || { echo "no $IMAGES/$IMG/g7250.elf"; exit 2; }
[ -d ".private/tb-$TB/testbench" ] || { echo "no bench extract .private/tb-$TB (lane/tb_extract.sh $TB)"; exit 2; }
export G7250_TESTBENCH="$E/.private/tb-$TB/testbench"
export G7250_LOG_RING=${G7250_LOG_RING:-0x2401E700}
sampler "$R/load-$RUN.txt"
python3 harness/g7250emu/product_run.py "$IMAGES/$IMG/g7250.elf" "$LIST" --run-id "$RUN" > ".private/run-$RUN.out" 2>&1
echo "exit $?"
tail -4 ".private/run-$RUN.out"
