# lane/lib.sh: sourced by the lane scripts. Sets E (the re/emu tree, taken from this file's own location), R (the
# folder for load logs and notes) and IMAGES (the product-image folder), and gives the two-load gate.
# Paths come from the environment or local.config (lane/cfg.py), never from the scripts.
E="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$E" || exit 1
R="${G7250_LANE_LOGS:-$(python3 lane/cfg.py lane_logs .private/reg-timer)}"
IMAGES="${G7250_LANE_IMAGES:-$(python3 lane/cfg.py lane_images .private/product-images)}"
mkdir -p "$R"
# the lane's port base (local.config lane_port_base: 10000, 17500, 25000 or 32500; G7250_LANE_PORT_BASE wins;
# unset: the runner's search over the four)
LPB="${G7250_LANE_PORT_BASE:-$(python3 lane/cfg.py lane_port_base)}"
[ -n "$LPB" ] && export G7250_LANE_PORT_BASE="$LPB"

# gate: returns once the 1-min AND the 5-min load have both been below G7250_LANE_GATE (default 8) for 60 s
# (12 samples 5 s apart, every one below).
gate() {
  local ok=0 lim="${G7250_LANE_GATE:-8}"
  while [ $ok -lt 12 ]; do
    set -- $(sysctl -n vm.loadavg)
    if python3 -c "import sys; sys.exit(0 if float('$2') < $lim and float('$3') < $lim else 1)"; then ok=$((ok+1)); else ok=0; fi
    sleep 5
  done
}

# sampler <file>: writes "<epoch> <uptime>" every 5 s to <file> until the calling script exits
sampler() {
  ( while true; do echo "$(date +%s) $(uptime)" >> "$1"; sleep 5; done ) &
  LANE_SAMPLER=$!
  trap 'kill $LANE_SAMPLER 2>/dev/null' EXIT
}

# leakcheck: the repository's leak scan, when the tree is inside the umbrella clone
leakcheck() {
  if [ -x "$E/../../tools/leak-check.sh" ] || [ -f "$E/../../tools/leak-check.sh" ]; then
    bash "$E/../../tools/leak-check.sh" 2>&1 | tail -1
  else
    echo "leak-check: not found beside this tree"
  fi
}
