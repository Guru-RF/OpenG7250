#!/bin/sh
# Run the test bench against the reference model on 127.0.0.1.
#   testbench/tools/run_refmodel.sh <outdir> [model options...] [-- testbench run options...]
# Example: run_refmodel.sh /tmp/tb --tx locked
# Builds the model (offline), checks that every port it and the bench need is free, starts it,
# exports the implemented v1.0 tests, runs them, stops it.
#
# Ports: the model runs on one fixed port base, 39800 (spec port p at 39800 + p: UDP 40824-40827,
# 40829, 40835, 47050, 47051; control TCP 47090; bench hosts UDP 48800-48999). That is above every
# emulator lane port on this machine (the highest 40799), clear of the spec ports 1024-7251 and of
# 30000-38299 (the emulator runner's, testlist-format v1.4 section 3) and below the ephemeral ports
# (49152 and up). There is no fallback: if a port of that base is in use the run fails rather than
# move onto the emulator's ports (port split agreed with emu, 20 Dec 2026). --port-base B still
# names another base by hand; a base of 0 (the spec ports themselves) is refused unless
# G7250_ALLOW_SPEC_PORTS=1 is set, after checking that no emulator run is going.
# MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST.
set -eu
here=$(cd "$(dirname "$0")/.." && pwd)
root=$(cd "$here/.." && pwd)
out=$1; shift
model_args=""
base=""
while [ $# -gt 0 ] && [ "$1" != "--" ]; do
    if [ "$1" = "--port-base" ]; then base=$2; fi
    model_args="$model_args $1"; shift
done
if [ -z "$base" ]; then
    # the fixed base (ports_free.DEFAULT_BASE); no fallback list
    base=39800
    model_args="--port-base $base $model_args"
fi
[ "${1:-}" = "--" ] && shift
if [ "$base" = "0" ] && [ "${G7250_ALLOW_SPEC_PORTS:-0}" != "1" ]; then
    echo "refusing --port-base 0: the spec ports belong to the emulator runner (set G7250_ALLOW_SPEC_PORTS=1 only when no emulator run is going)" >&2
    exit 2
fi
mkdir -p "$out"
command -v cargo >/dev/null 2>&1 || PATH="$(dirname "$(rustup which cargo)"):$PATH"
# G7250_PROFILE=debug runs the model's debug build, with overflow checks (default: release)
profile=${G7250_PROFILE:-release}
if [ "$profile" = debug ]; then rel=""; else rel="--release"; fi
(cd "$root/product/refmodel" && cargo build $rel --offline -q)
python3 "$here/tools/ports_free.py" "$base" || { echo "not starting: ports of base $base in use (no fallback base)" >&2; exit 2; }
# shellcheck disable=SC2086
"$root/product/refmodel/target/$profile/g7250-refmodel" --port-base "$base" $model_args --endpoint-file "$out/ep.json" >"$out/model.log" 2>&1 &
pid=$!
trap 'kill $pid 2>/dev/null || true' EXIT INT TERM
sleep 1
cd "$here"
if [ -n "${G7250_TESTS:-}" ]; then
    # only these tests (comma-separated ids), e.g. the keyer tests against --cal full
    sel=""
    for t in $(echo "$G7250_TESTS" | tr ',' ' '); do sel="$sel --test $t"; done
    # shellcheck disable=SC2086
    python3 -m testbench run --endpoint "$out/ep.json" $sel -o "$out/result.json" "$@"
    exit $?
fi
python3 -m testbench list --implemented --scope v1.0 -o "$out/tests.json"
python3 -m testbench run --endpoint "$out/ep.json" --tests "$out/tests.json" -o "$out/result.json" "$@"
