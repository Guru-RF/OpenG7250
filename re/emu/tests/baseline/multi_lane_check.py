#!/usr/bin/env python3
"""lane/multi_lane.sh without an emulator (2026-11-29). Three temporary trees with their own lane/ (a copy of this
tree's), and a fake lane command (G7250_MULTI_LANE_CMD) that records its tree, prefix and parts, sleeps 3 s and exits
with the code its tree asks for. Holds when:
- every lane starts at once in its own tree, with the prefix <prefix>-l<k> and the parts given;
- each lane runs with its own tree's lane_gate and lane_port_base, never the caller's (2026-11-29: calibM6n2's lane 2
  inherited lane 1's G7250_LANE_PORT_BASE), and with G7250_MULTI_LANE=<k>/<N>;
- the summary names every lane with its exit, and the overlap is near 100 %;
- the host sampler wrote samples for the run;
- the script exits 0 when every lane did, and non-zero when one lane exits non-zero;
- fewer than two trees, or a tree without lane/, is refused.

  python3 tests/baseline/multi_lane_check.py
"""
import os
import shutil
import subprocess
import sys
import tempfile

E = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
ok = True


def check(name, c, detail=""):
    global ok
    ok &= bool(c)
    print("%s %s%s" % ("ok  " if c else "FAIL", name, "" if c else " | %s" % str(detail)[:400]))


with tempfile.TemporaryDirectory() as d:
    fake = os.path.join(d, "fake_lane.sh")
    with open(fake, "w") as f:
        f.write('#!/bin/bash\necho "tree $PWD prefix $1 parts $2 start $(date +%s)" > fake-ran.txt\n'
                '. lane/lib.sh; echo "$(lanecfg) multi $G7250_MULTI_LANE" > fake-cfg.txt\nsleep 3\n'
                'exit $(cat want-exit 2>/dev/null || echo 0)\n')
    os.chmod(fake, 0o755)
    trees = []
    for k in range(1, 4):
        t = os.path.join(d, "tree%d" % k, "re", "emu")
        os.makedirs(t)
        shutil.copytree(os.path.join(E, "lane"), os.path.join(t, "lane"), ignore=shutil.ignore_patterns("__pycache__"))
        # each tree its own lane settings, as on a host with several lanes
        open(os.path.join(t, "local.config"), "w").write("lane_port_base = %d\nlane_gate = %d\n" % ((10000, 17500, 25000)[k - 1], 10 + k))
        trees.append(t)
    # the caller's own lane settings in its environment (lib.sh exports them in the tree that runs multi_lane.sh)
    env = dict(os.environ, G7250_MULTI_LANE_CMD=fake, G7250_LANE_GATE="99", G7250_LANE_LOGS=os.path.join(d, "logs"),
               G7250_LANE_PORT_BASE="32500")
    ml = os.path.join(trees[0], "lane", "multi_lane.sh")
    roots = [os.path.join(d, "tree%d" % k) for k in range(1, 4)]
    p = subprocess.run(["bash", ml, "mlc", "1 2 3 acc"] + roots, capture_output=True, text=True, env=env)
    ran = [open(os.path.join(t, "fake-ran.txt")).read().split() if os.path.isfile(os.path.join(t, "fake-ran.txt")) else [] for t in trees]
    check("three lanes ran, each in its own tree", all(r and os.path.realpath(r[1]) == os.path.realpath(t) for r, t in zip(ran, trees)), ran)
    check("each with the prefix <prefix>-l<k> and the parts given",
          [r[3] if r else None for r in ran] == ["mlc-l1", "mlc-l2", "mlc-l3"] and all(" ".join(r[5:9]) == "1 2 3 acc" for r in ran if r), ran)
    cfg = [open(os.path.join(t, "fake-cfg.txt")).read().strip() if os.path.isfile(os.path.join(t, "fake-cfg.txt")) else "" for t in trees]
    check("each lane takes its own gate and port base from its own local.config, not the caller's environment",
          cfg == ["gate %d port_base %d multi %d/3" % (10 + k, (10000, 17500, 25000)[k - 1], k) for k in (1, 2, 3)], cfg)
    starts = [int(r[-1]) for r in ran if r]
    check("they started at once (within 2 s)", len(starts) == 3 and max(starts) - min(starts) <= 2, starts)
    summ = os.path.join(d, "logs", "mlc-multi.txt")
    s = open(summ).read() if os.path.isfile(summ) else ""
    check("the summary names the three lanes with exit 0", all("lane %d:" % k in s and "exit 0" in s for k in (1, 2, 3)), s)
    ov = [l for l in s.split("\n") if l.startswith("overlap")]
    pct = float(ov[0].split("=")[1].split("%")[0]) if ov else 0
    check("the overlap is near 100 %", pct >= 80, ov)
    hs = os.path.join(d, "logs", "mlc-host5s.txt")
    check("the host sampler wrote samples", os.path.isfile(hs) and sum(1 for _ in open(hs)) >= 1, hs)
    check("exit 0 when every lane did", p.returncode == 0, (p.returncode, p.stdout[-200:], p.stderr[-200:]))
    open(os.path.join(trees[1], "want-exit"), "w").write("3\n")
    for t in trees:
        if os.path.isfile(os.path.join(t, "fake-ran.txt")):
            os.remove(os.path.join(t, "fake-ran.txt"))
    p2 = subprocess.run(["bash", ml, "mlc2", "1"] + roots[:2], capture_output=True, text=True, env=env)
    s2 = open(os.path.join(d, "logs", "mlc2-multi.txt")).read() if os.path.isfile(os.path.join(d, "logs", "mlc2-multi.txt")) else ""
    check("non-zero when one lane exits non-zero, and the summary names it", p2.returncode != 0 and "lane 2" in s2 and "exit 3" in s2, (p2.returncode, s2))
    p3 = subprocess.run(["bash", ml, "mlc3", "1", roots[0]], capture_output=True, text=True, env=env)
    check("one tree only is refused", p3.returncode == 2 and "two or more trees" in p3.stdout, p3.stdout)
    p4 = subprocess.run(["bash", ml, "mlc4", "1", roots[0], d], capture_output=True, text=True, env=env)
    check("a tree without lane/ is refused", p4.returncode == 2 and "no lane/lib.sh" in p4.stdout, p4.stdout)
print("multi_lane_check: %s" % ("ok" if ok else "FAIL"))
sys.exit(0 if ok else 1)
