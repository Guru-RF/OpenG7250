#!/usr/bin/env python3
"""lane/full_gated.sh fails when its run wrote no result.json (2026-11-30), no emulator. The first soft part of
fw-622f00c found no Renode in its trees, wrote no result.json, and every lane still exited 0. Holds when a run that
cannot start (an image folder that is not there) makes full_gated.sh exit 1 and say "no result.json".

  python3 tests/baseline/full_gated_check.py
"""
import os
import subprocess
import sys
import tempfile

E = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
os.chdir(E)
with tempfile.TemporaryDirectory() as d:
    run = "fullgatedcheck-%d" % os.getpid()
    env = dict(os.environ, G7250_LANE_GATE="99", G7250_LANE_LOGS=d, G7250_LANE_IMAGES=d)
    p = subprocess.run(["bash", "lane/full_gated.sh", "fw-not-there", "0000000", os.path.join(d, "list.json"), run],
                       env=env, capture_output=True, text=True, timeout=300)
ok = p.returncode == 1 and "no result.json for %s" % run in p.stdout
print("%s a run that wrote no result.json: full_gated.sh exits 1 and names it%s" % (
    "ok  " if ok else "FAIL", "" if ok else " | rc %s, %s" % (p.returncode, (p.stdout + p.stderr)[-300:])))
print("full_gated_check: %s" % ("ok" if ok else "FAIL"))
sys.exit(0 if ok else 1)
