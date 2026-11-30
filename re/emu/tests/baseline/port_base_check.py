#!/usr/bin/env python3
"""Port bases per lane (2026-11-29: up to 4 lanes per host; 2026-11-30: up to 8), no emulator. Holds when:
- eight bases, the first four 10000, 17500, 25000, 32500 in that order (a runner without a lane base takes 10000
  first, as before); the first four's spans (B + 1024 .. B + 8299) don't overlap;
- every base's used ports (benchnet.base_ports: what a Bridge binds and the host ranges) are disjoint from every other
  base's, lie above 11000 and below 41024 (the format doc's example ports) and below 49152 (macOS's ephemeral ports),
  and are clear of the reference model's default ports (base 20000: spec ports, control 27290, hosts 29000-29199);
- the item-17 instance (the emulated radio for ctl: base 32500 on m6cmini, whose lanes take 10000, 17500 and 25000) uses one of
  the bases, so it overlaps no lane on another base;
- eight Bridges at once in one process (no lane base set) take the eight bases, one each, and a ninth finds none;
- with G7250_LANE_PORT_BASE set, a Bridge takes exactly that base, and fails by name when another holds it;
- a value that is not one of the bases is refused by name;
- (2026-11-30) out of open files is named as such, not as a port in use: with RLIMIT_NOFILE lowered so that a Bridge
  cannot open its sockets, the Bridge fails with "out of open files", and the limit is put back. The check holds eight
  Bridges in one process, so it first raises its own soft limit to at least 4096 (an rgate job on m5cmini starts
  with 256, which eight Bridges exceed; a lane runs one Bridge per process).

  python3 tests/baseline/port_base_check.py
"""
import os
import resource
import sys
import tempfile

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "harness", "g7250emu"))
import benchnet  # noqa: E402

ENV = benchnet.LANE_PORT_ENV
out, ok = [], True


def check(name, c, detail=""):
    global ok
    ok &= bool(c)
    print("%s %s%s" % ("ok  " if c else "FAIL", name, "" if c else " | %s" % (detail,)))


soft, hard = resource.getrlimit(resource.RLIMIT_NOFILE)
if soft != resource.RLIM_INFINITY and soft < 4096:
    resource.setrlimit(resource.RLIMIT_NOFILE, (4096 if hard == resource.RLIM_INFINITY else min(4096, hard), hard))
    print("note: RLIMIT_NOFILE soft raised from %d to %d for this check" % (soft, resource.getrlimit(resource.RLIMIT_NOFILE)[0]))
if not os.environ.get("G7250_MULTI_LANE"):
    os.environ.pop(ENV, None)
B = benchnet.PORT_BASES
check("eight bases, the first four as before", len(B) == 8 and B[:4] == (10000, 17500, 25000, 32500), B)
spans = sorted((b + benchnet.CONNECT_OFF + 1024, b + benchnet.HOST_OFF + 299) for b in B[:4])
check("the first four's spans don't overlap", all(spans[i][1] < spans[i + 1][0] for i in range(len(spans) - 1)), spans)
used = {b: benchnet.base_ports(b) for b in B}
clash = [(a, b, sorted(used[a] & used[b])[:3]) for i, a in enumerate(B) for b in B[i + 1:] if used[a] & used[b]]
check("every base's used ports are disjoint from every other base's (%d pairs)" % (len(B) * (len(B) - 1) // 2), not clash, clash)
check("every used port above 11000, below 41024 and below 49152",
      all(min(u) > 11000 and max(u) < 41024 for u in used.values()), {b: (min(u), max(u)) for b, u in used.items()})
MODEL = set(20000 + p for p in benchnet.SPEC_PORTS) | {27290} | set(range(29000, 29200))
check("clear of the reference model's default ports (base 20000)", not any(u & MODEL for u in used.values()),
      {b: sorted(u & MODEL)[:3] for b, u in used.items() if u & MODEL})
# the highest spec port at the highest offset stays inside the span
top = max(benchnet.SPEC_PORTS) + benchnet.FORMER_OFF
check("the spec ports at every offset stay inside B + 1024 .. B + 8299", top < benchnet.HOST_OFF, top)
SERVE, M6_LANES = 32500, (10000, 17500, 25000)
check("the item-17 instance's base %d is a base, not one of m6cmini's lane bases %s" % (SERVE, M6_LANES),
      SERVE in B and SERVE not in M6_LANES and not any(used[SERVE] & used[b] for b in M6_LANES))

MULTI = os.environ.get("G7250_MULTI_LANE")
OWN = os.environ.get(ENV)
if MULTI:
    # one lane of several on this host (lane/multi_lane.sh): the other lanes' emulators hold their bases, so this
    # lane tests only its own base, never all of them at once (that would take the other lanes' bases)
    with tempfile.TemporaryDirectory() as d:
        own = int(OWN) if OWN else None
        check("in a multi-lane run (%s) the lane has its own base set" % MULTI, own in benchnet.PORT_BASES, OWN)
        if own in benchnet.PORT_BASES:
            x = benchnet.Bridge(os.path.join(d, "o1.pcapng"))
            check("the lane's own base is taken", x.base == own, x.base)
            try:
                y = benchnet.Bridge(os.path.join(d, "o2.pcapng"))
                y.close()
                check("its base held: a second Bridge fails by name", False, "it got %s" % y.base)
            except RuntimeError as e:
                check("its base held: a second Bridge fails by name", "port base %d is in use" % own in str(e), e)
            x.close()
        os.environ[ENV] = "12345"
        try:
            z = benchnet.Bridge(os.path.join(d, "o3.pcapng"))
            z.close()
            check("an invalid value is refused", False, z.base)
        except RuntimeError as e:
            check("an invalid value is refused", "not one of the lane port bases" in str(e), e)
        if OWN:
            os.environ[ENV] = OWN
    print("port_base_check: %s (multi-lane %s: the bases at once not tested beside other lanes)" % ("ok" if ok else "FAIL", MULTI))
    sys.exit(0 if ok else 1)

with tempfile.TemporaryDirectory() as d:
    # out of open files: named, not "in use" (a lowered soft limit, a few files above what this process holds)
    lim = resource.getrlimit(resource.RLIMIT_NOFILE)
    resource.setrlimit(resource.RLIMIT_NOFILE, (len(os.listdir("/dev/fd")) + 6, lim[1]))
    try:
        y = benchnet.Bridge(os.path.join(d, "f.pcapng"))
        y.close()
        check("out of open files: named, not a port in use", False, "a Bridge on base %s" % y.base)
    except RuntimeError as e:
        check("out of open files: named, not a port in use", "out of open files" in str(e) and "in use" not in str(e).split(";")[0], e)
    except OSError as e:
        check("out of open files: named, not a port in use", False, "a bare %r" % e)
    finally:
        resource.setrlimit(resource.RLIMIT_NOFILE, lim)
    check("the limit put back", resource.getrlimit(resource.RLIMIT_NOFILE) == lim)
    held = []
    try:
        for i in range(len(benchnet.PORT_BASES)):
            held.append(benchnet.Bridge(os.path.join(d, "n%d.pcapng" % i)))
        check("eight Bridges at once take the eight bases", sorted(b.base for b in held) == sorted(benchnet.PORT_BASES),
              [b.base for b in held])
        try:
            extra = benchnet.Bridge(os.path.join(d, "n9.pcapng"))
            extra.close()
            check("a ninth Bridge finds no free base", False, "it got %s" % extra.base)
        except RuntimeError as e:
            check("a ninth Bridge finds no free base", "no free local port base" in str(e), e)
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
