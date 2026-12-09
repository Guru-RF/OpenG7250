#!/bin/bash
# lane/diag_break.sh <image folder> <image name> <tb commit> <test id> <tries> <run prefix>: diagnostics, never a
# counted run. One test alone, up to <tries> tries (one run each, lane/diag_gated.sh with MAXT=1), stopping at the
# first try whose console shows a panic, with entry hooks from the runner's G7250_BREAK_SYMBOLS (default:
# rust_begin_unwind, g7250_board::stop::stop, g7250_board::flash::flash_erase_from_ram; G7250_BREAK_MAX default 80)
# taken from the image's g7250-app-a.elf. For an rgate job at a pushed commit, started as
#   bash -c 'bash re/emu/lane/diag_break.sh <image folder> fw-fb9d092 48ed352 T-A1-85 4 bt5-fw-fb9d092'
# (since rgate gives a job no stdin, 2026-12-09). The image folder is a path the job's user can read; it is imported
# with lane/take_images.py (its own SHA256SUMS only; an identical earlier import is kept). Runs in the tree this
# script is in. Per try: the result, the panic lines, the hit counts, and for a panic the hits with their clock and
# stack lines. Run folders: .private/product-runs/<run prefix>-r<n>-<test id>-t1.
[ $# = 6 ] || { echo "usage: lane/diag_break.sh <image folder> <image name> <tb commit> <test id> <tries> <run prefix>"; exit 2; }
SRC=$1; IMG=$2; TB=$3; ID=$4; N=$5; PFX=$6
cd "$(dirname "$0")/.." || exit 1
git log -1 --format='emu %h %s' | cut -c1-100
[ -f "$SRC/SHA256SUMS" ] || { echo "no SHA256SUMS in the image folder"; exit 1; }
IMGS=$(python3 lane/cfg.py lane_images .private/product-images)
if [ -f "$IMGS/$IMG/SHA256SUMS" ] && cmp -s "$IMGS/$IMG/SHA256SUMS" "$SRC/SHA256SUMS"; then
  echo "$IMG already imported (same SHA256SUMS)"
else
  python3 lane/take_images.py "$SRC" "$IMG" | tail -2
  [ -f "$IMGS/$IMG/SHA256SUMS" ] || { echo "image import failed"; exit 1; }
fi
ELF=$IMGS/$IMG/g7250-app-a.elf
[ -f "$ELF" ] || { echo "no g7250-app-a.elf in the image"; exit 1; }
git fetch -q origin tb/v1.1
[ -d ".private/tb-${TB:0:7}/testbench" ] || bash lane/tb_extract.sh "$TB" | tail -1
mkdir -p .private/parts
L=.private/parts/$PFX.json
python3 lane/mklist.py "$TB" "$IMG" "$L" "$ID" 2>&1 | tail -1
uptime
for n in $(seq 1 "$N"); do
  P=$PFX-r$n
  G7250_BREAK_SYMBOLS=${G7250_BREAK_SYMBOLS:-rust_begin_unwind,g7250_board::stop::stop,g7250_board::flash::flash_erase_from_ram} \
  G7250_BREAK_ELF=$ELF G7250_BREAK_MAX=${G7250_BREAK_MAX:-80} MAXT=1 \
    bash lane/diag_gated.sh "$IMG" "$TB" "$L" "$P" "$ID" | grep -v leak
  R=.private/product-runs/$P-$ID-t1
  echo "== $IMG try $n: panic lines"
  grep -h "panic\|unexpected stop" "$R"/*/console-timed*.txt | head -4
  H=$(ls "$R"/*/break-hits.txt 2>/dev/null | head -1)
  [ -n "$H" ] || { echo "no break-hits.txt"; continue; }
  echo "hits: $(grep -c '^hit rust_begin_unwind' "$H") rust_begin_unwind, $(grep -c '^hit g7250_board::stop::stop' "$H") stop, $(grep -c '^hit g7250_board::flash::flash_erase_from_ram' "$H") erase entries; hook errors $(grep -c 'hook error' "$H")"
  if grep -q '^hit rust_begin_unwind\|^hit g7250_board::stop::stop' "$H"; then
    echo "== the panic hits"
    grep -A2 '^hit rust_begin_unwind\|^hit g7250_board::stop::stop' "$H" | cut -c1-2400
    break
  fi
done
uptime
