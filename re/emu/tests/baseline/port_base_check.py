#!/usr/bin/env python3
"""Port bases per lane (2026-11-29: up to 4 lanes per host), no emulator. Holds when:
- the four bases' spans (B + 1024 .. B + 8299) don't overlap, lie above 11000 and below 41024 (the format doc's
  example ports) and below 49152 (macOS's ephemeral ports);
- four Bridges at once in one process (no lane base set) take the four bases, one each, and a fifth finds none;
- with G7250_LANE_PORT_BASE set, a Bridge takes exactly that base, and fails by name when another holds it;
- a value that is not one of the bases is refused by name.

  python3 tests/baseline/port_base_check.py
"""
import os
import sys
import tempfile

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "harness", "g7250emu"))
import benchnet  # noqa: E402

ENV = benchnet.LANE_PORT_ENV
os.environ.pop(ENV, None)
out, ok = [], True


def check(name, c, detail=""):
    global ok
    ok &= bool(c)
    print("%s %s%s" % ("ok  " if c else "FAIL", name, "" if c else " | %s" % detail))


spans = sorted((b + benchnet.CONNECT_OFF + 1024, b + benchnet.HOST_OFF + 299) for b in benchnet.PORT_BASES)
check("four bases", len(benchnet.PORT_BASES) == 4, benchnet.PORT_BASES)
check("the spans don't overlap", all(spans[i][1] < spans[i + 1][0] for i in range(len(spans) - 1)), spans)
check("every span above 11000, below 41024 and below 49152",
      all(lo > 11000 and hi < 41024 and hi < 49152 for lo, hi in spans), spans)
# the highest spec port at the highest offset stays inside the span
top = max(benchnet.SPEC_PORTS) + benchnet.FORMER_OFF
check("the spec ports at every offset stay inside B + 1024 .. B + 8299", top < benchnet.HOST_OFF, top)

with tempfile.TemporaryDirectory() as d:
    held = []
    try:
        for i in range(4):
            held.append(benchnet.Bridge(os.path.join(d, "n%d.pcapng" % i)))
        check("four Bridges at once take the four bases", sorted(b.base for b in held) == sorted(benchnet.PORT_BASES),
              [b.base for b in held])
        try:
            extra = benchnet.Bridge(os.path.join(d, "n5.pcapng"))
            extra.close()
            check("a fifth Bridge finds no free base", False, "it got %s" % extra.base)
        except RuntimeError as e:
            check("a fifth Bridge finds no free base", "no free local port base" in str(e), e)
        # pinned: the base another Bridge holds
        os.environ[ENV] = str(held[1].base)
        try:
            x = benchnet.Bridge(os.path.join(d, "p1.pcapng"))
            x.close()
            check("a pinned base that is held fails by name", False, "it got %s" % x.base)
        except RuntimeError as e:
            check("a pinned base that is held fails by name", "port base %d is in use" % held[1].base in str(e), e)
        # pinned: a free one
        b2 = held.pop(2)
        want = b2.base
        b2.close()
        os.environ[ENV] = str(want)
        x = benchnet.Bridge(os.path.join(d, "p2.pcapng"))
        check("a pinned base that is free is taken, and only it", x.base == want, x.base)
        held.append(x)
        # an invalid value
        for v in ("12345", "abc"):
            os.environ[ENV] = v
            try:
                y = benchnet.Bridge(os.path.join(d, "p3.pcapng"))
                y.close()
                check("%s=%s is refused" % (ENV, v), False, "it got %s" % y.base)
            except RuntimeError as e:
                check("%s=%s is refused" % (ENV, v), "not one of the lane port bases" in str(e), e)
    finally:
        os.environ.pop(ENV, None)
        for b in held:
            b.close()
print("port_base_check: %s" % ("ok" if ok else "FAIL"))
sys.exit(0 if ok else 1)
