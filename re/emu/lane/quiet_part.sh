#!/bin/bash
# lane/quiet_part.sh <emulator commit> <image name> <tb commit> <run name>: the quiet part of a counted run, in the
# tree this script is in (the counted runs' tree 1). For an rgate job with --quiet host at a pushed commit, started as
#   bash -c 'bash re/emu/lane/quiet_part.sh 7c80b5d fw-866f0f1 e0e5302 fw-866f0f1-e0e5-quiet'
# (since rgate gives a job no stdin, 2026-12-09). The image must be imported already (the soft part's job does that).
# Steps: refuse a dirty tree; copy this script to the job's scratch and go on from there (the checkout below may
# remove this file); check out the emulator commit the soft part ran (detached); extract the bench; make the quiet
# list (lane/mklist.py --part quiet) in .private/parts; run it with lane/full_gated.sh; show run-info.
[ $# = 4 ] || { echo "usage: lane/quiet_part.sh <emulator commit> <image name> <tb commit> <run name>"; exit 2; }
if [ -z "$QUIET_PART_COPY" ]; then
  C=$(mktemp) || exit 1
  cp "$0" "$C" || exit 1
  TOP=$(git -C "$(dirname "$0")" rev-parse --show-toplevel) || exit 1
  [ -d "$TOP/re/emu/lane" ] || { echo "no re/emu/lane under $TOP"; exit 1; }
  QUIET_PART_COPY=1 QUIET_PART_TREE=$TOP exec bash "$C" "$@"
fi
EMU=$1; IMG=$2; TB=$3; RUN=$4
T=$QUIET_PART_TREE
d=$(git -C "$T" status --short | wc -l | tr -d ' ')
[ "$d" = 0 ] || { echo "tree dirty ($d entries): stop"; exit 1; }
git -C "$T" fetch -q origin emu/bench tb/v1.1
git -C "$T" checkout -q --detach "$EMU" || { echo "checkout $EMU failed"; exit 1; }
cd "$T/re/emu" || exit 1
echo "== tree: $(git rev-parse --short HEAD) gate $(python3 lane/cfg.py lane_gate) base $(python3 lane/cfg.py lane_port_base) timing v$(python3 -c "import json; print(json.load(open('lane/timing_tests.json'))['version'])")"
bash lane/tb_extract.sh "$TB" | tail -1
mkdir -p .private/parts
L=.private/parts/$RUN.json
python3 lane/mklist.py "$TB" "$IMG" "$L" --part quiet 2>&1 | tail -2
python3 -c "
import json, sys; d = json.load(open(sys.argv[1])); print('quiet ids', ' '.join(t['id'] for t in d['tests']), '| mode', d['run_part']['mode'])" "$L"
uptime
echo "start $(date +%H:%M:%S)"
bash lane/full_gated.sh "$IMG" "$TB" "$L" "$RUN"
rc=$?
echo "end $(date +%H:%M:%S) rc $rc"
python3 lane/run_info.py --show "$RUN"
uptime
exit $rc
