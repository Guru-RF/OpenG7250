#!/bin/bash
# lane/regr_gated.sh <prefix> [parts]: the emulator regression, part by part (default "1 2 3 acc": three M1 smokes
# and A-to-E). Each part starts under the two-load gate (lib.sh); any 5 s sample over 30 in a part spoils it; a
# spoiled part is repeated alone, at most 3 tries per part, then stop. Results: <logs>/<prefix>-<part>-t<k>.out, the
# result.json of each run, and the run folders in <logs>/keep-<prefix>-<part>-t<k>.
# A-to-E needs the stock images (local.config image_map, image_sha256.*) and his_dir; the smokes do not.
. "$(dirname "$0")/lib.sh"
P=$1; PARTS=${2:-"1 2 3 acc"}
sampler "$R/$P-load5s.txt"
RUNS="smoke-runner smoke-ecc-crash smoke-timmono smoke-cut smoke-cpu-fault smoke-readlog smoke-cut-pon smoke-undo smoke-restart"
for part in $PARTS; do
  for t in 1 2 3; do
    gate
    tag=$part-t$t
    echo "$tag start $(date +%s) $(uptime) | $(lanecfg)" >> "$R/$P-load.txt"
    a=$(date +%s)
    if [ "$part" = acc ]; then
      # the run folders of A-to-E's inner m1_smoke too, and its output (.private/m1/acc_smoke.out)
      bash tests/baseline/acceptance_ae.sh > "$R/$P-$tag.out" 2>&1; rr=$RUNS
      [ -f .private/m1/acc_smoke.out ] && cp .private/m1/acc_smoke.out "$R/$P-$tag-acc_smoke.out"
    else
      bash tests/baseline/m1_smoke.sh > "$R/$P-$tag.out" 2>&1; rr=$RUNS
    fi
    b=$(date +%s)
    echo "$tag: $(tail -1 "$R/$P-$tag.out")"
    grep -n FAIL "$R/$P-$tag.out"
    mkdir -p "$R/keep-$P-$tag"
    for r in $rr; do
      [ -d ".private/product-runs/$r" ] || continue
      cp ".private/product-runs/$r/result.json" "$R/$P-$tag-$r.json"
      cp -R ".private/product-runs/$r" "$R/keep-$P-$tag/"
    done
    sp=$(python3 lane/window_load.py "$R/$P-load5s.txt" "$a" "$b"); st=$?
    echo "$tag window $a $b load $sp" | tee -a "$R/$P-load.txt"
    [ $st = 0 ] && break
    [ "$t" = 3 ] && { echo "$part spoiled 3 times: stop"; exit 3; }
  done
done
leakcheck
