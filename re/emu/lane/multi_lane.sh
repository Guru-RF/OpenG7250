#!/bin/bash
# lane/multi_lane.sh <prefix> <parts> <tree 1> <tree 2> [<tree 3> ...] (2026-11-29, N lanes on one host as one job)
# Starts lane/regr_gated.sh <prefix>-l<k> <parts> in every tree at once (a tree is a clone or worktree root, or its
# re/emu). Each lane runs in its own tree, so under its own local.config: its own gate (lane_gate) and port base
# (lane_port_base), its own .private. A host sampler writes "<epoch> <uptime>" every 5 s for the whole run (the
# background and the lanes together: <logs>/<prefix>-host5s.txt of the tree this script runs in). It waits for every
# lane and exits non-zero if any lane did. The summary (<logs>/<prefix>-multi.txt, also printed) gives per lane its
# prefix, tree, start, end, wall and exit, and the overlap: the time all lanes ran at once, as a share of the whole.
# Each lane's own output: <logs>/<prefix>-l<k>.multi.out in this tree. Each lane starts with this tree's lane settings
# cleared (G7250_LANE_PORT_BASE, _GATE, _LOGS, _IMAGES), so it takes its own from its own local.config, and with
# G7250_MULTI_LANE=<k>/<N> set (tests/baseline/port_base_check.py then tests only the lane's own base).
#
# lane/multi_lane.sh --full <image folder> <tb commit> <split base> <prefix> <tree 1> <tree 2> [...] (2026-11-30): a
# full run split over N lanes (lane/mklist.py --lanes N, made in every tree, so each lane's image params are its own
# tree's). Lane k runs lane/full_gated.sh <image folder> <tb commit> <split base>-lane<k>.json <prefix>-l<k> in tree
# k; <split base> is the mklist out file without .json, relative to each tree's re/emu. Every tree must have its
# lane's list, a manifest, and the bench extract .private/tb-<tb commit>, or nothing starts. The run ids
# <prefix>-l<k> go to lane/full_cmp.py --merge with the manifest.
# G7250_MULTI_LANE_CMD replaces the lane command ("bash lane/regr_gated.sh", or with --full "bash lane/full_gated.sh
# <image folder> <tb commit>"); tests/baseline/multi_lane_check.py uses it to run the logic without an emulator.
. "$(dirname "$0")/lib.sh"
# R absolute: each lane's wrapper writes its .end and .rc after the cd into its own tree, and this script reads them
# here (fw-de0c2e0-9490-s4 on 2026-11-30: with the relative .private/reg-timer they landed in each lane's own tree,
# and lanes 2 to 4 got lane 1's later end in the summary)
R="$(cd "$R" && pwd)" || exit 2
FULL=
if [ "$1" = "--full" ]; then
  [ $# -ge 7 ] || { echo "multi_lane.sh --full: give the image folder, the tb commit, the split base, a prefix and two or more trees"; exit 2; }
  IMG=$2; TB=$3; SPLIT=$4; FULL=1; P=$5; PARTS=; shift 5
  CMD=${G7250_MULTI_LANE_CMD:-bash lane/full_gated.sh $(printf %q "$IMG") $(printf %q "$TB")}
else
  P=$1; PARTS=$2; shift 2
  [ $# -ge 2 ] || { echo "multi_lane.sh: give a prefix, the parts and two or more trees"; exit 2; }
  CMD=${G7250_MULTI_LANE_CMD:-bash lane/regr_gated.sh}
fi
# with --full: every tree has its lane's list, the manifest and the bench extract before any lane starts
if [ -n "$FULL" ]; then
  k=0
  for t in "$@"; do
    k=$((k+1)); d="$t"; [ -f "$d/re/emu/lane/lib.sh" ] && d="$d/re/emu"
    for f in "$SPLIT-lane$k.json" "$SPLIT-manifest.json"; do
      [ -f "$d/$f" ] || { echo "lane $k: no $f in $t"; exit 2; }
    done
    [ -n "$G7250_MULTI_LANE_CMD" ] || [ -d "$d/.private/tb-$TB/testbench/testbench" ] || { echo "lane $k: no bench extract .private/tb-$TB in $t (lane/tb_extract.sh $TB)"; exit 2; }
  done
fi
# every lane's port span free before any lane starts (2026-12-11, the coordinator: a count's lane 4 met its span bound by
# another process and gave 52 tests a runner error); a busy span is waited for up to G7250_SPAN_WAIT_S (default 600 s),
# its holder named (lsof, as far as this user sees), then the run refuses to start rather than lose a lane
WAIT=${G7250_SPAN_WAIT_S:-600}
if [ "${G7250_SPAN_CHECK:-1}" != 0 ]; then   # 0: no probe (tests/baseline/multi_lane_check.py, whose fake trees have no runner)
  k=0
  for t in "$@"; do
    k=$((k+1)); d="$t"; [ -f "$d/re/emu/lane/lib.sh" ] && d="$d/re/emu"
    w=0
    while :; do
      r=$(cd "$d" && env -u G7250_LANE_PORT_BASE python3 lane/span_free.py 2>&1)
      case "$r" in free*) echo "lane $k: port span $r"; break;; esac
      echo "lane $k: port span $r (waited ${w} s)"
      [ "$w" -ge "$WAIT" ] && { echo "lane $k: span still busy after ${WAIT} s: not started (no lane is)"; exit 3; }
      sleep 30; w=$((w+30))
    done
  done
fi
S="$R/$P-multi.txt"
: > "$S"
sampler "$R/$P-host5s.txt"
k=0; pids=(); dirs=(); starts=()
for t in "$@"; do
  k=$((k+1))
  d="$t"
  [ -f "$d/re/emu/lane/lib.sh" ] && d="$d/re/emu"
  [ -f "$d/lane/lib.sh" ] || { echo "lane $k: no lane/lib.sh in $t"; kill $LANE_SAMPLER 2>/dev/null; exit 2; }
  d="$(cd "$d" && pwd)"
  dirs+=("$d")
  starts+=("$(date +%s)")
  rm -f "$R/$P-l$k.end" "$R/$P-l$k.rc"
  # the lane command's two arguments: <prefix>-l<k> and the parts, or with --full the lane's list and its run id
  if [ -n "$FULL" ]; then A1=("$SPLIT-lane$k.json" "$P-l$k"); else A1=("$P-l$k" "$PARTS"); fi
  # the lane reads its own local.config: none of this tree's lane settings (lib.sh exports them) may reach it
  # (calibM6n2 on 2026-11-29: lane 2 inherited lane 1's G7250_LANE_PORT_BASE and took its base)
  ( cd "$d" && exec env -u G7250_LANE_PORT_BASE -u G7250_LANE_GATE -u G7250_LANE_LOGS -u G7250_LANE_IMAGES \
      G7250_MULTI_LANE="$k/$#" bash -c "$CMD \"\$1\" \"\$2\"; c=\$?; date +%s > \"$R/$P-l$k.end\"; echo \$c > \"$R/$P-l$k.rc\"; exit \$c" _ \
      "${A1[@]}" ) \
      > "$R/$P-l$k.multi.out" 2>&1 &
  pids+=($!)
  echo "lane $k started $(date +%H:%M:%S) in $d (pid ${pids[$((k-1))]})"
done
rc=0; ends=(); codes=()
for i in "${!pids[@]}"; do
  wait "${pids[$i]}"; c=$?
  codes[$i]=$c; ends[$i]=$(date +%s)
  [ $c -ne 0 ] && rc=1
done
# each lane wrote its own end time and exit code when it finished (wait returns in lane order, later for a lane
# that ended before the one waited on)
for i in "${!pids[@]}"; do
  [ -f "$R/$P-l$((i+1)).end" ] && ends[$i]=$(cat "$R/$P-l$((i+1)).end")
  [ -f "$R/$P-l$((i+1)).rc" ] && codes[$i]=$(cat "$R/$P-l$((i+1)).rc")
done
python3 - "$S" "${#pids[@]}" "${starts[@]}" "${ends[@]}" "${codes[@]}" "${dirs[@]}" <<'EOF'
import sys, time
out, n = sys.argv[1], int(sys.argv[2])
a = sys.argv[3:]
st, en, co, di = [int(x) for x in a[:n]], [int(x) for x in a[n:2 * n]], [int(x) for x in a[2 * n:3 * n]], a[3 * n:4 * n]
lines = []
for i in range(n):
    lines.append("lane %d: prefix l%d, tree %s, start %s, end %s, wall %dm%02ds, exit %d" % (
        i + 1, i + 1, di[i], time.strftime("%H:%M:%S", time.localtime(st[i])), time.strftime("%H:%M:%S", time.localtime(en[i])),
        (en[i] - st[i]) // 60, (en[i] - st[i]) % 60, co[i]))
both = max(0, min(en) - max(st))
span = max(en) - min(st)
lines.append("overlap: all %d lanes at once %d s of %d s = %.1f %%" % (n, both, span, 100.0 * both / span if span else 0))
lines.append("result: %s" % ("every lane exit 0" if not any(co) else "lane(s) %s exit non-zero" % [i + 1 for i in range(n) if co[i]]))
open(out, "w").write("\n".join(lines) + "\n")
print("\n".join(lines))
EOF
exit $rc
