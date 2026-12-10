#!/usr/bin/env python3
"""The CH394 model's runner logs (net-log.jsonl, and eth-log.jsonl the same day) keep their head and tail (2026-12-09;
the flood tests filled the old flat cap of 200000 entries and lost every later datagram). In Renode, the CH394 model
alone (no bridge, no network, the processor halted; skipped without the pinned Renode).
Holds when, with the caps set small (RunHead 3, RunTail 4):
- below the head cap a read gives every entry, dropped 0, no gap entry;
- past both caps a read gives the first 3 entries, one entry of dir "gap" with dropped 3, then the last 4 entries in
  order; the page's dropped is 3 and its count 8;
- reading from an index past the head gives the rest from there;
- the defaults are 100000 and 100000;
- the eth.log runner log (EthRunFill, EthRunRead) behaves the same with the same caps.

  python3 tests/baseline/runlog_cap_check.py
"""
import json
import os
import subprocess
import sys
import tempfile

E = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
os.chdir(E)
ok = True


def check(name, c, detail=""):
    global ok
    ok &= bool(c)
    print("%s %s%s" % ("ok  " if c else "FAIL", name, "" if c else " | %s" % (str(detail)[:400],)))


RN = os.path.join(E, "tools", "renode-1.17.0", "Renode.app", "Contents", "MacOS", "renode")
if not os.path.isfile(RN):
    print("runlog_cap_check: SKIP (no pinned Renode at tools/renode-1.17.0)")
    sys.exit(0)

C = "sysbus.spi6.ch394"
lines = ['mach create "main"', "machine LoadPlatformDescription @platforms/g7250_main.repl",
         "i @models/csharp/G7250Ch394.cs", "machine LoadPlatformDescription @platforms/g7250_main_spi6_ch394.repl",
         "cpu IsHalted true",
         'echo "MARK defaults"', "%s RunHead" % C, "%s RunTail" % C,
         "%s RunHead 3" % C, "%s RunTail 4" % C,
         "%s RunLogFill 2" % C, 'echo "MARK below"', "%s RunLogRead 0" % C,
         "%s RunLogFill 8" % C, 'echo "MARK past"', "%s RunLogRead 0" % C,
         'echo "MARK from5"', "%s RunLogRead 5" % C,
         "%s EthRunFill 2" % C, 'echo "MARK ethbelow"', "%s EthRunRead 0" % C,
         "%s EthRunFill 8" % C, 'echo "MARK ethpast"', "%s EthRunRead 0" % C, "quit", ""]
with tempfile.TemporaryDirectory() as d:
    p = os.path.join(d, "s.resc")
    open(p, "w").write("\n".join(lines))
    try:
        out = subprocess.run([RN, "--disable-xwt", "--console", "-e", "path add @%s" % E, "-e", "include @%s" % p],
                             stdin=subprocess.DEVNULL, capture_output=True, text=True, timeout=180).stdout
    except subprocess.TimeoutExpired:
        out = ""
ls = [x.strip() for x in out.split("\n")]


def after(mark, n=4):
    for i, x in enumerate(ls):
        if x == "MARK " + mark:
            return ls[i + 1:i + 1 + n]
    return []


def page(mark):
    for x in after(mark, 6):
        if x.startswith("{") and '"entries"' in x:
            try:
                return json.loads(x)
            except ValueError:
                return None
    return None


def num(x):
    try:
        return int(x, 0)    # the monitor prints an int property in hex (0x000186A0)
    except ValueError:
        return None


dv = [num(x) for x in after("defaults", 6) if num(x) is not None]
check("defaults: RunHead 100000, RunTail 100000", dv[:2] == [100000, 100000], after("defaults", 6))
b = page("below")
check("below the head cap: both entries, dropped 0, no gap",
      b is not None and b["count"] == 2 and b["dropped"] == 0 and [e["dir"] for e in b["entries"]] == ["fill", "fill"], b)
q = page("past")
want = [("fill", 0), ("fill", 1), ("fill", 0), ("gap", None), ("fill", 4), ("fill", 5), ("fill", 6), ("fill", 7)]
got = [(e.get("dir"), e.get("n")) for e in (q or {}).get("entries", [])]
check("past both caps: head 3, one gap entry, the last 4 in order", got == want, got)
g = [e for e in (q or {}).get("entries", []) if e.get("dir") == "gap"]
check("the gap entry says dropped 3", len(g) == 1 and g[0].get("dropped") == 3, g)
check("the page: count 8, dropped 3", q is not None and q["count"] == 8 and q["dropped"] == 3, q and {k: q[k] for k in ("count", "dropped")})
f = page("from5")
check("from index 5: the last three", f is not None and [(e.get("dir"), e.get("n")) for e in f["entries"]] == want[5:], f)
eb = page("ethbelow")
check("eth.log runner log below the head cap: both entries, no gap",
      eb is not None and eb["count"] == 2 and eb["dropped"] == 0 and [e["dir"] for e in eb["entries"]] == ["fill", "fill"], eb)
ep = page("ethpast")
eg = [(e.get("dir"), e.get("n")) for e in (ep or {}).get("entries", [])]
check("eth.log runner log past both caps: head 3, one gap entry (dropped 3), the last 4 in order",
      eg == want and ep["dropped"] == 3 and [e for e in ep["entries"] if e.get("dir") == "gap"][0].get("dropped") == 3, eg)
print("runlog_cap_check: %s" % ("ok" if ok else "FAIL"))
sys.exit(0 if ok else 1)
