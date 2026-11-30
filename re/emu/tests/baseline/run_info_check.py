#!/usr/bin/env python3
"""lane/run_info.py without an emulator (2026-11-30). With a bench extract made from git (the newest tb commit in this
clone that has testbench/testbench, archived from the repo root into a temporary folder), it writes run-info.json for
fake run ids and holds when:
- the bench commit is the full id, the extract is "as git" (every file's blob id), the emulator commit is this tree's
  HEAD, and the image folder, list, lane gate and port base are as given;
- negative controls: one file changed, one removed, one added, and an empty extract (what the old tb_extract.sh made
  from re/emu) are each "NOT as git", with the file named; a commit not in the clone is "NOT as git" too;
- --show prints the line, and a run without run-info.json says so.
The fake runs (.private/product-runs/runinfocheck-<pid>-*) are removed at the end. Skips (exit 0, named) without a
tb commit in the clone.

  python3 tests/baseline/run_info_check.py
"""
import json
import os
import shutil
import subprocess
import sys
import tempfile

E = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
os.chdir(E)
ok = True
tag = "runinfocheck-%d" % os.getpid()


def check(name, c, detail=""):
    global ok
    ok &= bool(c)
    print("%s %s%s" % ("ok  " if c else "FAIL", name, "" if c else " | %s" % str(detail)[:400]))


def git(*a):
    return subprocess.run(["git"] + list(a), capture_output=True, text=True).stdout.strip()


top = git("rev-parse", "--show-toplevel")
tb = None
for ref in ("origin/tb/v1.1", "tb/v1.1"):
    c = git("rev-parse", "--verify", "--quiet", ref)
    if c and git("-C", top, "cat-file", "-t", "%s:testbench/testbench/__init__.py" % c) == "blob":
        tb = c
        break
if not tb:
    print("run_info_check: SKIP (no tb/v1.1 commit with testbench/testbench in this clone)")
    sys.exit(0)

made = []


def run(name, extract, tbc=None):
    rid = "%s-%s" % (tag, name)
    made.append(os.path.join(".private", "product-runs", rid))
    env = dict(os.environ, G7250_LANE_GATE="16", G7250_LANE_PORT_BASE="17500", G7250_MULTI_LANE="2/4")
    p = subprocess.run(["python3", "lane/run_info.py", rid, "fw-x", tbc or tb[:7], "lane/README.md", "0", "1795000000", extract],
                       capture_output=True, text=True, env=env)
    f = os.path.join(".private", "product-runs", rid, "run-info.json")
    return p, (json.load(open(f)) if os.path.isfile(f) else {})


with tempfile.TemporaryDirectory() as d:
    x = os.path.join(d, "tb")
    os.makedirs(x)
    a = subprocess.Popen(["git", "-C", top, "archive", "--prefix=testbench/", "%s:testbench" % tb], stdout=subprocess.PIPE)
    subprocess.run(["tar", "-x", "-C", x], stdin=a.stdout, check=True)
    a.wait()
    ext = os.path.join(x, "testbench")
    try:
        p, i = run("good", ext)
        b, e = i.get("bench", {}), i.get("emulator", {})
        check("the bench commit is the full id and the extract is as git (%s files)" % b.get("files_git"),
              b.get("commit") == tb and b.get("extract_matches_git") is True and b.get("files_git") == b.get("files_extract") > 0, b)
        check("the emulator commit is this tree's HEAD", e.get("commit") == git("rev-parse", "HEAD"), e)
        check("the image folder, list, gate, port base and multi-lane are as given",
              i.get("image", {}).get("folder") == "fw-x" and i.get("list", {}).get("path") == "lane/README.md"
              and i.get("lane") == {"gate": "16", "port_base": "17500", "multi_lane": "2/4", "no_fixed_ports": False}, i.get("lane"))
        check("the line says 'as git'", "extract as git" in p.stdout and tb[:7] in p.stdout, p.stdout)
        q = subprocess.run(["python3", "lane/run_info.py", "--show", "%s-good" % tag], capture_output=True, text=True)
        check("--show prints the same line", q.stdout.strip() == p.stdout.strip(), (q.stdout, p.stdout))
        q = subprocess.run(["python3", "lane/run_info.py", "--show", "%s-none" % tag], capture_output=True, text=True)
        check("--show of a run without run-info.json says so", "none (a run before" in q.stdout, q.stdout)

        f = os.path.join(ext, "README.md")
        keep = open(f).read()
        open(f, "a").write("\nchanged\n")
        p, i = run("changed", ext)
        check("negative control: a changed file is NOT as git, named",
              i["bench"]["extract_matches_git"] is False and "README.md" in i["bench"]["differ"] and "NOT as git" in p.stdout, i["bench"])
        open(f, "w").write(keep)
        os.rename(f, f + ".away")
        p, i = run("missing", ext)
        check("negative control: a missing file is NOT as git, named",
              i["bench"]["extract_matches_git"] is False and "README.md" in i["bench"]["missing"], i["bench"])
        os.rename(f + ".away", f)
        open(os.path.join(ext, "extra.py"), "w").write("x = 1\n")
        p, i = run("extra", ext)
        check("negative control: an extra file is NOT as git, named",
              i["bench"]["extract_matches_git"] is False and "extra.py" in i["bench"]["extra"], i["bench"])
        os.remove(os.path.join(ext, "extra.py"))
        empty = os.path.join(d, "empty", "testbench")
        os.makedirs(empty)
        p, i = run("empty", empty)
        check("negative control: an empty extract (the old tb_extract.sh from re/emu) is NOT as git",
              i["bench"]["extract_matches_git"] is False and i["bench"]["files_extract"] == 0, i["bench"])
        p, i = run("nocommit", ext, "0" * 40)
        check("negative control: a tb commit not in the clone is NOT as git", i["bench"]["extract_matches_git"] is False, i["bench"])
        p, i = run("again", ext)
        check("the restored extract is as git again", i["bench"]["extract_matches_git"] is True, i["bench"])
    finally:
        for m in made:
            if os.path.isdir(m):
                shutil.rmtree(m)
print("run_info_check: %s" % ("ok" if ok else "FAIL"))
sys.exit(0 if ok else 1)
