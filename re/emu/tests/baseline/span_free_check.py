#!/usr/bin/env python3
"""The lanes' port-span check before a multi-lane run starts (2026-12-11, the coordinator), no emulator. In a temporary
tree (lane/ and harness/g7250emu/ copied) whose local.config pins base 50000 (span 51024-58299, clear of every lane
base). Holds when:
- lane/span_free.py says "free (51024-58299)" and exits 0 when nothing holds the span;
- with a port the Bridge binds (51024) held by this check it says "busy 50000 51024-58299: <holder>" and exits 1, the holder named
  (this process, as lsof shows it to this user);
- with no lane_port_base it says free (the runner picks a base);
- lane/multi_lane.sh with a held span and G7250_SPAN_WAIT_S=0 exits 3 and starts no lane;
- benchnet.span_of gives the Bridge's span (base + 1024 .. base + 8299).

  python3 tests/baseline/span_free_check.py
"""
import os
import shutil
import socket
import subprocess
import sys
import tempfile

E = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
sys.path.insert(0, os.path.join(E, "harness", "g7250emu"))
import benchnet  # noqa: E402

ok = True


def check(name, c, detail=""):
    global ok
    ok &= bool(c)
    print("%s %s%s" % ("ok  " if c else "FAIL", name, "" if c else " | %s" % (str(detail)[:400],)))


check("span_of(50000) = (51024, 58299)", benchnet.span_of(50000) == (51024, 58299), benchnet.span_of(50000))
with tempfile.TemporaryDirectory() as d:
    trees = []
    for k, base in ((1, 50000), (2, 60000)):
        t = os.path.join(d, "tree%d" % k, "re", "emu")
        os.makedirs(os.path.join(t, "harness"))
        shutil.copytree(os.path.join(E, "lane"), os.path.join(t, "lane"), ignore=shutil.ignore_patterns("__pycache__"))
        shutil.copytree(os.path.join(E, "harness", "g7250emu"), os.path.join(t, "harness", "g7250emu"),
                        ignore=shutil.ignore_patterns("__pycache__"))
        open(os.path.join(t, "local.config"), "w").write("lane_port_base = %d\nlane_gate = 99\n" % base)
        trees.append(t)
    env = {k: v for k, v in os.environ.items() if k != "G7250_LANE_PORT_BASE"}

    def probe(t):
        r = subprocess.run(["python3", "lane/span_free.py"], cwd=t, capture_output=True, text=True, env=env)
        return r.returncode, r.stdout.strip()

    rc, out = probe(trees[0])
    check("a free span: exit 0, free (51024-58299)", rc == 0 and out == "free (51024-58299)", (rc, out))
    s = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
    s.bind(("127.0.0.1", 51024))      # the connect socket of radio port 1024
    try:
        rc, out = probe(trees[0])
        check("a held port: exit 1, busy 50000 51024-58299 with the holder (this process)",
              rc == 1 and out.startswith("busy 50000 51024-58299: ") and ("pid %d" % os.getpid() in out or "not visible" in out),
              (rc, out))
        roots = [os.path.join(d, "tree1"), os.path.join(d, "tree2")]
        p = subprocess.run(["bash", os.path.join(trees[0], "lane", "multi_lane.sh"), "spc", "1"] + roots, capture_output=True,
                           text=True, env=dict(env, G7250_SPAN_WAIT_S="0", G7250_MULTI_LANE_CMD="true",
                                               G7250_LANE_LOGS=os.path.join(d, "logs")), timeout=120)
        check("multi_lane.sh with a held span and no wait: exit 3, lane 1 named busy, no lane started",
              p.returncode == 3 and "lane 1: port span busy 50000" in p.stdout and "not started" in p.stdout
              and "started" not in p.stdout.replace("not started", ""),
              (p.returncode, p.stdout[-400:], p.stderr[-200:]))
    finally:
        s.close()
    open(os.path.join(trees[1], "local.config"), "w").write("lane_gate = 99\n")
    rc, out = probe(trees[1])
    check("no lane_port_base: free", rc == 0 and out.startswith("free (no lane_port_base"), (rc, out))
print("span_free_check: %s" % ("ok" if ok else "FAIL"))
sys.exit(0 if ok else 1)
