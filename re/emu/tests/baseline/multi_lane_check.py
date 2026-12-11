#!/usr/bin/env python3
"""lane/multi_lane.sh without an emulator (2026-11-29). Three temporary trees with their own lane/ (a copy of this
tree's) and their own local.config, and a fake lane command (G7250_MULTI_LANE_CMD) that records its tree, prefix,
parts and settings and its own start and end times, runs 20 s (after a delay its tree may ask for) and exits with
the code its tree asks for. The judgement uses the fake lanes' own windows, so a loaded host does not fail it
(calibM6n3 on 2026-11-29: 3 s fake lanes and a 2 s start window failed at a host load of 14.9). Holds when:
- every lane starts in its own tree, with the prefix <prefix>-l<k> and the parts given;
- each lane runs with its own tree's lane_gate and lane_port_base, never the caller's (calibM6n2: lane 2 inherited
  lane 1's G7250_LANE_PORT_BASE), and with G7250_MULTI_LANE=<k>/<N>;
- the lanes start within 10 s of each other and overlap at least 80 % of their joint window (their own times);
- the summary names every lane with its exit, the host sampler wrote samples, and the script exits 0;
- negative control: with lane 3 starting 15 s late and lane 2 exiting 3, the same two judgements say "late" and
  "too little overlap", the summary names lane 2's exit 3, and the script exits non-zero;
- fewer than two trees, or a tree without lane/, is refused.
- --full <image> <tb> <split base> <prefix> (2026-11-30): lane k runs the full command with its own tree's
  <split base>-lane<k>.json and the run id <prefix>-l<k>, in its own tree with its own settings; a tree without its
  lane's list, or (without the fake command) without the bench extract, is refused before any lane starts; one tree
  only is refused.
- relative logs (2026-11-30): with no G7250_LANE_LOGS (each tree's own .private/reg-timer) and lane 1 running 12 s
  while lanes 2 and 3 run 3 s, the summary gives every lane its own wall, within 2 s (on 7660c83 it fails: lanes 2
  and 3 got lane 1's end, as in fw-de0c2e0-9490-s4).

  python3 tests/baseline/multi_lane_check.py
"""
import os
import shutil
import subprocess
import sys
import tempfile

E = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
RUN_S, WINDOW_S, MIN_OVERLAP = 20, 10, 0.80
ok = True


def check(name, c, detail=""):
    global ok
    ok &= bool(c)
    print("%s %s%s" % ("ok  " if c else "FAIL", name, "" if c else " | %s" % str(detail)[:400]))


def windows(trees):
    """Each fake lane's own (start, end), from what it wrote."""
    out = []
    for t in trees:
        p = os.path.join(t, "fake-ran.txt")
        if not os.path.isfile(p):
            out.append(None)
            continue
        f = dict(x.split("=", 1) for x in open(p).read().split())
        out.append((int(f["start"]), int(f.get("end", f["start"]))))
    return out


def judge(w):
    """(started within WINDOW_S, overlap share of the joint window)."""
    if any(x is None for x in w):
        return False, 0.0
    st, en = [a for a, _ in w], [b for _, b in w]
    span = max(en) - min(st)
    return max(st) - min(st) <= WINDOW_S, (max(0, min(en) - max(st)) / span) if span else 0.0


