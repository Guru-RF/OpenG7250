"""setup_fail_check.py (2026-12-14, the coordinator, after the 5a33f2a7 count): a row whose setup fails frees its
ports at once. The count's image folder had a BUILD.txt line the runner refused ("build_prf3: none", before it was
accepted); the refusal came after the row's bridge had bound the lane's port base, the bridge stayed bound, and every
later row of the lane waited 900 s for its own base and failed. Here, with a pinned base and a short span wait:
  1. a Boot whose image folder has a refused BUILD.txt line (build_prf3: bad) raises, naming the cause;
  2. a Bridge right after it claims the same pinned base at once (no wait), so the next row runs;
  3. "build_prf3: none" is accepted (emulator.build_prf3 "none").
No emulator: the refusal comes before Renode starts. m1_smoke step [2zx]."""
import os
import sys
import tempfile
import time

E = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
sys.path.insert(0, os.path.join(E, "harness"))
BASE = 28250
os.environ["G7250_LANE_PORT_BASE"] = str(BASE)
os.environ["G7250_SPAN_WAIT_TEST_S"] = "3"
os.environ["G7250_NO_FIXED_PORTS"] = "1"
from g7250emu import benchnet, testlist_run  # noqa: E402

bad = []


def check(what, ok, detail=""):
    print("  %s %s (%s)" % ("ok  " if ok else "FAIL", what, str(detail)[:300]))
    if not ok:
        bad.append(what)


if not benchnet.base_free(BASE):
    print("setup_fail_check: port base %d is in use here: not run" % BASE)
    sys.exit(2)
with tempfile.TemporaryDirectory() as td:
    img = os.path.join(td, "img")
    os.makedirs(img)
    open(os.path.join(img, "BUILD.txt"), "w").write("build_prf3: bad\n")
    elf = os.path.join(img, "g7250.elf")
    open(elf, "wb").close()
    err = None
    try:
        testlist_run.Boot(None, elf, os.path.join(td, "row1"), "standin")
    except Exception as ex:  # noqa: BLE001
        err = str(ex)
    check("a refused BUILD.txt line: the row's setup fails, naming the cause", err is not None and "build_prf3" in err, err)
    t0 = time.monotonic()
    try:
        b = benchnet.Bridge(os.path.join(td, "x.pcapng"))
    except RuntimeError as ex:
        b = None
        check("the next row's bridge claims the same pinned base at once (no span wait)", False, ex)
    if b is not None:
        try:
            check("the next row's bridge claims the same pinned base at once (no span wait)",
                  b.base == BASE and b.span_waited_s == 0.0 and time.monotonic() - t0 < 2.0, (b.base, b.span_waited_s))
        finally:
            b.close()
    check("the base is free again after that bridge closes", benchnet.base_free(BASE))
    open(os.path.join(img, "BUILD.txt"), "w").write("build_prf3: none\n")
    check('"build_prf3: none" is accepted: emulator.build_prf3 "none"', benchnet.build_prf3(img) == "none", benchnet.build_prf3(img))
print("setup_fail_check: %s" % ("ALL PASS" if not bad else "FAIL: " + "; ".join(bad)))
sys.exit(1 if bad else 0)
