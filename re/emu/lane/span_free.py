#!/usr/bin/env python3
"""span_free.py (2026-12-11, the coordinator): is this tree's lane port span free now? Run in a tree's re/emu folder.
Prints "free (<lo>-<hi>)", "free (no lane_port_base: ...)" or "busy <base> <lo>-<hi>: <holders>" (lsof, as far as this
user sees) and exits 0 when free, 1 when busy. lane/multi_lane.sh asks it for every tree before any lane starts."""
import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
sys.path.insert(0, os.path.join(os.path.dirname(HERE), "harness", "g7250emu"))
import cfg  # noqa: E402
import benchnet  # noqa: E402

v = cfg.get("lane_port_base")
if not v:
    print("free (no lane_port_base: the runner picks a free base)")
    sys.exit(0)
b = int(v)
lo, hi = benchnet.span_of(b)
if benchnet.base_free(b):
    print("free (%d-%d)" % (lo, hi))
    sys.exit(0)
print("busy %d %d-%d: %s" % (b, lo, hi, benchnet.span_holders(lo, hi)))
sys.exit(1)
