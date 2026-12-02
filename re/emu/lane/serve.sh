#!/bin/bash
# lane/serve.sh (2026-11-30, PLAN item 17): one emulated G7250 held for a client outside the bench (g7250ctl), not
# a counted run.
#   lane/serve.sh start <image folder> <name> [hours]   runs in the foreground until stopped (start it in the
#                                                       background); <image folder>/g7250.elf under the image folder
#   lane/serve.sh stop <name> [why]                     ends the hold; the run then ends like any product run. The
#                                                       stop file records who asked and why, and the run's result
#                                                       names it (2026-12-02: an instance for ctl stopped at 14:15
#                                                       by a stop file with no record of its writer)
#   lane/serve.sh status <name>                         running or not, and the client interface while it runs
# The run is product_run.py with tests/servebench (one test, T-SERVE, which calls no fixture) on the port base
# G7250_SERVE_PORT_BASE (default 32500: on m6cmini the lanes take 10000, 17500 and 25000), without the fixed host
# ports 1024 and 7250 (G7250_NO_FIXED_PORTS=1), with the LAN's DHCP server off unless G7250_SERVE_DHCP=1. Each start
# boots the image on fresh flash. The client interface (the radio's address, its port map, the broadcast map and the
# host ranges) is .private/serve/<name>/interface.json while it holds; the run is .private/product-runs/serve-<name>-<time>.
# It waits for the lane's load gate first, as a lane does.
. "$(dirname "$0")/lib.sh"
CMD=$1; NAME=$2
case "$CMD" in start|stop|status) ;; *) echo "lane/serve.sh start <image folder> <name> [hours] | stop <name> [why] | status <name>"; exit 2;; esac
[ "$CMD" = stop ] && WHY=${3:-"no reason given"}
[ "$CMD" = start ] && { IMG=$2; NAME=$3; HOURS=${4:-8}; }
[ -n "$NAME" ] && [ "${NAME//[A-Za-z0-9_-]/}" = "" ] || { echo "lane/serve.sh: give a name of letters, digits, - and _"; exit 2; }
D="$E/.private/serve/$NAME"
# running: the pid file's process is alive AND is this instance's serve.sh (a pid file left by a killed job, its pid
# reused by another process, read as running before 2026-12-02)
running() {
  [ -f "$D/pid" ] || return 1
  local p; p=$(cat "$D/pid")
  kill -0 "$p" 2>/dev/null || return 1
  ps -o command= -p "$p" 2>/dev/null | grep -q "serve.sh start" || return 1
}
case "$CMD" in
  stop)
    running || { echo "serve $NAME: not running"; exit 1; }
    # who asked: the time, the user, the rgate job (if any), the caller's command, and the reason
    { echo "at $(date '+%Y-%m-%d %H:%M:%S %Z')"; echo "user $(id -un)"; echo "rgate_job ${RGATE_JOB_ID:-${RGATE_JOB:-none}}";
      echo "caller $(ps -o command= -p $PPID 2>/dev/null | cut -c1-200)"; echo "why $WHY"; } > "$D/stop.tmp" && mv "$D/stop.tmp" "$D/stop"
    echo "serve $NAME: stop asked ($WHY); the run ends within a few seconds"; exit 0;;
  status)
    if running; then
      echo "serve $NAME: running (pid $(cat "$D/pid"), run $(cat "$D/run"))"
      [ -f "$D/interface.json" ] && cat "$D/interface.json" || echo "no interface yet (booting)"
      exit 0
    fi
    echo "serve $NAME: not running"; exit 1;;
esac
[ -f "$IMAGES/$IMG/g7250.elf" ] || { echo "no $IMAGES/$IMG/g7250.elf"; exit 2; }
running && { echo "serve $NAME: already running"; exit 2; }
mkdir -p "$D" && rm -f "$D/stop" "$D/interface.json"
RUN="serve-$NAME-$(date +%Y%m%d-%H%M%S)"
echo $$ > "$D/pid"; echo "$RUN" > "$D/run"
trap 'rm -f "$D/pid" "$D/interface.json"' EXIT
export G7250_LANE_PORT_BASE="${G7250_SERVE_PORT_BASE:-32500}" G7250_NO_FIXED_PORTS=1
export G7250_TESTBENCH="$E/tests/servebench" G7250_SERVE_DIR="$D" G7250_SERVE_HOURS="$HOURS"
export G7250_LOG_RING=${G7250_LOG_RING:-0x2401E700}
DH=; [ "${G7250_SERVE_DHCP:-0}" = 1 ] && DH=--dhcp-on
echo "serve $NAME: waiting for the gate ($(lanecfg))"
gate
echo "serve $NAME: start $(date +%H:%M:%S), image $IMG, base $G7250_LANE_PORT_BASE, dhcp ${DH:-off}, at most $HOURS h, run $RUN"
sampler "$R/load-$RUN.txt"
trap 'kill $LANE_SAMPLER 2>/dev/null; rm -f "$D/pid" "$D/interface.json"' EXIT
python3 harness/g7250emu/product_run.py "$IMAGES/$IMG/g7250.elf" tests/servebench/serve.json --run-id "$RUN" $DH \
  > ".private/run-$RUN.out" 2>&1
rc=$?
echo "serve $NAME: end $(date +%H:%M:%S), exit $rc"
tail -3 ".private/run-$RUN.out"
exit $rc