with tempfile.TemporaryDirectory() as d:
    fake = os.path.join(d, "fake_lane.sh")
    with open(fake, "w") as f:
        f.write('#!/bin/bash\nsleep $(cat want-delay 2>/dev/null || echo 0)\ns=$(date +%%s)\n'
                '. lane/lib.sh; echo "$(lanecfg) multi $G7250_MULTI_LANE" > fake-cfg.txt\n'
                'sleep %d\necho "tree=$PWD prefix=$1 parts=${2// /_} start=$s end=$(date +%%s)" > fake-ran.txt\n'
                'exit $(cat want-exit 2>/dev/null || echo 0)\n' % RUN_S)
    os.chmod(fake, 0o755)
    trees = []
    for k in range(1, 4):
        t = os.path.join(d, "tree%d" % k, "re", "emu")
        os.makedirs(t)
        shutil.copytree(os.path.join(E, "lane"), os.path.join(t, "lane"), ignore=shutil.ignore_patterns("__pycache__"))
        open(os.path.join(t, "local.config"), "w").write("lane_port_base = %d\nlane_gate = %d\n" % ((10000, 17500, 25000)[k - 1], 10 + k))
        trees.append(t)
    env = dict(os.environ, G7250_MULTI_LANE_CMD=fake, G7250_LANE_GATE="99", G7250_LANE_LOGS=os.path.join(d, "logs"),
               G7250_LANE_PORT_BASE="32500", G7250_SPAN_CHECK="0")   # the span probe: span_free_check.py
    ml = os.path.join(trees[0], "lane", "multi_lane.sh")
    roots = [os.path.join(d, "tree%d" % k) for k in range(1, 4)]

    def clear():
        for t in trees:
            for n in ("fake-ran.txt", "fake-cfg.txt", "want-delay", "want-exit"):
                if os.path.isfile(os.path.join(t, n)):
                    os.remove(os.path.join(t, n))

    # the normal run
    p = subprocess.run(["bash", ml, "mlc", "1 2 3 acc"] + roots, capture_output=True, text=True, env=env)
    ran = [dict(x.split("=", 1) for x in open(os.path.join(t, "fake-ran.txt")).read().split())
           if os.path.isfile(os.path.join(t, "fake-ran.txt")) else {} for t in trees]
    check("three lanes ran, each in its own tree",
          all(r and os.path.realpath(r["tree"]) == os.path.realpath(t) for r, t in zip(ran, trees)), ran)
    check("each with the prefix <prefix>-l<k> and the parts given",
          [r.get("prefix") for r in ran] == ["mlc-l1", "mlc-l2", "mlc-l3"] and all(r.get("parts") == "1_2_3_acc" for r in ran), ran)
    cfg = [open(os.path.join(t, "fake-cfg.txt")).read().strip() if os.path.isfile(os.path.join(t, "fake-cfg.txt")) else "" for t in trees]
    check("each lane takes its own gate and port base from its own local.config, not the caller's environment",
          cfg == ["gate %d port_base %d multi %d/3" % (10 + k, (10000, 17500, 25000)[k - 1], k) for k in (1, 2, 3)], cfg)
    w = windows(trees)
    at_once, ov = judge(w)
    check("the lanes started within %d s of each other (their own start times)" % WINDOW_S, at_once, w)
    check("they overlap at least %d %% of their joint window (%.0f %%)" % (100 * MIN_OVERLAP, 100 * ov), ov >= MIN_OVERLAP, w)
    summ = os.path.join(d, "logs", "mlc-multi.txt")
    s = open(summ).read() if os.path.isfile(summ) else ""
    check("the summary names the three lanes with exit 0 and an overlap line",
          all(any(l.startswith("lane %d:" % k) and l.endswith("exit 0") for l in s.split("\n")) for k in (1, 2, 3))
          and "overlap:" in s, s)
    hs = os.path.join(d, "logs", "mlc-host5s.txt")
    check("the host sampler wrote samples", os.path.isfile(hs) and sum(1 for _ in open(hs)) >= 1, hs)
    check("exit 0 when every lane did", p.returncode == 0, (p.returncode, p.stdout[-200:], p.stderr[-200:]))

    # negative control: lane 3 starts 15 s late, lane 2 exits 3
    clear()
    open(os.path.join(trees[2], "want-delay"), "w").write("15\n")
    open(os.path.join(trees[1], "want-exit"), "w").write("3\n")
    p2 = subprocess.run(["bash", ml, "mlc2", "1"] + roots, capture_output=True, text=True, env=env)
    w2 = windows(trees)
    at_once2, ov2 = judge(w2)
    check("negative control: a lane 15 s late is judged not started at once", not at_once2, w2)
    check("negative control: and too little overlap (%.0f %%)" % (100 * ov2), ov2 < MIN_OVERLAP, w2)
    s2 = open(os.path.join(d, "logs", "mlc2-multi.txt")).read() if os.path.isfile(os.path.join(d, "logs", "mlc2-multi.txt")) else ""
    check("negative control: a lane exiting 3 makes the script exit non-zero, the summary names it",
          p2.returncode != 0 and "lane 2" in s2 and "exit 3" in s2, (p2.returncode, s2))
    clear()
    p3 = subprocess.run(["bash", ml, "mlc3", "1", roots[0]], capture_output=True, text=True, env=env)
    check("one tree only is refused", p3.returncode == 2 and "two or more trees" in p3.stdout, p3.stdout)
    p4 = subprocess.run(["bash", ml, "mlc4", "1", roots[0], d], capture_output=True, text=True, env=env)
    check("a tree without lane/ is refused", p4.returncode == 2 and "no lane/lib.sh" in p4.stdout, p4.stdout)

    # --full <image> <tb> <split base> <prefix> <trees>: lane k gets its own tree's <split base>-lane<k>.json and the
    # run id <prefix>-l<k>; the lane command is "bash lane/full_gated.sh <image> <tb>" (faked here)
    clear()
    fake2 = os.path.join(d, "fake_full.sh")
    with open(fake2, "w") as f:
        f.write('#!/bin/bash\n. lane/lib.sh; echo "img=$1 tb=$2 list=$3 run=$4 multi=$G7250_MULTI_LANE $(lanecfg | tr " " _)'
                ' tree=$PWD" > fake-ran.txt\n')
    os.chmod(fake2, 0o755)
    for t in trees:
        os.makedirs(os.path.join(t, ".private", "split"), exist_ok=True)
        for k in range(1, 4):
            open(os.path.join(t, ".private", "split", "s-lane%d.json" % k), "w").write("{}")
        open(os.path.join(t, ".private", "split", "s-manifest.json"), "w").write("{}")
    envf = dict(env, G7250_MULTI_LANE_CMD="bash %s fw-x tb1" % fake2)
    p5 = subprocess.run(["bash", ml, "--full", "fw-x", "tb1", ".private/split/s", "mlf"] + roots, capture_output=True, text=True, env=envf)
    ran5 = [open(os.path.join(t, "fake-ran.txt")).read().split() if os.path.isfile(os.path.join(t, "fake-ran.txt")) else [] for t in trees]
    want5 = [["img=fw-x", "tb=tb1", "list=.private/split/s-lane%d.json" % k, "run=mlf-l%d" % k, "multi=%d/3" % k,
              "gate_%d_port_base_%d" % (10 + k, (10000, 17500, 25000)[k - 1])] for k in (1, 2, 3)]
    check("--full: lane k runs the full command with its own tree's <split base>-lane<k>.json and run id <prefix>-l<k>",
          p5.returncode == 0 and [r[:6] for r in ran5] == want5, (p5.returncode, ran5, p5.stdout[-300:]))
    check("--full: each in its own tree", all(r and os.path.realpath(r[-1][5:]) == os.path.realpath(t) for r, t in zip(ran5, trees)), ran5)
    clear()
    os.remove(os.path.join(trees[1], ".private", "split", "s-lane2.json"))
    p6 = subprocess.run(["bash", ml, "--full", "fw-x", "tb1", ".private/split/s", "mlf2"] + roots, capture_output=True, text=True, env=envf)
    check("--full: a tree without its lane's list is refused before any lane starts",
          p6.returncode == 2 and "lane 2: no .private/split/s-lane2.json" in p6.stdout
          and not any(os.path.isfile(os.path.join(t, "fake-ran.txt")) for t in trees), (p6.returncode, p6.stdout))
    open(os.path.join(trees[1], ".private", "split", "s-lane2.json"), "w").write("{}")
    envr = {k: v for k, v in env.items() if k != "G7250_MULTI_LANE_CMD"}
    p7 = subprocess.run(["bash", ml, "--full", "fw-x", "tb1", ".private/split/s", "mlf3"] + roots, capture_output=True, text=True, env=envr)
    check("--full: a tree without the bench extract .private/tb-<tb> is refused before any lane starts",
          p7.returncode == 2 and "lane 1: no bench extract .private/tb-tb1" in p7.stdout, (p7.returncode, p7.stdout))
    p8 = subprocess.run(["bash", ml, "--full", "fw-x", "tb1", ".private/split/s", "mlf4", roots[0]], capture_output=True, text=True, env=envf)
    check("--full: one tree only is refused", p8.returncode == 2 and "two or more trees" in p8.stdout, p8.stdout)

    # relative logs (no G7250_LANE_LOGS: each tree's default .private/reg-timer) and lane 1 ending last: the summary
    # must give each lane its own end and wall (fw-de0c2e0-9490-s4 on 7660c83: lanes 2 to 4 got lane 1's end, since
    # their .end files landed in their own trees and the caller fell back to the wait, which goes in lane order)
    clear()
    fake3 = os.path.join(d, "fake_ends.sh")
    with open(fake3, "w") as f:
        f.write('#!/bin/bash\ns=$(date +%s)\nsleep $(cat want-run)\necho "start=$s end=$(date +%s)" > fake-ran.txt\n')
    os.chmod(fake3, 0o755)
    runs = (12, 3, 3)
    for t, r in zip(trees, runs):
        open(os.path.join(t, "want-run"), "w").write("%d\n" % r)
    envl = {k: v for k, v in env.items() if k != "G7250_LANE_LOGS"}
    envl["G7250_MULTI_LANE_CMD"] = fake3
    p9 = subprocess.run(["bash", ml, "mle", "1"] + roots, capture_output=True, text=True, env=envl)
    s9p = os.path.join(trees[0], ".private", "reg-timer", "mle-multi.txt")
    s9 = open(s9p).read() if os.path.isfile(s9p) else ""
    walls = {}
    for l in s9.split("\n"):
        if l.startswith("lane ") and " wall " in l:
            m, sec = l.split(" wall ")[1].split(",")[0].rstrip("s").split("m")
            walls[int(l.split(":")[0][5:])] = int(m) * 60 + int(sec)
    own = [w[1] - w[0] if w else None for w in windows(trees)]
    check("relative logs, lane 1 ending last: the summary gives each lane its own wall (own %s, summary %s)" % (own, walls),
          p9.returncode == 0 and len(walls) == 3 and all(o is not None and abs(walls[k] - o) <= 2 for k, o in zip((1, 2, 3), own)),
          (p9.returncode, s9, p9.stdout[-300:]))
    for t in trees:
        os.remove(os.path.join(t, "want-run"))
print("multi_lane_check: %s" % ("ok" if ok else "FAIL"))
sys.exit(0 if ok else 1)
