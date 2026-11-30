# lane/lib.sh: sourced by the lane scripts. Sets E (the re/emu tree, taken from this file's own location), R (the
# folder for load logs and notes) and IMAGES (the product-image folder), and gives the two-load gate.
# Paths come from the environment or local.config (lane/cfg.py), never from the scripts.
E="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$E" || exit 1
R="${G7250_LANE_LOGS:-$(python3 lane/cfg.py lane_logs .private/reg-timer)}"
IMAGES="${G7250_LANE_IMAGES:-$(python3 lane/cfg.py lane_images .private/product-images)}"
mkdir -p "$R"
# the lane's gate (local.config lane_gate, default 8; the env G7250_LANE_GATE wins) and its port base (lane_port_base:
# 10000, 17500, 25000, 32500, 12500, 15000, 20250 or 28250; G7250_LANE_PORT_BASE wins; unset: the runner's search
# over all of them)
export G7250_LANE_GATE="${G7250_LANE_GATE:-$(python3 lane/cfg.py lane_gate 8)}"
LPB="${G7250_LANE_PORT_BASE:-$(python3 lane/cfg.py lane_port_base)}"
[ -n "$LPB" ] && export G7250_LANE_PORT_BASE="$LPB"
# lanecfg: what this lane runs with, for every load log line
lanecfg() { echo "gate ${G7250_LANE_GATE} port_base ${G7250_LANE_PORT_BASE:-search}"; }

# gate: returns once the 1-min AND the 5-min load have both been below G7250_LANE_GATE (the lane's gate, above)
# for 60 s (12 samples 5 s apart, every one below).
gate() {
  local ok=0 lim="${G7250_LANE_GATE}"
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
