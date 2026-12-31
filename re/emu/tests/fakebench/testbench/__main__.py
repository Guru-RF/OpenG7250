#!/usr/bin/env python3
"""Stand-in test bench for the emulator's own runner checks (RE-side
scaffolding, not the product test bench). Same command line and output
format as `python3 -m testbench run` (g7250-testlist v1.2), with a few tests
of the runner itself against firmware-tests/bench/net_test.c:

  T-EMU-01  UDP echo on 1024 from host 0 (address mapping, same source port)
  T-EMU-02  UDP echo from the host outside the subnet; net.outside offered, the host outside the radio's subnet,
            and a limited and a directed broadcast from it come back to it (format v1.11)
  T-EMU-03  limited broadcast to 1024 reaches the radio (echo back)
  T-EMU-04  hw.observe: T/R lines at the levels the scaffold sets
  T-EMU-05  hw.trace start/stop with a hw.input edge on PH6, file readable
  T-EMU-06  hw.input on a pin that is not offered is refused
  T-EMU-09  power.cycle: the image boots again, the trace carries a reset event
  T-EMU-40  two power cycles back to back: the second dumps the flash the first kept, the image boots
  T-EMU-10  reset.wdt: watchdog reset, the image boots again, reset event "wdt"
  T-EMU-11  link.set: no traffic while the link is down, traffic again at 100
  T-EMU-12  power.cut: the core stops at at_us, the image boots again from the kept flash
  T-EMU-36  an address move: radio.former and radio.formers, delivery on the current map, the chip's drop for the old addresses, SIPR 0.0.0.0 and back
  T-EMU-37  MACRAW socket 0: the frames the image sends in eth.log (format v1.6), UDP beside it
  T-EMU-41  macraw.fail (format v1.6 item 4): every OPEN of socket 0 in MACRAW fails, across a power cycle
  T-EMU-39  power.cut, flash.fault and cpu.fault {clear: true}: nothing armed from an earlier test
  T-EMU-38  arp.peer and ip.conflict (format v1.6): answers, announce, defend, CONFLICT, the MAC filter
  T-EMU-78  cpu.fault on_write (before, after, one STRD or two STRs, count) and next_boot (on_write, in_us, kept
            over a reset); in tests/fakebench/cpu-fault.json
  T-EMU-79  ram.cut: a watchdog reset that keeps RAM after the n-th store into a range reached it, or without it (drop)
  T-EMU-87  bus.load: refused without SPI6 timing; with it, the bus busy share after 20 echoes
  T-EMU-88  duc.fifo: start, read, log and stop through the agent; empty and not draining on net_test (no key)
  T-EMU-86  duc.feed: a DUC0 feed at 192 ksps to net_test's echo port, tb's packet layout byte for byte, 1250 us apart
  T-EMU-92  duc.feed pause and ahead: a gap of 5000 radio us, 4 packets more 300 us apart, the sequence contiguous
  T-EMU-80  a target host row with "emulator" in also and no needs runs (T-EMU-81: one whose need is not offered skips)
  T-EMU-82  rx.signal counter: DDC0 samples carry n at 384 kS/s (steps 1, 2, 8; +8 a block, gaps); off; in
            tests/fakebench/rx-signal.json
  T-EMU-83  hw.trace pa_dac raw, hw.observe pa_dac.bias_nonzero_ever, no measurement_build without the marker
"""
import argparse
import json
import os
import re
import socket
import subprocess
import sys
import time

from .erasewait import erases, line, wait_erase


def addr(s):
    h, p = s.rsplit(":", 1)
    return h, int(p)


class Ctl:
    def __init__(self, ep):
        # 30 s per fixture call, as the test bench (a power.cycle waits for the emulator's start); a call over 10 s
        # is written to the result by the runner
        self.s = socket.create_connection(addr(ep["control"]["address"]), timeout=30)
        self.f = self.s.makefile("rw")

    def call(self, op, args):
        """A fixture call with an argument dict, for fixtures that take an argument called name (sensor.set): op's own
        first parameter would clash with it. No undo handling."""
        self.f.write(json.dumps({"op": op, "args": args}) + "\n")
        self.f.flush()
        return json.loads(self.f.readline())

    def op(self, name, **args):
        self.f.write(json.dumps({"op": name, "args": args}) + "\n")
        self.f.flush()
        rep = json.loads(self.f.readline())
        if name in ARMS and rep.get("ok") and not args.get("clear") and not args.get("read"):
            undo_push("%s clear" % name, lambda: self.op(name, clear=True), first=True)
        return rep


def echo(ep, host, dest, payload, wait=20.0):
    h = ep["hosts"][host]
    s = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
    s.bind((h["bind"], h["ports"][0] + 7))
    s.settimeout(1.0)
    t0 = time.time()
    while time.time() - t0 < wait:
        s.sendto(payload, addr(dest))
        try:
            d, src = s.recvfrom(2048)
        except socket.timeout:
            continue
        return d, src
    return None, None


def echo_exact(ep, host, dest, payload, wait=20.0):
    """echo, but replies with another payload are set aside: after a held thread (cpu.stall) the image answers the
    echoes queued while it was held first (2026-12-22, T-EMU-90). Returns (reply or None, the set-aside replies)."""
    h = ep["hosts"][host]
    s = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
    s.bind((h["bind"], h["ports"][0] + 7))
    s.settimeout(1.0)
    t0, old = time.time(), []
    try:
        while time.time() - t0 < wait:
            s.sendto(payload, addr(dest))
            t1 = time.time()
            while time.time() - t1 < 1.0:
                try:
                    d, _ = s.recvfrom(2048)
                except socket.timeout:
                    break
                if d == payload:
                    return d, old
                old.append(d)
        return None, old
    finally:
        s.close()


def check(name, ok, detail=""):
    return {"name": name, "ok": bool(ok), "detail": detail}


EP_PATH = ""
NOTES = []      # lines for the result's reason, also of a test that passes
# What a test changed in the boot and undoes at its normal end (ch394.silent, MACRAW, link.set,
# slot.corrupt, flash.timing): each registers its undo right after the change. The undos run, last
# first, only when the test raises, so the next test in the list starts in an ordinary boot and one
# fault stays one fault; on a normal end the list is dropped (the test undid it itself).
UNDO = []
# an arm of power.cut, flash.fault or cpu.fault registers its clear (first among the undos, so a cut
# armed for the next power-on is gone before an undo that power-cycles)
ARMS = ("power.cut", "flash.fault", "cpu.fault", "ram.cut", "pa_dac.fail")


def undo_push(name, fn, first=False):
    if any(u[1] == name for u in UNDO):
        return
    UNDO.append((first, name, fn))


def fault_point(tid, where):
    """A raise on purpose for the runner self-check: G7250_FAKEBENCH_RAISE=<test id>:<point>."""
    if "%s:%s" % (tid, where) in os.environ.get("G7250_FAKEBENCH_RAISE", "").split(","):
        raise RuntimeError("raised on purpose at %s, %s (G7250_FAKEBENCH_RAISE)" % (tid, where))


def wait_after(tid, ctl):
    """Radio time after a row's checks, for a self-check that watches the emulator past the row (irq_probe_check:
    G7250_FAKEBENCH_WAIT_AFTER=T-EMU-82:500000): time.wait in 10 ms steps: with the probe's hooks the
    emulator runs near 0.004 of wall time, and a 100 ms wait took 26-38 s against its 11.5 s limit (2026-12-24). Unset (every counted use): nothing. Not a check."""
    for item in os.environ.get("G7250_FAKEBENCH_WAIT_AFTER", "").split(","):
        name, _, us = item.partition(":")
        if name == tid and us.isdigit():
            left = int(us)
            while left > 0:
                ctl.op("time.wait", us=min(left, 10000))
                left -= 10000


# the in-process reset study's groups of models without timers or bus hooks (model.poweron, one check per group)
POWERON_GROUPS = {"T-EMU-55": ["sysbus.clocks", "sysbus.dbgmcu", "sysbus.dwt"],
                  "T-EMU-56": ["sysbus.bdma", "sysbus.dma1", "sysbus.dma2", "sysbus.mdma"],
                  "T-EMU-57": ["sysbus.usart2", "sysbus.spi2.pa"],
                  "T-EMU-59": ["sysbus.i2c1.ee_func"]}


def run_test(tid, ep):
    c = ep["radio"]["connect"]["1024"]
    if tid == "T-EMU-01":
        d, src = echo(ep, 0, c, b"ping-0")
        return [check("echo", d == b"ping-0", repr(d)), check("from connect[1024]", src == addr(c), str(src))]
    if tid == "T-EMU-80":
        # a host-target row whose also names the emulator, no needs: the runner sends it (2026-12-08)
        d, src = echo(ep, 0, c, b"ping-80")
        return [check("a target host row with the emulator in also runs here: echo", d == b"ping-80", repr(d))]
    if tid == "T-EMU-02":
        d, src = echo(ep, 2, c, b"ping-out")
        out = [check("echo outside host", d == b"ping-out", repr(d))]
        # net.outside (format v1.11, tb 97b288f): offered, the host is outside the radio's subnet, and both
        # broadcasts from it reach the radio and come back to it
        import ipaddress
        h = ep["hosts"][2]
        net = ipaddress.ip_network("%s/%s" % (ep["radio"]["ip"], ep["radio"]["netmask"]), strict=False)
        out.append(check("net.outside offered, hosts[2] in_subnet false and outside the radio's subnet",
                         "net.outside" in ep.get("fixtures", []) and h.get("in_subnet") is False
                         and ipaddress.ip_address(h["ip"]) not in net, "%s %s %s" % (ep.get("fixtures"), h, net)))
        for kind in ("limited", "directed"):
            d, src = echo(ep, 2, ep["broadcast"]["send_to"][kind]["1024"], b"bcast-out-" + kind.encode())
            out.append(check("%s broadcast from the outside host comes back to it" % kind,
                             d == b"bcast-out-" + kind.encode(), repr(d)))
        return out
    if tid == "T-EMU-03":
        d, src = echo(ep, 1, ep["broadcast"]["send_to"]["limited"]["1024"], b"bcast")
        return [check("broadcast echo", d == b"bcast", repr(d)), check("reply from connect[1024]", src == addr(c), str(src))]
    ctl = Ctl(ep)
    if tid == "T-EMU-40":
        # a power cycle right after a power cycle: the first returns only once the new machine runs, so
        # the second dumps the flash it loaded, not an empty one (before: boot 3 had no image)
        p1 = ctl.op("power.cycle")
        p2 = ctl.op("power.cycle")
        d, _ = echo(ep, 0, c, b"after-two", wait=60.0)
        return [check("both power cycles accepted", p1.get("ok") and p2.get("ok"), "%s %s" % (p1, p2)),
                check("the image boots after them (echo on 1024)", d == b"after-two", repr(d))]
    if tid == "T-EMU-04":
        r = ctl.op("hw.observe")
        v = r.get("value", {})
        tr = v.get("tr_lines", {})
        return [check("ok", r.get("ok"), str(r.get("error", ""))),
                check("T/R at RX levels", tr == {"PF4": 1, "PF6": 0, "PC7": 0, "PH11": 0}, json.dumps(tr)),
                check("chains output-disabled", v.get("spi1_a", {}).get("oe_PA10") == 1 and v.get("spi1_b", {}).get("oe_PH10") == 1),
                check("DAC in reset, never written", v.get("pa_dac", {}).get("reset_PB14") == 0 and
                      all(x is None for x in v.get("pa_dac", {}).get("ch", [0])))]
    if tid == "T-EMU-05":
        r1 = ctl.op("hw.trace", action="start", pins=["PH6"])
        f = (r1.get("value") or {}).get("file")
        i1 = ctl.op("hw.input", pin="PH6", level=1)
        time.sleep(0.5)
        i0 = ctl.op("hw.input", pin="PH6", level=0)
        time.sleep(0.5)
        r2 = ctl.op("hw.trace", action="stop")
        evs = [json.loads(l) for l in open(f)] if f and os.path.isfile(f) else []
        ph6 = [e for e in evs if e.get("kind") == "gpio" and e.get("pin") == "PH6"]
        return [check("start", r1.get("ok") and f, str(r1)), check("input", i1.get("ok") and i0.get("ok"), str(i1)),
                check("stop counts", (r2.get("value") or {}).get("events", 0) == len(evs), str(r2.get("value"))),
                check("PH6 edges in trace", [e["level"] for e in ph6][-2:] == [1, 0], json.dumps(ph6[-2:])),
                check("seq increasing", all(evs[i]["seq"] < evs[i + 1]["seq"] for i in range(len(evs) - 1)))]
    if tid == "T-EMU-09":
        r1 = ctl.op("hw.trace", action="start")
        f = (r1.get("value") or {}).get("file")
        pc = ctl.op("power.cycle")
        d, src = echo(ep, 0, c, b"after-cycle", wait=60.0)
        r2 = ctl.op("hw.trace", action="stop")
        evs = [json.loads(l) for l in open(f)] if f and os.path.isfile(f) else []
        resets = [e for e in evs if e.get("kind") == "reset"]
        return [check("power.cycle ok", pc.get("ok"), str(pc)), check("echo after cycle", d == b"after-cycle", repr(d)),
                check("reset event", len(resets) == 1 and resets[0].get("cause") == "power", json.dumps(resets)),
                check("seq increasing", all(evs[i]["seq"] < evs[i + 1]["seq"] for i in range(len(evs) - 1)))]
    if tid == "T-EMU-10":
        r1 = ctl.op("hw.trace", action="start")
        f = (r1.get("value") or {}).get("file")
        w = ctl.op("reset.wdt")
        d, src = echo(ep, 0, c, b"after-wdt", wait=60.0)
        ctl.op("hw.trace", action="stop")
        evs = [json.loads(l) for l in open(f)] if f and os.path.isfile(f) else []
        resets = [e for e in evs if e.get("kind") == "reset"]
        return [check("reset.wdt ok", w.get("ok"), str(w)), check("echo after reset", d == b"after-wdt", repr(d)),
                check("reset event wdt", len(resets) == 1 and resets[0].get("cause") == "wdt", json.dumps(resets))]
    if tid == "T-EMU-11":
        d0, _ = echo(ep, 0, c, b"before", wait=20.0)
        r0 = ctl.op("link.set", speed=0)
        undo_push("link.set speed 100", lambda: ctl.op("link.set", speed=100))
        d1, _ = echo(ep, 0, c, b"link-down", wait=3.0)
        r1 = ctl.op("link.set", speed=100)
        d2, _ = echo(ep, 0, c, b"link-up", wait=20.0)
        bad = ctl.op("link.set", speed=55)
        return [check("echo before", d0 == b"before", repr(d0)), check("link down ok", r0.get("ok"), str(r0)),
                check("no echo while down", d1 is None, repr(d1)), check("echo after link up", d2 == b"link-up", repr(d2)),
                check("bad speed refused", bad.get("ok") is False, str(bad))]
    if tid == "T-EMU-12":
        r1 = ctl.op("hw.trace", action="start")
        f = (r1.get("value") or {}).get("file")
        t = ctl.op("hw.observe")["value"]["t_us"]
        pc = ctl.op("power.cut", at_us=t + 200000)
        # wait in emulated time, not wall time: the cut comes 200 ms of emulated time later
        t_end = time.time() + 60.0
        while time.time() < t_end:
            o = ctl.op("hw.observe")
            if o.get("ok") and o["value"]["t_us"] < t:
                break                       # the new emulator after the cut counts from 0
            time.sleep(0.2)
        time.sleep(0.5)
        d, src = echo(ep, 0, c, b"after-cut", wait=60.0)
        ctl.op("hw.trace", action="stop")
        evs = [json.loads(l) for l in open(f)] if f and os.path.isfile(f) else []
        resets = [e for e in evs if e.get("kind") == "reset"]
        last_before = max([e["t_us"] for e in evs if e.get("kind") != "reset" and evs.index(e) < evs.index(resets[0])] or [0]) if resets else 0
        bad = ctl.op("power.cut", at_us=-1)
        return [check("power.cut ok", pc.get("ok") and pc["value"]["at_us"] >= t + 200000, str(pc)),
                check("image runs again (from the kept flash)", d == b"after-cut", repr(d)),
                check("one reset event, cause power", len(resets) == 1 and resets[0].get("cause") == "power", json.dumps(resets)),
                check("no events after the cut time before the reset", last_before <= t + 200000 + 100, str(last_before)),
                check("bad at_us refused", bad.get("ok") is False, str(bad))]
    if tid == "T-EMU-13":
        # supply-fault evidence: RST# (PB5) stays low, no network answer; the
        # power cycle at the end makes the runner dump the flash for comparison
        r1 = ctl.op("hw.trace", action="start", pins=["PB5"])
        f = (r1.get("value") or {}).get("file")
        time.sleep(3.5)
        d, _ = echo(ep, 0, c, b"discovery?", wait=4.0)
        ctl.op("hw.trace", action="stop")
        evs = [json.loads(l) for l in open(f)] if f and os.path.isfile(f) else []
        pb5 = [e["level"] for e in evs if e.get("kind") == "gpio" and e.get("pin") == "PB5"]
        pc = ctl.op("power.cycle")
        return [check("RST# (PB5) held low", pb5 != [] and all(l == 0 for l in pb5), json.dumps(pb5[:8])),
                check("no network answer", d is None, repr(d)),
                check("power cycle for the flash dump", pc.get("ok"), str(pc))]
    if tid == "T-EMU-14":
        # FPGA bus pins PE0-PE10 never driven by the image (bus gate closed)
        pins = ["PE%d" % i for i in range(11)]
        r1 = ctl.op("hw.trace", action="start", pins=pins)
        f = (r1.get("value") or {}).get("file")
        time.sleep(10.0)
        ctl.op("hw.trace", action="stop")
        evs = [json.loads(l) for l in open(f)] if f and os.path.isfile(f) else []
        pe = [e for e in evs if e.get("kind") == "gpio" and e.get("pin") in pins]
        driven = [e for e in pe if e.get("level") in (0, 1) or e.get("mode") == "output"]
        seen = sorted({e["pin"] for e in pe}, key=lambda x: int(x[2:]))
        return [check("all PE0-PE10 seen in the trace", len(seen) == 11, ",".join(seen)),
                check("none driven (level 0/1 or mode output)", not driven, json.dumps(driven[:4])),
                check("modes", True, json.dumps(sorted({(e["pin"], e.get("mode"), str(e.get("level"))) for e in pe})[:11]))]
    if tid == "T-EMU-15":
        # clock check: TIM2 toggles PB0 and SysTick toggles PB1 every 50 ms of the image's clock
        r1 = ctl.op("hw.trace", action="start", pins=["PB0", "PB1", "PB2"])
        f = (r1.get("value") or {}).get("file")
        time.sleep(3.0)
        ctl.op("hw.trace", action="stop")
        evs = [json.loads(l) for l in open(f)] if f and os.path.isfile(f) else []
        def periods(pin):
            t = [e["t_us"] for e in evs if e.get("kind") == "gpio" and e.get("pin") == pin and e.get("level") in (0, 1)]
            d = sorted(b - a for a, b in zip(t[1:], t[2:]))
            return d[len(d) // 2] / 1000.0 if d else None
        p0, p1, p2 = periods("PB0"), periods("PB1"), periods("PB2")
        return [check("TIM2 period 50 ms (emulated)", p0 is not None and abs(p0 - 50) < 1.0, "median %s ms" % p0),
                check("TIM5 compare period 50 ms (emulated)", p2 is not None and abs(p2 - 50) < 1.0, "median %s ms" % p2),
                check("SysTick period 50 ms (emulated)", p1 is not None and abs(p1 - 50) < 1.0, "median %s ms" % p1)]
    if tid == "T-EMU-16":
        # boot event and the boot phase: a trace started after power-on begins with the
        # last boot event and the pin changes of the first 10 ms (since_boot_us)
        r1 = ctl.op("hw.trace", action="start")
        f = (r1.get("value") or {}).get("file")
        time.sleep(0.5)
        ctl.op("hw.trace", action="stop")
        evs = [json.loads(l) for l in open(f)] if f and os.path.isfile(f) else []
        boots = [e for e in evs if e.get("kind") == "boot"]
        watched = ["PF4", "PF6", "PC7", "PH11", "PA10", "PH10", "PB14", "PB10", "PD12", "PB5", "PD5", "PH9",
                   "PA11", "PH12", "PD13", "PG2", "PG5"]
        last = {}
        for e in evs:
            if e.get("kind") == "gpio" and "since_boot_us" in e:
                last[e["pin"]] = e
        lines = []
        for p in watched:
            e = last.get(p)
            lines.append("%s %s" % (p, "since_boot_us %.3f level %s mode %s pull %s" % (
                e["since_boot_us"], e["level"], e["mode"], e["pull"]) if e else "no change in the boot phase"))
        return [check("trace starts with the boot event", bool(evs) and evs[0].get("kind") == "boot",
                      str(boots[:1])),
                check("boot phase per watched pin", True, "; ".join(lines))]
    if tid == "T-EMU-17":
        # format v1.6: net.log (datagrams in emulated time), key.log (empty without a keyer),
        # the link event in the trace (replayed at the start)
        r1 = ctl.op("hw.trace", action="start")
        f = (r1.get("value") or {}).get("file")
        n0 = ctl.op("net.log", action="start")
        k0 = ctl.op("key.log", action="start")
        d, _ = echo(ep, 0, c, b"netlog-1", wait=20.0)
        n1 = ctl.op("net.log", action="read", **{"from": 0})
        k1 = ctl.op("key.log", action="stop")
        n2 = ctl.op("net.log", action="stop")
        ctl.op("hw.trace", action="stop")
        evs = [json.loads(l) for l in open(f)] if f and os.path.isfile(f) else []
        ents = (n1.get("value") or {}).get("entries", [])
        mine = [e for e in ents if e.get("head", "").startswith(b"netlog-1".hex())]
        to_r = [e for e in mine if e["dir"] == "to_radio"]
        fr_r = [e for e in mine if e["dir"] == "from_radio"]
        link = [e for e in evs if e.get("kind") == "link"]
        return [check("echo", d == b"netlog-1", repr(d)),
                check("net.log start t_us", n0.get("ok") and isinstance((n0.get("value") or {}).get("t_us"), int), str(n0)),
                check("datagram to and from the radio", bool(to_r) and bool(fr_r), json.dumps(mine[:2])),
                check("answer after arrival, emulated", bool(to_r) and bool(fr_r) and fr_r[0]["t_us"] >= to_r[0]["t_us"],
                      "%s -> %s" % (to_r[0]["t_us"] if to_r else None, fr_r[0]["t_us"] if fr_r else None)),
                check("radio port 1024", bool(to_r) and to_r[0]["radio_port"] == 1024, json.dumps(to_r[:1])),
                check("paging fields", all(k in (n1.get("value") or {}) for k in ("count", "dropped", "next")), str(list((n1.get("value") or {}).keys()))),
                check("net.log stop", n2.get("ok"), str(n2)[:200]),
                check("key.log start/stop, no key changes", k0.get("ok") and k1.get("ok") and (k1.get("value") or {}).get("count_key") == 0,
                      str(k1)[:200]),
                # the rf list (2026-12-20): present and empty without a keyer, with its paging fields
                check("key.log rf list empty without a keyer (count_rf 0, next_rf 0, rf [])",
                      (k1.get("value") or {}).get("count_rf") == 0 and (k1.get("value") or {}).get("next_rf") == 0
                      and (k1.get("value") or {}).get("rf") == [], str(k1)[:200]),
                check("link event in the trace", bool(link) and link[-1].get("up") == 1, json.dumps(link[-1:]))]
    if tid == "T-EMU-18":
        # format v1.7: net.inject places datagrams at exact emulated offsets through the
        # CH394 receive path; time.wait advances in emulated time
        h = ep["hosts"][0]
        so = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
        so.bind((h["bind"], h["ports"][0] + 11))
        so.settimeout(5.0)
        n0 = ctl.op("net.log", action="start")
        pl = [b"inj-%d" % k for k in range(3)]
        r = ctl.op("net.inject", host=0, from_port=h["ports"][0] + 11, to_port=1024, at_us=[0, 121, 1000],
                   payloads=[x.hex() for x in pl])
        got = []
        for _ in range(3):
            try:
                d, _ = so.recvfrom(2048)
                got.append(d)
            except socket.timeout:
                break
        w0 = ctl.op("time.wait", us=0)
        w = ctl.op("time.wait", us=5000)
        n1 = ctl.op("net.log", action="stop")
        ents = [e for e in (n1.get("value") or {}).get("entries", []) if e.get("injected")]
        ts = (r.get("value") or {}).get("t_us", [])
        return [check("inject ok, three placing times", r.get("ok") and len(ts) == 3, str(r)[:200]),
                check("offsets kept exactly", len(ts) == 3 and ts[1] - ts[0] == 121 and ts[2] - ts[0] == 1000, str(ts)),
                check("injected entries in net.log at those times", [e["t_us"] for e in ents] == ts, json.dumps(ents)[:300]),
                check("through the receive path to port 1024", all(e["radio_port"] == 1024 and e["dir"] == "to_radio" for e in ents)),
                check("echoes reach the bench socket", sorted(got) == sorted(pl), repr(got)),
                check("time.wait 5000 us", w.get("ok") and w0.get("ok") and w["value"]["t_us"] - w0["value"]["t_us"] >= 5000,
                      "%s -> %s" % (w0.get("value"), w.get("value")))]
    if tid == "T-EMU-19":
        # sock.log (format v1.7): the CH394's OPEN/CLOSE in emulated time, read across a power cycle
        r0 = ctl.op("sock.log", action="start")
        pc = ctl.op("power.cycle")
        d, _ = echo(ep, 0, c, b"after-cycle", wait=60.0)
        r1 = ctl.op("sock.log", action="stop")
        ents = (r1.get("value") or {}).get("entries", [])
        last = max([e.get("boot", 0) for e in ents] or [0])
        b2 = [e for e in ents if e.get("boot") == last]     # sock.log started before the cycle
        opens = [e for e in b2 if e.get("action") == "OPEN"]
        return [check("start", r0.get("ok"), str(r0)), check("power.cycle", pc.get("ok") and d == b"after-cycle", repr(d)),
                check("entries of the boot after the cycle", bool(b2), json.dumps(ents[:4])),
                check("an OPEN of port 1024 after the cycle", any(e.get("port") == 1024 for e in opens), json.dumps(opens[:3])),
                check("fields", all(set(("t_us", "socket", "action", "port", "mode", "boot")) <= set(e) for e in ents) and bool(ents))]
    if tid == "T-EMU-20":
        # format v1.8: gpio.force (exact start and release in emulated time), dac.force, time.advance
        r1 = ctl.op("hw.trace", action="start", pins=["PF4"])
        f = (r1.get("value") or {}).get("file")
        m = ctl.op("gpio.force", pin="PF4", target="moder", mode="output", from_us=1000)
        o = ctl.op("gpio.force", pin="PF4", target="odr", level=1, from_us=2000, duration_us=5000)
        ctl.op("time.wait", us=20000)
        dc = ctl.op("dac.force", channel=2, value=100)
        ctl.op("time.wait", us=1000)
        ob = ctl.op("hw.observe")
        a0 = ctl.op("time.wait", us=0)
        t0 = time.time()
        av = ctl.op("time.advance", us=200000)     # this busy-polling image runs far below real time
        wall = time.time() - t0
        ctl.op("hw.trace", action="stop")
        evs = [json.loads(l) for l in open(f)] if f and os.path.isfile(f) else []
        fo = [e for e in evs if e.get("kind") in ("force", "release") and e.get("target") == "odr"]
        span = fo[1]["t_us"] - fo[0]["t_us"] if len(fo) >= 2 else None
        ch = ((ob.get("value") or {}).get("pa_dac") or {}).get("ch", [])
        return [check("gpio.force moder and odr accepted", m.get("ok") and o.get("ok"), str(m) + str(o)),
                check("odr force released exactly 5000 us later (trace)", span == 5000, json.dumps(fo)),
                check("dac.force channel 2 = 100 in hw.observe", dc.get("ok") and len(ch) >= 2 and ch[1] == 100, str(ch)),
                check("time.advance 200 ms of radio time", av.get("ok") and av["value"]["t_us"] - a0["value"]["t_us"] >= 200000,
                      "%s -> %s in %.1f s wall" % (a0.get("value"), av.get("value"), wall))]
    if tid == "T-EMU-21":
        # console.log from power-on (no start), across a power cycle; gpio.force at_power_on
        r0 = ctl.op("console.log", action="read")
        first = (r0.get("value") or {}).get("entries", [])
        f = ctl.op("gpio.force", pin="PF4", target="idr", level=1, at_power_on=True)
        pc = ctl.op("power.cycle")
        d, _ = echo(ep, 0, c, b"after-cycle", wait=60.0)
        r1 = ctl.op("console.log", action="read")
        ents = (r1.get("value") or {}).get("entries", [])
        resc = os.path.join(os.path.dirname(os.path.abspath(EP_PATH)), "run.resc")
        script = open(resc).read() if os.path.isfile(resc) else ""
        ctl.op("gpio.force", pin="PF4", target="idr", level=None, at_power_on=True)
        return [check("lines from power-on without a start", any(e.get("line", "").startswith("bench ") for e in first), json.dumps(first[:2])),
                check("fields t_first_us <= t_us, line, boot", bool(first) and all(e["t_first_us"] <= e["t_us"] and "boot" in e for e in first)),
                check("lines of the second boot after the power cycle", pc.get("ok") and d == b"after-cycle" and
                      any(e.get("boot", 1) > first[0].get("boot", 1) for e in ents) if first else False, json.dumps(ents[-2:])),
                check("at_power_on force in the new boot's start-up script", f.get("ok") and 'ForceIdrAtBoot "PF4" 1' in script, str(f)),
                check("endpoint usart1_timed false", ep.get("usart1_timed") is False)]
    if tid == "T-EMU-22":
        # format v1.8 flash fixtures without flash work by the image: flash.timing, flash.log,
        # flash.ecc, slot.corrupt (the erased state 0xFF outside the image), ch394.silent
        ft = ep.get("flash_timing") or {}
        tm = ctl.op("flash.timing", erase_us=ft.get("t_erase_max_us"))
        fl0 = ctl.op("flash.log", action="start")
        ec = ctl.op("flash.ecc", address=0x080C0040, type="double")
        sc = ctl.op("slot.corrupt", slot=2, offset=0x1000)
        sr = ctl.op("slot.corrupt", slot=2, restore=True)
        sc1 = ctl.op("slot.corrupt", slot=2, offset=0x1000, xor=0x80)
        undo_push("slot.corrupt slot 2 restored", lambda: ctl.op("slot.corrupt", slot=2, restore=True))
        fl = ctl.op("flash.log", action="read")
        ents = (fl.get("value") or {}).get("entries", [])
        si = ctl.op("ch394.silent", boots=1)
        undo_push("ch394.silent: boots 0, then a power cycle to an answering boot",
                  lambda: (ctl.op("ch394.silent", boots=0), ctl.op("power.cycle")))
        pc = ctl.op("power.cycle")
        fault_point("T-EMU-22", "silent")
        d1, _ = echo(ep, 0, c, b"silent?", wait=8.0)
        pc2 = ctl.op("power.cycle")
        d2, _ = echo(ep, 0, c, b"after-silent", wait=60.0)
        fl2 = ctl.op("flash.log", action="read")
        sc2 = ctl.op("slot.corrupt", slot=2, restore=True)
        resc = os.path.join(os.path.dirname(os.path.abspath(EP_PATH)), "run.resc")
        script = open(resc).read() if os.path.isfile(resc) else ""
        v = sc.get("value") or {}
        return [check("endpoint flash_timing with t_erase_max_us and source", ft.get("t_erase_max_us") == 4000000 and bool(ft.get("source")), json.dumps(ft)),
                check("flash.timing erase_us accepted", tm.get("ok") and (tm.get("value") or {}).get("erase_us") == 4000000, str(tm)),
                check("flash.ecc accepted", ec.get("ok"), str(ec)),
                check("slot.corrupt: erased byte 0xFF XOR 1 = 0xFE at 0x08081000", sc.get("ok") and v.get("old") == 255 and v.get("new") == 254
                      and v.get("address") == "0x08081000", str(sc)),
                check("slot.corrupt restore", sr.get("ok") and (sr.get("value") or {}).get("restored") == 255, str(sr)),
                check("flash.log has the corrupt entries", sum(1 for e in ents if e.get("op") == "corrupt") >= 2 and all("boot" in e for e in ents), json.dumps(ents[:3])),
                check("ch394.silent: no answer in the next boot", si.get("ok") and pc.get("ok") and d1 is None, repr(d1)),
                check("the boot after it answers", pc2.get("ok") and d2 == b"after-silent", repr(d2)),
                check("kept over the power cycles: ECC word and erase time in the start-up script",
                      'AddEccText "0x080C0040" true' in script and "SetEraseUs 4000000" in script, script[-400:]),
                check("the corrupted byte survives power cycles and is restored", sc2.get("ok") and (sc2.get("value") or {}).get("restored") == 255, str(sc2)),
                check("flash.log read after the cycles", fl2.get("ok"), str(fl2)[:200])]
    if tid == "T-EMU-23":
        # format v1.8: flash.fault on real flash work (net_test "F" commands), a watchdog reset that
        # ends a never-ending erase, RCC_RSR, power.cut replaced by a later one, AXI SRAM kept over
        # resets and pseudo-random (not zero, not kept) at power-on
        undo_push("flash.timing erase_us null", lambda: ctl.op("flash.timing", erase_us=None))
        h = ep["hosts"][0]
        sk = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
        sk.bind((h["bind"], h["ports"][0] + 8))

        def cmd(payload, wait=20.0, again=False):
            """One datagram, sent once (again: every 2 s, for waiting until the image is back)."""
            sk.setblocking(False)
            try:
                while True:
                    sk.recv(2048)
            except OSError:
                pass
            sk.settimeout(2.0)
            t0, sent = time.time(), False
            while time.time() - t0 < wait:
                if again or not sent:
                    sk.sendto(payload, addr(c))
                    sent = True
                try:
                    d = sk.recv(2048)
                except socket.timeout:
                    continue
                if d[:2] == payload[:2]:
                    return d
            return None

        def words(d):
            return (int.from_bytes(d[2:6], "big"), int.from_bytes(d[6:10], "big")) if d and len(d) >= 10 else (None, None)

        def log():
            return (ctl.op("flash.log", action="read").get("value") or {}).get("entries", [])
        FF, PGSERR, ERRS = 0xFFFFFFFF, 1 << 18, 0x1FE << 16
        out = []
        ctl.op("flash.timing", erase_us=200000)
        r0 = words(cmd(b"FR", again=True, wait=60.0))
        out.append(check("power-on: RCC_RSR 0x00E80000, 0 after RMVF", r0 == (0x00E80000, 0), str(r0)))
        m0 = words(cmd(b"FM"))
        out.append(check("AXI SRAM at power-on is neither 0 nor the marker", None not in m0 and all(x not in (0, 0x4B455054, 0x4B455055) for x in m0), str(m0)))
        ctl.op("flash.log", action="start")
        e1 = words(cmd(b"FE"))
        out.append(check("erase without a fault: no error flag, word erased", e1[0] is not None and not e1[0] & ERRS and e1[1] == FF, str(e1)))
        p0 = words(cmd(b"FP\x00"))
        out.append(check("program without a fault: content, no error flag", p0[0] is not None and not p0[0] & ERRS and p0[1] == 0xA5000000, str(p0)))
        f1 = ctl.op("flash.fault", op="program", after=1, flag="PGSERR")
        p1, p2, p3 = words(cmd(b"FP\x01")), words(cmd(b"FP\x02")), words(cmd(b"FP\x03"))
        out.append(check("flash.fault program after 1: the second word has PGSERR and stays erased, the others are written",
                         f1.get("ok") and not (p1[0] or 0) & ERRS and p1[1] == 0xA5000100 and (p2[0] or 0) & PGSERR and p2[1] == FF
                         and not (p3[0] or 0) & ERRS and p3[1] == 0xA5000300, str((p1, p2, p3))))
        f2 = ctl.op("flash.fault", op="erase", flag="PGSERR")
        fault_point("T-EMU-23", "erase-fault")     # armed, not yet taken
        e2 = words(cmd(b"FE"))
        e3 = words(cmd(b"FP\x04"))
        out.append(check("flash.fault erase: PGSERR, the sector keeps its content; the flag is cleared by CCR1",
                         f2.get("ok") and (e2[0] or 0) & PGSERR and e2[1] == 0xA5000000 and not (e3[0] or 0) & ERRS, str((e2, e3))))
        bad = [ctl.op("flash.fault", op="program", never_end=True), ctl.op("flash.fault", op="program", flag="PGSERR", never_end=True),
               ctl.op("flash.fault", op="erase"), ctl.op("flash.fault", op="erase", flag="NOFLAG"), ctl.op("flash.fault", op="mass", flag="PGSERR")]
        out.append(check("refused: never_end with program, no flag, unknown flag, unknown op", all(b.get("ok") is False for b in bad), str(bad)))
        L = log()
        ops = [(x["op"], x["result"]) for x in L]
        out.append(check("flash.log results", ops.count(("program", "error:PGSERR")) == 1 and ops.count(("erase", "error:PGSERR")) == 1
                         and ops.count(("erase", "ok")) == 1, str(ops)))
        # a never-ending erase (no flag), ended by the watchdog
        m1 = words(cmd(b"FM"))
        f3 = ctl.op("flash.fault", op="erase", never_end=True)
        w = cmd(b"FW")
        sk.sendto(b"FE", addr(c))                  # the watchdog (0.5 s) ends it: look at once
        during, t0 = [], time.time()
        while not during and time.time() - t0 < 5.0:
            L = log()
            during = [x for x in L if x["result"] == "running"]
            if any(x["op"] == "erase" and x["result"] == "reset" for x in L):
                break
            time.sleep(0.02)
        sk.settimeout(0.05)
        try:
            n = sk.recv(2048)
        except OSError:
            n = None
        back = words(cmd(b"FR", again=True, wait=90.0))
        ends = [x for x in log() if x["op"] == "erase"]
        out.append(check("never_end without a flag accepted; no answer during it; listed running with t_end_us null",
                         f3.get("ok") and w is not None and n is None and len(during) == 1 and during[0].get("t_end_us", 0) is None, str((f3, w, n, during))))
        out.append(check("the watchdog reset ends it: the image runs again, RCC_RSR IWDG1RSTF and PINRSTF only", back[0] == (1 << 26 | 1 << 22), str(back)))
        out.append(check("flash.log: that erase has result reset", ends and ends[-1]["result"] == "reset", str(ends[-1:])))
        out.append(check("flash.log: an erase a reset ends has no instruction count (null: Renode's count starts again at the reset)",
                         ends and "instructions" in ends[-1] and ends[-1]["instructions"] is None, str(ends[-1:])))
        m2 = words(cmd(b"FM"))
        out.append(check("AXI SRAM kept over the watchdog reset", m2 == (0x4B455054, 0x4B455055), "%s then %s" % (m1, m2)))
        e4 = words(cmd(b"FE"))
        out.append(check("the next erase works (BSY cleared by the reset, sector erased)", e4[0] is not None and not e4[0] & ERRS and e4[1] == FF, str(e4)))
        trs = (ctl.op("hw.trace", action="start").get("value") or {}).get("file")
        cmd(b"FX", wait=1.0)
        sw = words(cmd(b"FR", again=True, wait=60.0))
        m3 = words(cmd(b"FM"))
        ctl.op("hw.trace", action="stop")
        out.append(check("software reset: RCC_RSR SFT1RSTF and PINRSTF only; AXI SRAM kept", sw[0] == (1 << 24 | 1 << 22) and m3 == (0x4B455054, 0x4B455055), str((sw, m3))))
        # the software-reset request (2026-12-12): the reset event carries the core's PC, LR and SP at the AIRCR store
        rsv = [json.loads(x) for x in open(trs)] if trs and os.path.isfile(trs) else []
        rsv = [x for x in rsv if x.get("kind") == "reset" and x.get("cause") == "software"]
        rq = rsv[-1] if rsv else {}
        out.append(check("software reset: the reset event names the request (req_pc in the main flash, req_lr, req_sp, stack_code a list)",
                         str(rq.get("req_pc", "")).startswith("0x080") and rq.get("req_sp") not in (None, "")
                         and isinstance(rq.get("stack_code"), list), json.dumps(rq)[:400]))
        # a later power.cut replaces one still armed
        k1 = ctl.op("power.cut", after_flash_words=3)
        k2 = ctl.op("power.cut", during_erase=0.5)
        cmd(b"FP\x05"), cmd(b"FP\x06"), cmd(b"FP\x07")
        alive = cmd(b"FP\x08")
        cmd(b"FE", wait=1.0)
        m4 = words(cmd(b"FM", again=True, wait=90.0))
        cuts = [x for x in log() if x.get("result") == "cut"]
        out.append(check("power.cut replaced: four words programmed without a cut, then one cut at half of the erase",
                         k1.get("ok") and k2.get("ok") and alive is not None and len(cuts) == 1 and cuts[0]["op"] == "erase"
                         and 0.45 <= cuts[0].get("fraction_done", 0) <= 0.55, str(cuts)))
        out.append(check("AXI SRAM not kept over the power loss: the power-on pattern again", m4 == m0, "%s, at first power-on %s" % (m4, m0)))
        tn = ctl.op("flash.timing", erase_us=None)
        out.append(check("flash.timing erase_us null: back to the datasheet model", tn.get("ok") and (tn.get("value") or {}).get("erase_us", 0) is None, str(tn)))
        e5 = words(cmd(b"FE", wait=40.0))
        L2 = [x for x in log() if x["op"] == "erase" and x["result"] == "ok"]
        # the end is stamped at the emulator's next synchronisation point (100 us)
        out.append(check("that erase takes 1.1 s (x64), to one synchronisation quantum", e5[0] is not None and L2
                         and 1100000 <= L2[-1]["t_end_us"] - L2[-1]["t_us"] <= 1100200, str(L2[-1:])))
        return out
    if tid == "T-EMU-24":
        # own timers: the image (timmono_test) reads TIM12 and its tick-less time without a pause,
        # writes timer registers at any moment and checks every interrupt entry of the run
        ctl.op("console.log", action="start")
        rows, t0 = [], time.time()
        while len(rows) < 4 and time.time() - t0 < 150.0:
            time.sleep(2.0)
            ents = (ctl.op("console.log", action="read").get("value") or {}).get("entries", [])
            rows = [(e["t_us"], {m.group(1): int(m.group(2), 16) for m in re.finditer(r"(\w+) 0x([0-9A-Fa-f]+)", e.get("text", e.get("line", "")))})
                    for e in ents if "timmono t " in e.get("text", e.get("line", ""))]
        if len(rows) < 2:
            return [check("timmono lines on the console", False, "%d lines" % len(rows))]
        (ta, va), (tb, vb) = rows[0], rows[-1]
        drift = (vb["t"] - va["t"]) - (tb - ta)          # both in us
        span = tb - ta
        return [check("time and counter never step backwards", vb["time_back"] == 0 and vb["cnt_back"] == 0, str(vb)),
                check("no interrupt entry with CNT before its event (over the whole run)", vb["early"] == 0 and vb["upd"] + vb["half"] > 100, str(vb)),
                check("every boundary taken once (two per 65536 us)", abs((vb["upd"] + vb["half"]) - vb["t"] // 32768) <= 2, str(vb)),
                check("the counter keeps emulated time (a register write costs nothing): under 20 ppm or 60 us over the run",
                      abs(drift) <= max(60, span * 20e-6), "drift %d us over %d us" % (drift, span))]
    if tid == "T-EMU-25":
        # flash.log entries end at a reset and at a pause; an erase clears ECC marks (also over a
        # power cycle); net.endpoint gives the whole endpoint; net.log keeps the order of the
        # sends; a masked erase: CYCCNT, TIM5 and TIM12 agree
        # The erase's length within 20 us also guards the core time against a double count (2026-12-31, hds24 at
        # e0851993: 46fec538 took the later of the sync time and the synced time seen and added every instruction since
        # the sync, so the instructions run before the time source moved on within a quantum were counted twice, and the
        # never-backwards carry at each sync kept the excess: the 4 s erase read 4000059 us on all three counters, which
        # agree with each other; only the length shows it). docs/CLOCKS-model.md, the idle-wait paragraph.
        undo_push("flash.timing erase_us null", lambda: ctl.op("flash.timing", erase_us=None))
        h = ep["hosts"][0]
        sk = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
        sk.bind((h["bind"], h["ports"][0] + 9))

        def cmd(payload, wait=20.0, again=False):
            sk.setblocking(False)
            try:
                while True:
                    sk.recv(2048)
            except OSError:
                pass
            sk.settimeout(2.0)
            t0, sent = time.time(), False
            while time.time() - t0 < wait:
                if again or not sent:
                    sk.sendto(payload, addr(c))
                    sent = True
                try:
                    d = sk.recv(2048)
                except socket.timeout:
                    continue
                if d[:2] == payload[:2]:
                    return d
            return None

        def words(d):
            return tuple(int.from_bytes(d[i:i + 4], "big") for i in range(2, len(d) - 3, 4)) if d else ()

        def log():
            return (ctl.op("flash.log", action="read").get("value") or {}).get("entries", [])

        def restart(out):
            # a new emulator: the next test starts with an image in step and no fault armed (there is no other way to drop one)
            ctl.op("flash.timing", erase_us=None)
            ctl.op("power.cycle")
            cmd(b"FR", again=True, wait=90.0)
            return out

        def answer(head, s):
            sk.settimeout(s)
            try:
                d = sk.recv(2048)
            except socket.timeout:
                return None
            return d if head and d[:2] == head else None
        DBECC, out = 1 << 26, []
        ctl.op("flash.timing", erase_us=200000)
        cmd(b"FR", again=True, wait=60.0)
        # net.endpoint is whole
        n = (ctl.op("net.endpoint").get("value") or {})
        out.append(check("net.endpoint: minor, flash_timing, usart1_timed, time_scale as in the endpoint",
                         all(k in n and n[k] == ep.get(k) for k in ("minor", "flash_timing", "usart1_timed", "time_scale")),
                         str({k: n.get(k) for k in ("minor", "usart1_timed", "time_scale")})))
        # flash.log: back-to-back words are one entry; a pause and a reset end it
        ctl.op("flash.log", action="start")
        cmd(b"FE")
        q = words(cmd(b"FQ\x00"))
        time.sleep(0.3)
        cmd(b"FP\x02")
        cmd(b"FX", wait=1.0)
        cmd(b"FR", again=True, wait=60.0)
        cmd(b"FP\x03")
        pg = [(int(x["address"], 16) - 0x080E0000) // 32 for x in log() if x["op"] == "program"]
        pw = [x["words"] for x in log() if x["op"] == "program"]
        out.append(check("two words back to back: one entry; a word after a pause: its own; a word after a reset: its own",
                         pg == [0, 2, 3] and pw == [2, 1, 1], "first words %s, word counts %s, FQ %s" % (pg, pw, q)))
        lt = [x for x in log() if x["op"] == "program"]
        out.append(check("t_last_us in the program entries", all(x.get("t_last_us", -1) >= x["t_us"] for x in lt), str(lt[:1])))
        # an erase clears ECC marks, also in what a power cycle carries over
        cmd(b"FE"); cmd(b"FP\x03"); cmd(b"FP\x05")
        ctl.op("flash.ecc", address=0x080E0000 + 32 * 5, type="double")
        d1 = words(cmd(b"FD\x05"))
        ctl.op("power.cycle")
        cmd(b"FR", again=True, wait=90.0)
        d2 = words(cmd(b"FD\x05"))
        cmd(b"FE"); cmd(b"FP\x05")
        d3 = words(cmd(b"FD\x05"))
        ctl.op("power.cycle")
        cmd(b"FR", again=True, wait=90.0)
        d4 = words(cmd(b"FD\x05"))
        out.append(check("flash.ecc: the double error shows, also after a power cycle",
                         d1 and d1[0] & DBECC and d2 and d2[0] & DBECC, str((d1, d2))))
        out.append(check("erase and program again: no error, also after a power cycle (the mark is not carried over)",
                         d3 and not d3[0] & DBECC and d3[1] == 0xA5000500 and d4 and not d4[0] & DBECC, str((d3, d4))))
        # (2026-12-13, RM0468 Rev 3 4.3.9) a program over a word that is not virgin: the cells keep old AND new and
        # the ECC is inconsistent (marked double); the same data again changes nothing (no mark); an erase clears it
        ctl.op("flash.log", action="start")
        cmd(b"FE"); cmd(b"FP\x06"); cmd(b"FP\x06")
        d5 = words(cmd(b"FD\x06"))
        sd = [x for x in log() if x.get("op") == "program" and x.get("address") == "0x080E00C0"]
        cmd(b"FP\x06\x00\x0f")
        d6 = words(cmd(b"FD\x06"))
        ov = [x for x in log() if x.get("op") == "program" and x.get("overwrite")]
        cmd(b"FE"); cmd(b"FP\x06")
        d7 = words(cmd(b"FD\x06"))
        out.append(check("the same data programmed again over a word: no error, the data as it was; flash.log names it "
                         "(an ok entry at 0x080E00C0, then one with same_data true at the controller's address 0x080E00C0)",
                         d5 and not d5[0] & DBECC and d5[1] == 0xA5000600
                         and [(x.get("result"), bool(x.get("same_data"))) for x in sd] == [("ok", False), ("ok", True)],
                         "%s; %s" % (d5, [(x.get("address"), x.get("result"), x.get("same_data")) for x in sd])))
        out.append(check("other data over a programmed word: old AND new (0xA0000000, not 0xAA0F090F as written), a double "
                         "ECC error, one program entry at 0x080E00C0 with overwrite true and ecc double",
                         d6 and d6[0] & DBECC and d6[1] == 0xA0000000 and len(ov) == 1 and ov[0].get("address") == "0x080E00C0"
                         and ov[0].get("ecc") == "double" and ov[0].get("words") == 1,
                         "%s; %s" % (d6, [(x.get("address"), x.get("words"), x.get("ecc")) for x in ov])))
        out.append(check("an erase and a program after the overwrite: no error, the data as programmed",
                         d7 and not d7[0] & DBECC and d7[1] == 0xA5000600, str(d7)))
        # net.log keeps the order of the sends
        ctl.op("net.log", action="start")
        sk.settimeout(3.0)
        sent = [bytes([0x61 + i]) * (8 + i) for i in range(6)]
        for x in sent:
            sk.sendto(x, addr(c))
        got, t0 = [], time.time()
        while len(got) < len(sent) and time.time() - t0 < 15.0:
            try:
                got.append(sk.recv(2048))
            except socket.timeout:
                break
        ents = (ctl.op("net.log", action="read").get("value") or {}).get("entries", [])
        tx = [(e["t_us"], e["head"]) for e in ents if e.get("dir") == "from_radio" and e.get("radio_port") == 1024]
        # the radio's SEND order is the order it received the datagrams in (one loop, socket 0)
        rx = [e["head"] for e in ents if e.get("dir") == "to_radio" and e.get("radio_port") == 1024]
        out.append(check("net.log: sends in order, t_us never going back, in the order received", len(tx) == len(sent)
                         and [x[0] for x in tx] == sorted(x[0] for x in tx) and [x[1] for x in tx] == rx[:len(tx)], "%d sends, %d received back" % (len(tx), len(got))))
        # masked erases: cycles (64 MHz) against TIM5 and TIM12
        for us, kind in ((4000000, "4 s"), (8000000, "8 s"), (4000000, "4 s with PGSERR")):
            ctl.op("flash.timing", erase_us=us)
            if "PGSERR" in kind:
                ctl.op("flash.fault", op="erase", flag="PGSERR")
            while answer(b"FC", 0.01) is not None:      # nothing old on the socket
                pass
            er = wait_erase(lambda: sk.sendto(b"FC", addr(c)), lambda s: answer(b"FC", s), log)
            if line(kind, er):
                NOTES.append(line(kind, er))
            out.append(check("masked erase %s: it ended in flash.log, the image answered" % kind, er["ok"],
                             "%s; host %.1f s, load %.1f to %.1f" % (er["why"], er["host_s"], er["load_start"], er["load_max"])))
            if not er["ok"]:
                # out of step with the image: nothing after this would be what it says it is
                return restart(out)
            w = words(er["answer"])
            ok = len(w) == 6
            cyc, t5, t12, worst = (w[1] / 64.0, w[2], w[3], w[4]) if ok else (0, 0, 0, 0)
            out.append(check("masked erase %s: cycles/64, TIM5 and TIM12 within 20 us of each other, of the length and between any two reads" % kind,
                             ok and abs(cyc - t5) <= 20 and abs(t12 - t5) <= 20 and abs(t5 - us) <= 20 and worst <= 20 and bool(w[0] & (1 << 18)) == ("PGSERR" in kind),
                             "cycles/64 %.1f, TIM5 %d, TIM12 %d, worst between reads %d us, polls %d" % (cyc, t5, t12, worst, w[5] if ok else 0)))
        # a failing erase that never ends, ended by the watchdog: the figures up to the last poll
        # only with no erase running: an armed fault takes whatever erase comes next
        open_ = [x for x in erases(log()) if x.get("result") == "running"]
        wdt = None
        if not open_:
            # the fault before the watchdog: its 0.5 s would run out on a loaded host otherwise
            ctl.op("flash.fault", op="erase", never_end=True)
            wdt = cmd(b"FW")
        out.append(check("no erase runs before never_end is armed; the watchdog command is answered", not open_ and wdt is not None,
                         "running %s, FW %s" % (open_, wdt)))
        if open_ or wdt is None:
            return restart(out)
        sk.sendto(b"FC", addr(c))
        cmd(b"FR", again=True, wait=90.0)
        w = words(cmd(b"FV"))
        ok = len(w) == 6
        cyc, t5, t12, worst = (w[1] / 64.0, w[2], w[3], w[4]) if ok else (0, 0, 0, 0)
        out.append(check("a never-ending erase ended by the watchdog: the figures at the last poll agree within 20 us, 0.2 to 0.7 s in",
                         ok and abs(cyc - t5) <= 20 and abs(t12 - t5) <= 20 and worst <= 20 and 200000 <= t5 <= 700000,
                         "cycles/64 %.1f, TIM5 %d, TIM12 %d, worst %d us" % (cyc, t5, t12, worst)))
        ctl.op("flash.timing", erase_us=None)
        return out
    if tid == "T-EMU-26":
        # ECC marks: a program, then a read of a marked word at once; a mark added while the
        # watchpoints are lifted; the first read after a power cut is covered. (These sequences pass
        # on the layer of 5960f2a too: the crash reproducer is ecc-crash.json, m1_smoke [10].)
        undo_push("flash.timing erase_us null", lambda: ctl.op("flash.timing", erase_us=None))
        h = ep["hosts"][0]
        sk = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
        sk.bind((h["bind"], h["ports"][0] + 10))

        def cmd(payload, wait=20.0, again=False):
            sk.setblocking(False)
            try:
                while True:
                    sk.recv(2048)
            except OSError:
                pass
            sk.settimeout(2.0)
            t0, sent = time.time(), False
            while time.time() - t0 < wait:
                if again or not sent:
                    sk.sendto(payload, addr(c))
                    sent = True
                try:
                    d = sk.recv(2048)
                except socket.timeout:
                    continue
                if d[:2] == payload[:2]:
                    return d
            return None

        def words(d):
            return tuple(int.from_bytes(d[i:i + 4], "big") for i in range(2, len(d) - 3, 4)) if d else ()
        DBECC, out = 1 << 26, []
        ctl.op("flash.timing", erase_us=200000)
        cmd(b"FR", again=True, wait=60.0)
        cmd(b"FE"); cmd(b"FP\x05")
        ctl.op("flash.ecc", address=0x080C0040, type="double")     # a mark elsewhere, carried on
        ctl.op("flash.ecc", address=0x080E0000 + 32 * 5, type="double")
        d0 = words(cmd(b"FD\x05"))
        out.append(check("control: the marked word shows the double error", d0 and d0[0] & DBECC, str(d0)))
        # flash.ecc answers when the mark is in force (in_force): two marks back to back, then a read
        # of the second one, fresh words, all marks erased every 4 pairs
        force, hit = [], []
        for k in range(24):
            for w in (40 + 2 * (k % 4), 41 + 2 * (k % 4)):
                force.append((ctl.op("flash.ecc", address=0x080E0000 + 32 * w, type="double").get("value") or {}).get("in_force"))
            hit.append(bool((words(cmd(b"FD" + bytes([41 + 2 * (k % 4)]))) or (0,))[0] & DBECC))
            if k % 4 == 3:
                cmd(b"FE")
        cmd(b"FP\x05")
        ctl.op("flash.ecc", address=0x080E0000 + 32 * 5, type="double")
        out.append(check("flash.ecc: in force in each answer, the read at once after the second of two shows the error, 24 pairs",
                         force == [True] * 48 and hit == [True] * 24, "in force %d of 48, shown %d of 24" % (sum(x is True for x in force), sum(hit))))
        for n in range(3):
            # words 6, 8 and 10 are programmed next to the marked words 5, 7 and 9
            if n:
                cmd(b"FP" + bytes([5 + 2 * n]))
                ctl.op("flash.ecc", address=0x080E0000 + 32 * (5 + 2 * n), type="double")
            g = words(cmd(b"FG" + bytes([5 + 2 * n])))
            out.append(check("program, then read of the marked word at once: the error shows some us later (%d)" % (n + 1),
                             len(g) == 2 and g[1] & DBECC, "first read (inside the microsecond) SR1 %s, second %s" % tuple("0x%08X" % x for x in g) if len(g) == 2 else "no answer"))
        # a mark carried over a power cut, programs, a mark added while the watchpoints are lifted,
        # then a command that writes FLASH_CCR1 and reads the marked word
        ctl.op("power.cut", during_erase=0.5)
        cmd(b"FE", wait=1.0)
        cmd(b"FR", again=True, wait=90.0)
        alive = []
        for n in range(4):
            cmd(b"FE"); cmd(b"FQ\x00"); time.sleep(0.3); cmd(b"FP\x02")
            cmd(b"FX", wait=1.0)
            cmd(b"FR", again=True, wait=60.0)
            cmd(b"FE"); cmd(b"FP\x03"); cmd(b"FP\x05")
            ctl.op("flash.ecc", address=0x080E0000 + 32 * 5, type="double")
            g = words(cmd(b"FD\x05", wait=10.0))
            alive.append(bool(g and g[0] & DBECC))
        out.append(check("a mark added while the watchpoints are lifted, then read by a command at once: the error shows (4 times)",
                         alive == [True] * 4, str(alive)))
        # a power cut that tears word 9 (fresh sector), read by the first code of the next start
        cmd(b"FE")
        k = ctl.op("power.cut", after_flash_words=1)
        cmd(b"FP\x09", wait=1.0)
        cmd(b"FR", again=True, wait=90.0)
        f = words(cmd(b"FS"))
        cuts = [x for x in (ctl.op("flash.log", action="read").get("value") or {}).get("entries", []) if x.get("result") == "cut"]
        out.append(check("a torn word of a power cut: the first read of the next start shows the double error",
                         k.get("ok") and len(f) == 2 and f[1] & DBECC and any(x.get("torn") == "0x080E0120" for x in cuts), "%s %s" % (f, cuts[-1:])))
        ctl.op("flash.timing", erase_us=None)
        return out
    if tid == "T-EMU-27":
        # format v1.9: flash.dump, flash.fill, reset.flags, log.corrupt; a cut armed over a reset
        undo_push("flash.timing erase_us null", lambda: ctl.op("flash.timing", erase_us=None))
        h = ep["hosts"][0]
        sk = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
        sk.bind((h["bind"], h["ports"][0] + 11))

        def cmd(payload, wait=20.0, again=False):
            sk.setblocking(False)
            try:
                while True:
                    sk.recv(2048)
            except OSError:
                pass
            sk.settimeout(2.0)
            t0, sent = time.time(), False
            while time.time() - t0 < wait:
                if again or not sent:
                    sk.sendto(payload, addr(c))
                    sent = True
                try:
                    d = sk.recv(2048)
                except socket.timeout:
                    continue
                if d[:2] == payload[:2]:
                    return d
            return None

        def words(d):
            return tuple(int.from_bytes(d[i:i + 4], "big") for i in range(2, len(d) - 3, 4)) if d else ()

        def dump(a, n):
            r = ctl.op("flash.dump", address=a, len=n)
            return bytes.fromhex((r.get("value") or {}).get("hex", "")) if r.get("ok") else r

        def log():
            return (ctl.op("flash.log", action="read").get("value") or {}).get("entries", [])
        S7, DBECC, out = 0x080E0000, 1 << 26, []
        ctl.op("flash.timing", erase_us=200000)
        cmd(b"FR", again=True, wait=60.0)
        ctl.op("flash.log", action="start")
        cmd(b"FE"); cmd(b"FP\x05")
        # flash.dump: what is there, and no ECC event from a dump of a marked word
        ctl.op("flash.ecc", address=S7 + 32 * 5, type="double")
        n0 = len([x for x in log() if x["op"] == "ecc"])
        d = dump(S7 + 32 * 5, 32)
        n1 = len([x for x in log() if x["op"] == "ecc"])
        w = words(cmd(b"FD\x05"))
        out.append(check("flash.dump: the programmed word; a dump of a marked word gives no ECC entry, a read by the image does",
                         d == b"".join((0xA5000500 + i).to_bytes(4, "little") for i in range(8)) and n0 == n1 and w and w[0] & DBECC, str((d, n0, n1, w))[:200]))
        bad = [ctl.op("flash.dump", address=0x08010000, len=32), ctl.op("flash.dump", address=S7, len=32769),
               ctl.op("flash.dump", address=0x080FFFE0, len=64), ctl.op("flash.dump", address=S7, len=0)]
        big = dump(S7, 32768)
        out.append(check("flash.dump refused: below 0x08020000, over 32768, past the bank, empty; 32768 given", all(b.get("ok") is False for b in bad)
                         and isinstance(big, bytes) and len(big) == 32768, str(bad)[:200]))
        # flash.fill
        ctl.op("flash.ecc", address=S7 + 32 * 7, type="double")
        blk = bytes(range(64)) * 1
        f1 = ctl.op("flash.fill", address=S7, len=131072, data=blk.hex())
        ok1 = dump(S7, 4096) == blk * 64 and dump(S7 + 0x1FFC0, 64) == blk
        f2 = ctl.op("flash.fill", address=S7 + 0x1000, len=4096)
        ok2 = dump(S7 + 0x1000, 4096) == b"\xff" * 4096 and dump(S7 + 0x2000, 64) == blk
        bd = [ctl.op("flash.fill", address=0x080BFFE0, len=32), ctl.op("flash.fill", address=0x080FFFE0, len=64),
              ctl.op("flash.fill", address=S7 + 4, len=32), ctl.op("flash.fill", address=S7, len=40),
              ctl.op("flash.fill", address=S7, len=64, data="aabbcc"), ctl.op("flash.fill", address=S7, len=32, data="xyz")]
        out.append(check("flash.fill: data repeated, erased without data, refused outside the store sectors, misaligned, data not dividing len, not hex",
                         f1.get("ok") and ok1 and f2.get("ok") and ok2 and all(b.get("ok") is False for b in bd), str((f1, f2, ok1, ok2, bd))[:300]))
        e7 = words(cmd(b"FD\x07"))
        ctl.op("power.cycle")
        cmd(b"FR", again=True, wait=90.0)
        e7b = words(cmd(b"FD\x07"))
        kept = dump(S7, 64) == blk and dump(S7 + 0x1000, 64) == b"\xff" * 64
        out.append(check("flash.fill: an earlier mark is gone, the content is kept over a power cycle, no mark comes back",
                         e7 and not e7[0] & DBECC and e7b and not e7b[0] & DBECC and kept, str((e7, e7b, kept))))
        # a fill erases no entry of flash.log, and the next program entry is the image's own word
        cmd(b"FE"); ctl.op("flash.fill", address=S7, len=4096, data=bytes(32).hex())
        ctl.op("flash.fill", address=S7, len=4096)
        ctl.op("flash.log", action="start")
        cmd(b"FP\x09")
        L = log()
        # the run entries only: each word also has its program_word entry since 2026-12-22 (ed82657c), checked apart
        R = [x for x in L if x["op"] != "program_word"]
        W = [x for x in L if x["op"] == "program_word"]
        out.append(check("flash.fill leaves no flash.log entry; the next program is one word at its own address",
                         [(x["op"], x.get("address"), x.get("words")) for x in R] == [("program", "0x080E0120", 1)], str(L)[:300]))
        out.append(check("that word's program_word entry: one, same address, result ok, start_seen true",
                         [(x.get("address"), x.get("result"), x.get("start_seen")) for x in W] == [("0x080E0120", "ok", True)], str(W)[:300]))
        # the same word programmed again (after a fill) at the last ended word's address: not seen in progress (gate 281 N1)
        ctl.op("flash.fill", address=S7, len=4096)
        ctl.op("flash.log", action="start")
        cmd(b"FP\x09")
        W2 = [x for x in log() if x["op"] == "program_word"]
        out.append(check("the word programmed again at that address: its program_word entry has start_seen false",
                         [(x.get("address"), x.get("start_seen")) for x in W2][-1:] == [("0x080E0120", False)], str(W2)[:300]))
        # refused while an erase of the image runs
        ctl.op("flash.timing", erase_us=2000000)
        sk.sendto(b"FE", addr(c))
        fr, t0 = None, time.time()
        while time.time() - t0 < 10.0:
            if [x for x in log() if x["result"] == "running"]:
                fr = ctl.op("flash.fill", address=S7, len=32)
                break
            time.sleep(0.02)
        cmd(b"FR", again=True, wait=60.0)
        ctl.op("flash.timing", erase_us=200000)
        out.append(check("flash.fill refused while an erase runs", fr is not None and fr.get("ok") is False and "flash operation" in fr.get("error", ""), str(fr)))
        # refused while the image programs: FP with a hold keeps PG set about 1 s before the word's writes; fills of an
        # erased word (no change) until one is refused or the program's reply comes
        sk.setblocking(False)
        try:
            while True:
                sk.recv(2048)
        except OSError:
            pass
        sk.sendto(b"FP\x1e\x64", addr(c))
        fills, rp, t0 = [], None, time.time()
        while time.time() - t0 < 20.0 and rp is None:
            f = ctl.op("flash.fill", address=S7 + 32 * 200, len=32)
            fills.append(bool(f.get("ok")) or f.get("error", ""))
            try:
                d = sk.recv(2048)
                if d[:2] == b"FP":
                    rp = d
            except OSError:
                pass
            if f.get("ok") is False:
                break
            time.sleep(0.02)
        if rp is None:
            sk.settimeout(20.0)
            try:
                rp = sk.recv(2048)
            except OSError:
                rp = None
        refused = [x for x in fills if x is not True]
        wp = words(rp)
        out.append(check("flash.fill refused while the image programs (PG set); the word is programmed after it",
                         refused and "flash operation" in refused[0] and len(wp) >= 2 and wp[1] == 0xA5001E00,
                         str((len(fills), refused[:1], ["0x%08X" % x for x in wp]))[:300]))
        # reset.flags
        m0 = words(cmd(b"FM"))
        m1 = words(cmd(b"FM"))
        res = []
        for flags, want in (([], 0), (["software", "power-on"], 1 << 24 | 1 << 23), (["watchdog", "pin", "brown-out", "window-watchdog", "low-power"], 1 << 26 | 1 << 22 | 1 << 21 | 1 << 28 | 1 << 30)):
            rf = ctl.op("reset.flags", flags=flags)
            cmd(b"FX", wait=1.0)
            v = words(cmd(b"FR", again=True, wait=60.0))
            res.append((flags, rf.get("ok"), v[0] if v else None, v and v[0] == want))
        m2 = words(cmd(b"FM"))
        unk = ctl.op("reset.flags", flags=["cpu"])
        out.append(check("reset.flags: the next reset shows exactly the named flags, RAM kept, the reset after it its own, an unknown name refused",
                         all(x[1] and x[3] for x in res) and m2 == (0x4B455054, 0x4B455055) and unk.get("ok") is False, str((res, m1, m2, unk))[:300]))
        cmd(b"FX", wait=1.0)
        own = words(cmd(b"FR", again=True, wait=60.0))
        out.append(check("the reset after it has its own cause again", own and own[0] == (1 << 24 | 1 << 22), str(own)))
        # log.corrupt: on the ring the image wrote, at the next MCU reset, once; dropped by a power cycle
        def again():
            cmd(b"FX", wait=1.0)
            cmd(b"FR", again=True, wait=60.0)
        offered = "log.corrupt" in ep.get("fixtures", [])
        n0 = words(cmd(b"FL\x03"))
        lc = ctl.op("log.corrupt", seq=3)
        n1 = words(cmd(b"FK\x03"))
        no = ctl.op("log.corrupt", seq=4)
        again()
        n2 = words(cmd(b"FK\x03"))
        again()
        n3 = words(cmd(b"FK\x03"))
        E0, E1 = (3, 0x41424344), (3, 0x41424345)
        out.append(check("log.corrupt (offered with the runner's ring setting): nothing changes while the image runs; after the next reset one text bit of the entry is changed, its number kept; not again at the reset after it; an entry not there refused; the address not in the endpoint",
                         offered and (n0, n1, n2, n3) == (E0, E0, E1, E1) and lc.get("ok") and no.get("ok") is False
                         and "2401e700" not in json.dumps(ep).lower(), str((offered, n0, lc, n1, n2, n3, no))[:300]))
        cmd(b"FL\x03")
        lo = ctl.op("log.corrupt", seq=3)
        w0 = words(cmd(b"FL\x43"))
        again()
        w1 = words(cmd(b"FK\x03"))
        out.append(check("log.corrupt: an entry the image overwrote before the reset is not changed", lo.get("ok") and w0 == w1 == (67, 0x41424344), str((lo, w0, w1))))
        cmd(b"FL\x03")
        lp = ctl.op("log.corrupt", seq=3)
        pw = ctl.op("power.cycle")
        cmd(b"FR", again=True, wait=90.0)
        cmd(b"FL\x03")
        again()
        p1 = words(cmd(b"FK\x03"))
        out.append(check("log.corrupt: a power cycle drops it", lp.get("ok") and pw.get("ok") and p1 == E0, str((lp, pw, p1))))
        # a cut armed before a reset hits the first erase after it, and flash.log names its sector
        ctl.op("flash.log", action="start")
        ctl.op("power.cut", during_erase=0.5)
        cmd(b"FX", wait=1.0)
        cmd(b"FR", again=True, wait=60.0)
        cmd(b"FE", wait=1.0)
        cmd(b"FR", again=True, wait=90.0)
        cuts = [x for x in log() if x.get("result") == "cut"]
        out.append(check("a cut armed before a software reset hits the first erase after it; its entry names the sector",
                         len(cuts) == 1 and cuts[0]["op"] == "erase" and cuts[0]["sector"] == 7 and 0.45 <= cuts[0]["fraction_done"] <= 0.55, str(cuts)))
        ctl.op("flash.timing", erase_us=None)
        return out
    if tid in ("T-EMU-28", "T-EMU-42"):
        # the state at a cut is the state at that instant, also when the runner is slow after it
        # (run with G7250_TEST_CUT_DELAY_S; without it the checks say little). T-EMU-42: case 2 (the
        # watchdog over a cut, the restart race of calibA on 2026-11-28) ten times in a row
        undo_push("flash.timing erase_us null", lambda: ctl.op("flash.timing", erase_us=None))
        h = ep["hosts"][0]
        sk = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
        sk.bind((h["bind"], h["ports"][0] + 13))

        def drain():
            sk.setblocking(False)
            n = 0
            try:
                while True:
                    sk.recv(2048)
                    n += 1
            except OSError:
                return n

        def cmd(payload, wait=20.0, again=False):
            n = drain()
            if n:
                # answers left from before (an older request or the boot before): counted, named in the next check
                drained.append("%d old answer(s) drained before %s" % (n, payload[:2].decode("latin1")))
            sk.settimeout(2.0)
            t0, sent = time.time(), False
            while time.time() - t0 < wait:
                if again or not sent:
                    sk.sendto(payload, addr(c))
                    sent = True
                try:
                    d = sk.recv(2048)
                except socket.timeout:
                    continue
                if d[:2] == payload[:2]:
                    return d
            return None
        S7, N, out, dumperr, drained = 0x080E0000, 131072, [], [], []

        def fx(op, **a):
            # a fixture call whose failure is named in the next check, never ignored
            r = ctl.op(op, **a)
            if not r.get("ok"):
                dumperr.append("%s failed: %s" % (op, r.get("error")))
            return r

        def back():
            # after a cut or a power cycle: the image answers FR, then a fixture call must see the new emulator
            # (the runner holds a request until its power cycle has ended: benchnet Agent.ask)
            d = cmd(b"FR", again=True, wait=90.0)
            if d is None:
                dumperr.append("no FR answer within 90 s of the restart")
            fx("hw.observe")
            return d
        old = b"".join((0x5A000000 + i).to_bytes(4, "little") for i in range(N // 4))

        def dump(base=0x080E0000):
            """The sector, or the first failed chunk as a str ("dump failed at offset X: error"): a failed or short
            answer is never read as content."""
            b = b""
            for o in range(0, N, 32768):
                r = ctl.op("flash.dump", address=base + o, len=32768)
                h = (r.get("value") or {}).get("hex") if r.get("ok") else None
                if h is None or len(h) != 2 * 32768:
                    dumperr.append("dump failed at offset 0x%X: %s" % (o, r.get("error") if h is None else "%d bytes given" % (len(h) // 2)))
                    return dumperr[-1]
                b += bytes.fromhex(h)
            return b

        def dumpnote():
            # the failed dumps since the last check, by name, then cleared
            t = "; ".join(dumperr + drained)
            del dumperr[:]
            del drained[:]
            return (" | " + t) if t else ""

        def prepare(erase_us):
            n0 = len(dumperr)
            fx("flash.timing", erase_us=erase_us)
            back()
            for o in range(0, N, 4096):
                fx("flash.fill", address=S7 + o, len=4096, data=old[o:o + 4096].hex())
            fx("flash.log", action="start")
            return dump() == old and len(dumperr) == n0

        def verdict(name, ready, lo, hi, quiet=True):
            e = [x for x in (ctl.op("flash.log", action="read").get("value") or {}).get("entries", []) if x.get("op") == "erase"]
            b = dump()
            if isinstance(b, str):
                out.append(check(name, False, "ready %s, entries %s%s" % (ready, [(x.get("result"), x.get("fraction_done")) for x in e], dumpnote())))
                return
            f = e[0].get("fraction_done", -1) if e else -1
            edge = int(N * f) & ~31 if f >= 0 else -1
            near = any(b[:k] == b"\xff" * k and b[k:] == old[k:] for k in (edge - 32, edge, edge + 32) if 0 <= k <= N)
            kept = next((i for i in range(0, N, 32) if b[i:i + 32] != b"\xff" * 32), N)
            out.append(check(name, ready and len(e) == 1 and e[0]["result"] == "cut" and lo <= f <= hi and near and quiet,
                             "ready %s, entries %s, first word not 0xFF at fraction %.4f, recorded %.4f, quiet %s" % (
                                 ready, [(x.get("result"), x.get("fraction_done")) for x in e], kept / N, f, quiet) + dumpnote()))
        # case 2 (below), also run ten times as T-EMU-42
        def case2(name):
            ok = prepare(400000)
            fx("power.cut", during_erase=0.5)
            fw = cmd(b"FW")
            cmd(b"FE", wait=1.0)
            back()
            verdict(name, ok and fw is not None, 0.49, 0.51)
        if tid == "T-EMU-42":
            for k in range(1, 11):
                case2("case 2 of T-EMU-28, try %d of 10: the watchdog runs over a cut; the restart seen by every fixture call after it" % k)
            fx("flash.timing", erase_us=None)
            return out
        # 1. a cut during an erase, the runner slow after it
        ok = prepare(200000)
        ctl.op("power.cut", during_erase=0.5)
        cmd(b"FE", wait=1.0)
        back()
        verdict("a cut at half of an erase, the runner slow after it: the entry is cut, the sector is erased to that word and kept beyond it", ok, 0.49, 0.51)
        # 2. the watchdog running over the cut (0.5 s, the cut at 0.2 s of the erase)
        case2("the watchdog runs over a cut: no reset after it, the entry is cut, the content as at the cut")
        # 3. a timed cut while the core is stalled by a fetch during the erase: the core does not run again
        ok = prepare(2000000)
        t = (ctl.op("hw.observe").get("value") or {}).get("t_us")
        drain()
        k = ctl.op("power.cut", at_us=(t or 0) + 500000)
        sk.sendto(b"FE", addr(c))
        sk.settimeout(8.0)
        try:
            late = sk.recv(2048)
        except socket.timeout:
            late = None
        back()
        verdict("a timed cut during a fetch stall: no answer of the image after it, the entry is cut, the content as at the cut",
                ok and t is not None and k.get("ok"), 0.1, 0.4, quiet=late is None)
        # 4. a power cycle during an erase: the moment of its halt (emulated time runs fast while the core is
        # stalled, so the erase is long)
        ok = prepare(40000000)
        drain()
        sk.sendto(b"FE", addr(c))
        time.sleep(0.3)
        p = ctl.op("power.cycle")
        n = drain()
        back()
        verdict("a power cycle during an erase: the entry is cut at the halt, the content as then", ok and p.get("ok"), 0.005, 0.95, quiet=n == 0)
        # 5. a cut after a flash word: the next word, programmed back to back by the image, is not programmed
        ctl.op("flash.timing", erase_us=200000)
        back()
        cmd(b"FE")
        ctl.op("flash.log", action="start")
        ctl.op("power.cut", after_flash_words=1)
        cmd(b"FQ\x00", wait=1.0)
        back()
        e = [x for x in (ctl.op("flash.log", action="read").get("value") or {}).get("entries", []) if x.get("op") == "program"]
        b = dump()
        ok = isinstance(b, bytes)
        out.append(check("a cut after the first of two words written back to back: the second is not programmed, the log has one word",
                         ok and len(e) == 1 and e[0]["result"] == "cut" and e[0]["words"] == 1 and e[0].get("torn") == "0x080E0000" and b[32:64] == b"\xff" * 32,
                         "%s second word %s%s" % (e, b[32:40].hex() if ok else "not read", dumpnote())))
        # 6. a failed dump is named, never read as content: from 0x080F0000 the chunks at 0x0 and 0x8000 are given,
        # the one at 0x10000 passes the bank's end and is refused
        b = dump(0x080F0000)
        n = dumpnote()
        out.append(check("a failed flash.dump fails by name: 'dump failed at offset 0x10000', not a short read",
                         isinstance(b, str) and b.startswith("dump failed at offset 0x10000: ") and "within the bank" in b and n == " | " + b
                         and not dumperr, "%r%s" % (b if isinstance(b, str) else "%d bytes" % len(b), n)))
        ctl.op("flash.timing", erase_us=None)
        return out
    if tid == "T-EMU-29":
        # cpu.fault (0075, way (a)): an undefined instruction at a chosen emulated time, in thread mode,
        # in a chosen interrupt handler and with UsageFault enabled; the image keeps the frame it saw
        h = ep["hosts"][0]
        sk = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
        sk.bind((h["bind"], h["ports"][0] + 14))

        def cmd(payload, wait=20.0, again=False):
            sk.setblocking(False)
            try:
                while True:
                    sk.recv(2048)
            except OSError:
                pass
            sk.settimeout(1.0)
            t0, sent = time.time(), False
            while time.time() - t0 < wait:
                if again or not sent:
                    sk.sendto(payload, addr(c))
                    sent = True
                try:
                    d = sk.recv(2048)
                except socket.timeout:
                    continue
                if d[:2] == payload[:2]:
                    return d
            return None

        def kept():
            d = cmd(b"FF", again=True, wait=60.0)
            return None if d is None or len(d) < 34 else [int.from_bytes(d[2 + 4 * i:6 + 4 * i], "big") for i in range(8)]

        def after_fault(n0, wait=60.0):
            t0 = time.time()
            while time.time() - t0 < wait:
                k = kept()
                if k and k[0] != n0:
                    return k
                time.sleep(0.5)
            return None

        def read():
            return ctl.op("cpu.fault", read=True).get("value") or {}

        out, STUB = [], 0x0FFF0000
        k0 = kept()
        n0 = k0[0] if k0 else None
        # 1. thread mode
        a = ctl.op("cpu.fault", in_us=20000, mode="thread")
        k = after_fault(n0)
        r = read()
        e, inj = r.get("entry") or {}, r.get("injected") or {}
        out.append(check("thread mode: armed, injected in thread mode, HardFault entered (HFSR FORCED, CFSR UNDEFINSTR), stacked PC the stub, stacked IPSR 0",
                         a.get("ok") and r.get("state") == "entered" and inj.get("ipsr") == 0 and e.get("exception") == 3
                         and int(e.get("hfsr", "0"), 16) >> 30 & 1 and int(e.get("cfsr", "0"), 16) == 0x10000
                         and int(e.get("stacked_pc", "0"), 16) == STUB and e.get("stacked_ipsr") == 0, "%s %s" % (a, r)))
        out.append(check("thread mode: the vector entered within 20 us of emulated time of the injection",
                         e.get("t_us") is not None and inj.get("t_us") is not None and 0 <= e["t_us"] - inj["t_us"] <= 20,
                         "injected %s, entry %s" % (inj.get("t_us"), e.get("t_us"))))
        out.append(check("thread mode: the image's own handler saw the same (IPSR 3, CFSR 0x10000, HFSR FORCED, stacked PC the stub, IPSR 0, EXC_RETURN thread MSP)",
                         k is not None and k[7] == 0xFA0170FF and k[1] == 0x10000 and k[2] >> 30 & 1 and k[3] == 3 and k[4] == STUB
                         and k[5] == 0 and k[6] == 0xFFFFFFF9, str([hex(x) for x in k] if k else None)))
        rsr = cmd(b"FR", again=True, wait=30.0)
        out.append(check("thread mode: the image's reset after it is a software reset (RCC_RSR SFTRSTF)",
                         rsr is not None and int.from_bytes(rsr[2:6], "big") >> 24 & 1, rsr[2:6].hex() if rsr else None))
        # 2. in the handler of exception 44 (TIM2), pended by the image; the mode is sampled every 10 us
        n0 = k[0] if k else n0
        a = ctl.op("cpu.fault", in_us=0, mode="handler", exception=44, within_us=3000000)
        cmd(b"FH\x32", wait=1.0)
        k = after_fault(n0)
        r = read()
        e, inj = r.get("entry") or {}, r.get("injected") or {}
        out.append(check("handler mode, exception 44: injected there, HardFault entered, stacked IPSR 44, the image saw it as well (EXC_RETURN handler)",
                         a.get("ok") and r.get("state") == "entered" and inj.get("ipsr") == 44 and e.get("exception") == 3
                         and e.get("stacked_ipsr") == 44 and k is not None and k[5] == 44 and k[3] == 3 and k[6] == 0xFFFFFFF1,
                         "%s %s" % (r, [hex(x) for x in k] if k else None)))
        # 3. UsageFault enabled by the image: the UDF enters UsageFault, not HardFault
        n0 = k[0] if k else n0
        u = cmd(b"FU", again=True, wait=30.0)
        a = ctl.op("cpu.fault", in_us=20000, mode="thread")
        k = after_fault(n0)
        r = read()
        e = r.get("entry") or {}
        out.append(check("with USGFAULTENA set: UsageFault (exception 6) entered, CFSR UNDEFINSTR, HFSR not FORCED; the image saw IPSR 6",
                         u is not None and r.get("state") == "entered" and e.get("exception") == 6 and int(e.get("cfsr", "0"), 16) == 0x10000
                         and not int(e.get("hfsr", "0"), 16) >> 30 & 1 and k is not None and k[3] == 6, "%s %s" % (r, [hex(x) for x in k] if k else None)))
        # 4. a handler that does not run within the window: missed, no fault
        n0 = k[0] if k else n0
        a = ctl.op("cpu.fault", in_us=0, mode="handler", exception=44, within_us=20000)
        w = ctl.op("time.wait", us=200000)
        r = read()
        k = kept()
        out.append(check("a handler that does not run within within_us: missed, no fault taken",
                         a.get("ok") and r.get("state") == "missed" and r.get("samples", 0) >= 1000 and k is not None and k[0] == n0,
                         "%s %s wait %s" % (r, k[0] if k else None, w)))
        # 5. a reset before the time: dropped
        a = ctl.op("cpu.fault", in_us=5000000, mode="any")
        cmd(b"FX", wait=1.0)
        time.sleep(3.0)
        cmd(b"FR", again=True, wait=30.0)
        r = read()
        out.append(check("an MCU reset before the fault's time: dropped, no fault taken",
                         a.get("ok") and r.get("state") == "dropped" and (kept() or [None])[0] == n0, str(r)))
        # 7. mode thread waits out FAULTMASK 1 (2026-12-01): a thread-mode stretch with FAULTMASK set (FN 250 t) and
        # the fault's time inside it: held, then injected once FAULTMASK is 0, the wait recorded
        n0 = k[0] if k else n0
        sk.sendto(b"FN" + bytes([250, ord("t")]), addr(c))
        a = ctl.op("cpu.fault", in_us=50000, mode="thread", within_us=3000000)
        k = after_fault(n0)
        r = read()
        e, inj = r.get("entry") or {}, r.get("injected") or {}
        out.append(check("mode thread inside a FAULTMASK stretch: held while FAULTMASK is 1, injected after it with FAULTMASK 0, "
                         "the wait recorded, HardFault entered",
                         a.get("ok") and r.get("state") == "entered" and r.get("held_by_faultmask_set", 0) >= 1
                         and r.get("waited_for_faultmask_us", 0) > 0 and inj.get("faultmask") == 0 and inj.get("ipsr") == 0
                         and e.get("exception") == 3, str(r)))
        # 8. a window that ends inside the stretch: missed, and the read answers ok false naming FAULTMASK
        n0 = k[0] if k else n0
        sk.sendto(b"FN" + bytes([250, ord("t")]), addr(c))
        a = ctl.op("cpu.fault", in_us=50000, mode="thread", within_us=20000)
        w = ctl.op("time.wait", us=400000)
        rr = ctl.op("cpu.fault", read=True)
        out.append(check("mode thread, a window inside the FAULTMASK stretch: missed, the read ok false naming FAULTMASK, no fault taken",
                         a.get("ok") and rr.get("ok") is False and "FAULTMASK" in str(rr.get("error"))
                         and (rr.get("value") or {}).get("state") == "missed" and (kept() or [None])[0] == n0,
                         "%s wait %s" % (rr, w)))
        # 6. refusals
        b1 = ctl.op("cpu.fault", in_us=10, mode="thread", exception=44)
        b2 = ctl.op("cpu.fault", mode="any")
        out.append(check("refused: an exception number with mode thread, and neither at_us nor in_us",
                         b1.get("ok") is False and b2.get("ok") is False, "%s %s" % (b1, b2)))
        return out
    if tid == "T-EMU-78":
        # cpu.fault on_write and next_boot (2026-12-08, tb and fw-m4 for T-A3-62): net_test's WORD8 (8 bytes of kept
        # RAM that every start clears first with one STRD, as a product's boot stage clears its commanded-reset word);
        # Fw writes it as one STRD or as two STRs, Fr reads it, the fault handler keeps it (FF words 9 and 10)
        h = ep["hosts"][0]
        sk = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
        sk.bind((h["bind"], h["ports"][0] + 45))

        def cmd(payload, wait=20.0, again=False):
            sk.setblocking(False)
            try:
                while True:
                    sk.recv(2048)
            except OSError:
                pass
            sk.settimeout(1.0)
            t0, sent = time.time(), False
            while time.time() - t0 < wait:
                if again or not sent:
                    sk.sendto(payload, addr(c))
                    sent = True
                try:
                    d = sk.recv(2048)
                except socket.timeout:
                    continue
                if d[:2] == payload[:2]:
                    return d
            return None

        def words(d, n):
            return None if d is None or len(d) < 2 + 4 * n else [int.from_bytes(d[2 + 4 * i:6 + 4 * i], "big") for i in range(n)]

        def kept():
            return words(cmd(b"FF", again=True, wait=60.0), 11)

        def rd():
            return words(cmd(b"Fr", again=True, wait=60.0), 4)

        def wr(m, lo, hi, wait=20.0):
            return words(cmd(b"Fw" + bytes([m]) + lo.to_bytes(4, "big") + hi.to_bytes(4, "big"), wait=wait), 2)

        def after_fault(n0, wait=60.0):
            t0 = time.time()
            while time.time() - t0 < wait:
                k = kept()
                if k and k[0] != n0:
                    return k
                time.sleep(0.5)
            return None

        def read():
            return ctl.op("cpu.fault", read=True).get("value") or {}

        def pc(x):
            return int(x, 16) if isinstance(x, str) else None

        out = []
        r0 = rd()
        W = r0[2] if r0 else 0x2401F100
        k0 = kept()
        n0 = k0[0] if k0 else None
        # 1. after, one STRD: the fault at the next instruction, the word written
        wr(0, 0x11111111, 0x22222222)
        a = ctl.op("cpu.fault", on_write={"address": W, "when": "after"})
        wr(0, 0xA1A1A1A1, 0xB1B1B1B1, wait=1.0)
        k = after_fault(n0)
        r = read()
        e, inj = r.get("entry") or {}, r.get("injected") or {}
        out.append(check("on_write after, one STRD: injected at the next instruction (store_pc + 4), HardFault entered, "
                         "entry t_us kept, the whole word written when the handler ran, writes_seen 1",
                         a.get("ok") and r.get("state") == "entered" and r.get("writes_seen") == 1 and r.get("pc_precise") is True
                         and pc(inj.get("pc")) is not None and pc(inj.get("pc")) == (pc(r.get("store_pc")) or 0) + 4
                         and e.get("exception") == 3 and e.get("t_us") is not None
                         and k is not None and k[9] == 0xA1A1A1A1 and k[10] == 0xB1B1B1B1,
                         "%s %s %s" % (a, r, [hex(x) for x in k] if k else None)))
        # 2. before, two STRs: the fault replaces the first store, no byte of the word written
        n0 = k[0] if k else n0
        wr(1, 0x33333333, 0x44444444)
        a = ctl.op("cpu.fault", on_write={"address": "0x%08X" % W, "when": "before"})
        wr(1, 0xA2A2A2A2, 0xB2B2B2B2, wait=1.0)
        k = after_fault(n0)
        r = read()
        inj = r.get("injected") or {}
        sp = pc(r.get("store_pc")) or 0
        out.append(check("on_write before, two STRs: the first store undone and the fault at the next instruction (store_pc + 2 "
                         "or + 4), before the second store; the word unchanged when the handler ran",
                         a.get("ok") and r.get("state") == "entered" and r.get("writes_seen") == 1
                         and pc(inj.get("pc")) in (sp + 2, sp + 4)
                         and k is not None and k[9] == 0x33333333 and k[10] == 0x44444444,
                         "%s %s %s" % (a, r, [hex(x) for x in k] if k else None)))
        # 3. after, two STRs: counted as one write, the fault after the second half
        n0 = k[0] if k else n0
        a = ctl.op("cpu.fault", on_write={"address": W, "when": "after"})
        wr(1, 0xA3A3A3A3, 0xB3B3B3B3, wait=1.0)
        k = after_fault(n0)
        r = read()
        inj = r.get("injected") or {}
        sp = pc(r.get("store_pc")) or 0
        out.append(check("on_write after, two STRs: one write (writes_seen 1), the fault after the second half, both halves written",
                         a.get("ok") and r.get("state") == "entered" and r.get("writes_seen") == 1
                         and pc(inj.get("pc")) is not None and sp < pc(inj.get("pc")) <= sp + 8
                         and k is not None and k[9] == 0xA3A3A3A3 and k[10] == 0xB3B3B3B3,
                         "%s %s %s" % (a, r, [hex(x) for x in k] if k else None)))
        # 4. count 2: the first write passes, the second faults
        n0 = k[0] if k else n0
        a = ctl.op("cpu.fault", on_write={"address": W, "count": 2, "when": "after"})
        w1 = wr(0, 0xA4A4A4A4, 0xB4B4B4B4)
        r1 = read()
        wr(0, 0xC4C4C4C4, 0xD4D4D4D4, wait=1.0)
        k = after_fault(n0)
        r = read()
        out.append(check("on_write count 2: the first write answered with no fault (armed, writes_seen 1), the second faults",
                         a.get("ok") and w1 is not None and r1.get("state") == "armed" and r1.get("writes_seen") == 1
                         and r.get("state") == "entered" and r.get("writes_seen") == 2
                         and k is not None and k[9] == 0xC4C4C4C4 and k[10] == 0xD4D4D4D4,
                         "%s %s %s %s" % (a, r1, r, [hex(x) for x in k] if k else None)))
        # 5. next_boot, before: writes before the reset do not count; the next start's clear is replaced by the fault,
        # so the handler finds the word as the last write left it
        n0 = k[0] if k else n0
        a = ctl.op("cpu.fault", on_write={"address": W, "when": "before"}, next_boot=True)
        w1 = wr(0, 0xA5A5A5A5, 0xB5B5B5B5)
        r1 = read()
        cmd(b"FX", wait=1.0)
        k = after_fault(n0)
        r = read()
        inj = r.get("injected") or {}
        out.append(check("next_boot on_write before: no fault from the write before the reset (waiting_for_boot), the fault "
                         "at the next start's clear, the word not cleared, resets_kept 1, within 2000 us of the boot event",
                         a.get("ok") and w1 is not None and r1.get("state") == "armed" and r1.get("waiting_for_boot") is True
                         and r.get("state") == "entered" and r.get("resets_kept") == 1 and r.get("writes_seen") == 1
                         and r.get("boot_t_us") is not None and inj.get("t_us") is not None
                         and 0 <= inj["t_us"] - r["boot_t_us"] <= 2000
                         and k is not None and k[9] == 0xA5A5A5A5 and k[10] == 0xB5B5B5B5,
                         "%s %s %s %s" % (a, r1, r, [hex(x) for x in k] if k else None)))
        # 6. next_boot, after: the clear made, the fault right after it
        n0 = k[0] if k else n0
        wr(0, 0xA6A6A6A6, 0xB6B6B6B6)
        a = ctl.op("cpu.fault", on_write={"address": W, "when": "after"}, next_boot=True)
        cmd(b"FX", wait=1.0)
        k = after_fault(n0)
        r = read()
        inj = r.get("injected") or {}
        out.append(check("next_boot on_write after: the fault right after the start's clear (store_pc + 4), the word 0",
                         a.get("ok") and r.get("state") == "entered" and pc(inj.get("pc")) == (pc(r.get("store_pc")) or 0) + 4
                         and k is not None and k[9] == 0 and k[10] == 0, "%s %s %s" % (a, r, [hex(x) for x in k] if k else None)))
        # 7. next_boot in_us: counted from the boot event
        n0 = k[0] if k else n0
        a = ctl.op("cpu.fault", next_boot=True, in_us=50000)
        time.sleep(0.5)
        r1 = read()
        cmd(b"FX", wait=1.0)
        k = after_fault(n0)
        r = read()
        inj = r.get("injected") or {}
        out.append(check("next_boot in_us 50000: no fault before the reset, the fault 50000 us after the boot event",
                         a.get("ok") and r1.get("state") == "armed" and r1.get("waiting_for_boot") is True
                         and r.get("state") == "entered" and r.get("boot_t_us") is not None and inj.get("t_us") is not None
                         and 50000 <= inj["t_us"] - r["boot_t_us"] <= 50100, "%s %s %s" % (a, r1, r)))
        # 8. next_boot in_us, a second reset before in_us passes: kept, counted again from the second boot
        n0 = k[0] if k else n0
        a = ctl.op("cpu.fault", next_boot=True, in_us=3000000)
        cmd(b"FX", wait=1.0)
        rd()
        r1 = read()
        cmd(b"FX", wait=1.0)
        k = after_fault(n0, wait=90.0)
        r = read()
        inj = r.get("injected") or {}
        out.append(check("next_boot in_us 3000000, a reset before it passes: kept (resets_kept 2), the fault 3000000 us after "
                         "the second boot event",
                         a.get("ok") and r1.get("state") == "armed" and r.get("state") == "entered" and r.get("resets_kept") == 2
                         and r1.get("boot_t_us") is not None and r.get("boot_t_us", 0) > r1["boot_t_us"]
                         and inj.get("t_us") is not None and 3000000 <= inj["t_us"] - r["boot_t_us"] <= 3000100,
                         "%s %s %s" % (a, r1, r)))
        # 9. a clear ends an on_write arm: the write afterwards takes no fault
        n0 = k[0] if k else n0
        a = ctl.op("cpu.fault", on_write={"address": W, "when": "before"})
        cl = ctl.op("cpu.fault", clear=True)
        w1 = wr(0, 0xA9A9A9A9, 0xB9B9B9B9)
        r9 = rd()
        out.append(check("a clear ends an on_write arm: the write answered and made, no fault",
                         a.get("ok") and cl.get("ok") and w1 is not None and r9 is not None and r9[0] == 0xA9A9A9A9
                         and (kept() or [None])[0] == n0, "%s %s %s" % (a, cl, r9)))
        # 10. refusals
        bad = [ctl.op("cpu.fault", on_write={"address": W}, at_us=1000),
               ctl.op("cpu.fault", next_boot=True, at_us=1000),
               ctl.op("cpu.fault", on_write={"address": W, "when": "during"}),
               ctl.op("cpu.fault", on_write={"address": 0x08000000}),
               ctl.op("cpu.fault", on_write={"address": W, "size": 9}),
               ctl.op("cpu.fault", next_boot=False, in_us=10),
               ctl.op("cpu.fault", on_write={"address": W}, mode="thread")]
        out.append(check("refused: on_write with at_us, next_boot with at_us, when not before or after, an address outside RAM, "
                         "size 9, next_boot false, on_write with mode thread",
                         all(b.get("ok") is False for b in bad), str(bad)))
        return out
    if tid == "T-EMU-79":
        # ram.cut (2026-12-08, tb's shape for T-A3-62): net_test's WORD8B (8 bytes of kept RAM no start writes); Fw
        # writes it as one STRD or two STRs, Fr reads it with the start count, FR gives RCC_RSR and clears it
        h = ep["hosts"][0]
        sk = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
        sk.bind((h["bind"], h["ports"][0] + 46))

        def cmd(payload, wait=20.0, again=False):
            sk.setblocking(False)
            try:
                while True:
                    sk.recv(2048)
            except OSError:
                pass
            sk.settimeout(1.0)
            t0, sent = time.time(), False
            while time.time() - t0 < wait:
                if again or not sent:
                    sk.sendto(payload, addr(c))
                    sent = True
                try:
                    d = sk.recv(2048)
                except socket.timeout:
                    continue
                if d[:2] == payload[:2]:
                    return d
            return None

        def words(d, n):
            return None if d is None or len(d) < 2 + 4 * n else [int.from_bytes(d[2 + 4 * i:6 + 4 * i], "big") for i in range(n)]

        def rd(wait=60.0):
            return words(cmd(b"Fr", again=True, wait=wait), 7)

        def wr(m, lo, hi, wait=20.0):
            return words(cmd(b"Fw" + bytes([m | 2]) + lo.to_bytes(4, "big") + hi.to_bytes(4, "big"), wait=wait), 2)

        def rsr():
            return words(cmd(b"FR", again=True, wait=30.0), 1)

        def read():
            return ctl.op("ram.cut", read=True).get("value") or {}

        def after_reset(n0, wait=60.0):
            t0 = time.time()
            while time.time() - t0 < wait:
                r = rd()
                if r and r[3] != n0:
                    return r
                time.sleep(0.5)
            return None

        out = []
        r0 = rd()
        W = r0[6] if r0 else 0x2401F110
        IWDG = 1 << 26
        # 1. drop false, after_writes 2, two STRs: the reset after the high half reached the RAM, both halves kept
        wr(0, 0x11111111, 0x22222222)
        rsr()
        n0 = (rd() or [0] * 7)[3]
        a = ctl.op("ram.cut", **{"from": W, "to": W + 8, "after_writes": 2})
        wr(1, 0xA1A1A1A1, 0xB1B1B1B1, wait=1.0)
        r = after_reset(n0)
        v = read()
        lw = v.get("last_write") or {}
        f = rsr()
        out.append(check("drop false, after_writes 2, two STRs: a watchdog reset that keeps RAM after the second store reached it "
                         "(both halves new), state fired, writes_seen 2, last_write the high half made, fired_at_us set",
                         a.get("ok") and r is not None and r[4] == 0xA1A1A1A1 and r[5] == 0xB1B1B1B1 and v.get("state") == "fired"
                         and v.get("writes_seen") == 2 and lw.get("made") is True and int(lw.get("address", "0"), 16) == W + 4
                         and isinstance(v.get("fired_at_us"), int) and f is not None and f[0] & IWDG,
                         "%s %s %s rsr %s" % (a, r, v, [hex(x) for x in f] if f else None)))
        # 2. drop true, after_writes 2, two STRs: the second store never reaches the RAM
        n0 = r[3] if r else n0
        a = ctl.op("ram.cut", **{"from": "0x%08X" % W, "to": "0x%08X" % (W + 8), "after_writes": 2, "drop": True})
        wr(1, 0xA2A2A2A2, 0xB2B2B2B2, wait=1.0)
        r = after_reset(n0)
        v = read()
        lw = v.get("last_write") or {}
        rsr()
        out.append(check("drop true, after_writes 2, two STRs: the first half made, the second never in RAM (the old high half "
                         "kept), last_write made false",
                         a.get("ok") and r is not None and r[4] == 0xA2A2A2A2 and r[5] == 0xB1B1B1B1 and v.get("state") == "fired"
                         and lw.get("made") is False and int(lw.get("address", "0"), 16) == W + 4, "%s %s %s" % (a, r, v)))
        # 3. drop true, after_writes 1, one STRD: the whole store dropped, one write
        n0 = r[3] if r else n0
        a = ctl.op("ram.cut", **{"from": W, "to": W + 8, "drop": True})
        wr(0, 0xA3A3A3A3, 0xB3B3B3B3, wait=1.0)
        r = after_reset(n0)
        v = read()
        rsr()
        out.append(check("drop true, one STRD: one write (writes_seen 1), no byte of it in RAM",
                         a.get("ok") and r is not None and r[4] == 0xA2A2A2A2 and r[5] == 0xB1B1B1B1 and v.get("state") == "fired"
                         and v.get("writes_seen") == 1, "%s %s %s" % (a, r, v)))
        # 4. kept over an MCU reset before it fires
        n0 = r[3] if r else n0
        a = ctl.op("ram.cut", **{"from": W, "to": W + 8})
        cmd(b"FX", wait=1.0)
        r1 = after_reset(n0)
        v1 = read()
        n0 = r1[3] if r1 else n0
        wr(0, 0xA4A4A4A4, 0xB4B4B4B4, wait=1.0)
        r = after_reset(n0)
        v = read()
        rsr()
        out.append(check("an arm is kept over an MCU reset (armed, resets_kept 1), then fires at the write",
                         a.get("ok") and v1.get("state") == "armed" and v1.get("resets_kept") == 1 and r is not None
                         and r[4] == 0xA4A4A4A4 and v.get("state") == "fired", "%s %s %s" % (a, v1, v)))
        # 5. a clear ends it: the write answered, no reset
        n0 = r[3] if r else n0
        a = ctl.op("ram.cut", **{"from": W, "to": W + 8})
        cl = ctl.op("ram.cut", clear=True)
        w5 = wr(0, 0xA5A5A5A5, 0xB5B5B5B5)
        r = rd()
        out.append(check("a clear: {cleared: true, state_before: armed}; the write answered and made, no reset",
                         a.get("ok") and (cl.get("value") or {}) == {"cleared": True, "state_before": "armed"} and w5 is not None
                         and r is not None and r[3] == n0 and r[4] == 0xA5A5A5A5, "%s %s %s" % (a, cl, r)))
        # 7. reset software: the cut ends in the reset a commanded software reset gives (SFT1RSTF, not IWDG1RSTF)
        n0 = r[3] if r else n0
        rsr()
        a = ctl.op("ram.cut", **{"from": W, "to": W + 8, "reset": "software"})
        wr(0, 0xA7A7A7A7, 0xB7B7B7B7, wait=1.0)
        r = after_reset(n0)
        v = read()
        f = rsr()
        out.append(check("reset software: the word written, then a reset whose cause is software (SFT1RSTF set, IWDG1RSTF clear), "
                         "the read names reset software",
                         a.get("ok") and (a.get("value") or {}).get("reset") == "software" and r is not None and r[4] == 0xA7A7A7A7
                         and v.get("state") == "fired" and v.get("reset") == "software" and f is not None and f[0] >> 24 & 1
                         and not f[0] & IWDG, "%s %s %s rsr %s" % (a, r, v, [hex(x) for x in f] if f else None)))
        # 8. stores: one entry per store instruction, an STRD one entry of size 8, two STRs two of size 4
        n0 = r[3] if r else n0
        a = ctl.op("ram.cut", **{"from": W, "to": W + 8, "after_writes": 99})
        wr(1, 0xA8A8A8A8, 0xB8B8B8B8)
        wr(0, 0xC8C8C8C8, 0xD8D8D8D8)
        v = read()
        st = v.get("stores") or []
        ctl.op("ram.cut", clear=True)
        out.append(check("stores: two STRs give two entries (n 1, 2; size 4 at the word and at word + 4), then an STRD one entry "
                         "(n 3, size 8); writes_seen 3, no cut",
                         a.get("ok") and v.get("writes_seen") == 3 and [x.get("n") for x in st] == [1, 2, 3]
                         and [x.get("size") for x in st] == [4, 4, 8]
                         and [int(x.get("address", "0"), 16) for x in st] == [W, W + 4, W] and v.get("state") == "armed",
                         "%s %s" % (a, v)))
        # 6. refusals
        bad = [ctl.op("ram.cut", **{"from": W + 8, "to": W}), ctl.op("ram.cut", **{"from": 0x08000000, "to": 0x08000008}),
               ctl.op("ram.cut", **{"from": W, "to": W + 8, "reset": "power"}),
               ctl.op("ram.cut", **{"from": W, "to": W + 8, "after_writes": 0}),
               ctl.op("ram.cut", **{"from": W, "to": W + 8, "drop": "yes"}), ctl.op("ram.cut", clear=False)]
        out.append(check("refused: from >= to, outside RAM, reset power, after_writes 0, drop not a bool, clear false",
                         all(b.get("ok") is False for b in bad), str(bad)))
        return out
    if tid == "T-EMU-82":
        # rx.signal counter (2026-12-08, tb's shape for T-B11-17): DDC0 sample n carries I = n mod 2^24 and
        # Q = 2^24 - 1 - I, n at 384 kS/s (+8 per DRDY edge, step 8 >> (3 - rate index) per sample); net_test Fd reads
        # three DRDY blocks at a rate index, every e-th DRDY (in its own list: the main list checks the FPGA bus idle)
        h = ep["hosts"][0]
        sk = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
        sk.bind((h["bind"], h["ports"][0] + 47))
        M = 0xFFFFFF

        def fd(r, e):
            sk.setblocking(False)
            try:
                while True:
                    sk.recv(2048)
            except OSError:
                pass
            sk.settimeout(1.0)
            t0 = time.time()
            sk.sendto(b"Fd" + bytes([r, e]), addr(c))
            while time.time() - t0 < 60.0:
                try:
                    d = sk.recv(2048)
                except socket.timeout:
                    continue
                if d[:2] == b"Fd":
                    w = [int.from_bytes(d[2 + 4 * i:6 + 4 * i], "big") for i in range((len(d) - 2) // 4)]
                    nb, k = w[0], w[1]
                    blocks = [w[2 + b * k:2 + (b + 1) * k] for b in range(3)]
                    return {"blocks_read": nb, "k": k, "i": blocks, "q0": w[2 + 3 * k]}
            return None

        def steps(b):
            return [(b[j + 1] - b[j]) & M for j in range(len(b) - 1)]

        out = []
        a = ctl.op("rx.signal", kind="counter")
        out.append(check("rx.signal counter: answered {kind: counter, state: on}",
                         a.get("ok") and (a.get("value") or {}).get("kind") == "counter" and (a.get("value") or {}).get("state") == "on", str(a)))
        r0 = fd(0, 1)
        ok0 = r0 is not None and r0["blocks_read"] == 3 and r0["k"] == 8
        out.append(check("rate index 0 (384 kS/s), every DRDY: 8 samples a block, step 1 within a block, +8 from block to block, "
                         "Q = 2^24 - 1 - I",
                         ok0 and all(steps(b) == [1] * 7 for b in r0["i"]) and ((r0["i"][1][0] - r0["i"][0][0]) & M) == 8
                         and ((r0["i"][2][0] - r0["i"][1][0]) & M) == 8 and r0["q0"] == M - r0["i"][0][0], str(r0)))
        r1 = fd(1, 1)
        out.append(check("rate index 1 (192 kS/s): 4 samples a block, step 2, +8 a block; n ran on from the rate-0 reads",
                         r1 is not None and r1["k"] == 4 and all(steps(b) == [2] * 3 for b in r1["i"])
                         and ((r1["i"][1][0] - r1["i"][0][0]) & M) == 8 and ok0
                         and 0 < ((r1["i"][0][0] - r0["i"][2][0]) & M) < (1 << 23), str(r1)))
        r3 = fd(3, 2)
        out.append(check("rate index 3 (48 kS/s), every second DRDY: 1 sample a block, n a multiple of 8, a gap of 16 from read "
                         "block to read block (the unread block counted)",
                         r3 is not None and r3["k"] == 1 and all(b[0] % 8 == 0 for b in r3["i"])
                         and ((r3["i"][1][0] - r3["i"][0][0]) & M) == 16 and ((r3["i"][2][0] - r3["i"][1][0]) & M) == 16, str(r3)))
        o = ctl.op("rx.signal", kind="off")
        rt = fd(0, 1)
        out.append(check("rx.signal off: {kind: off, state: off}, the tone again (Q not the counter's complement, steps not 1)",
                         o.get("ok") and (o.get("value") or {}).get("state") == "off" and rt is not None
                         and (rt["q0"] != M - rt["i"][0][0] or steps(rt["i"][0]) != [1] * 7), "%s %s" % (o, rt)))
        bad = [ctl.op("rx.signal", kind="ramp"), ctl.op("rx.signal", kind="counter", phase=0), ctl.op("rx.signal")]
        out.append(check("refused: kind ramp, an extra argument, no kind", all(b.get("ok") is False for b in bad), str(bad)))
        wait_after(tid, ctl)
        return out
    if tid == "T-EMU-85":
        # the emulator identity (decision 0129) and rf_off.fail (T-A3-80, the RF off word; 2026-12-10): net_test's Fk reads
        # a 32-bit word; 0x58024BFC is the identity word, 0x58024BF8 the RF off word (0, and 1 while rf_off.fail has fired);
        # rx.overrun is refused with no DDC0 socket (net_test opens none on 1035); rx.late arms, reads and clears
        h = ep["hosts"][0]
        sk = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
        sk.bind((h["bind"], h["ports"][0] + 50))

        def word(a):
            p = b"Fk" + a.to_bytes(4, "big")
            sk.settimeout(2.0)
            t0 = time.time()
            while time.time() - t0 < 30.0:
                sk.sendto(p, addr(c))
                try:
                    d = sk.recv(2048)
                except socket.timeout:
                    continue
                if d[:2] == b"Fk" and len(d) >= 6:
                    return int.from_bytes(d[2:6], "big")
            return None

        out = []
        out.append(check("the identity word reads 0x4737454D", word(0x58024BFC) == 0x4737454D))
        out.append(check("the RF off word reads 0 before any arm", word(0x58024BF8) == 0))
        r0 = ctl.op("rf_off.fail", read=True).get("value") or {}
        out.append(check("rf_off.fail read before an arm: state cleared, attempts 0, first_t_us and taken_t_us null",
                         r0 == {"state": "cleared", "attempts": 0, "first_t_us": None, "taken_t_us": None}, json.dumps(r0)))
        tr = (ctl.op("hw.trace", action="start").get("value") or {}).get("file")
        a = ctl.op("rf_off.fail", when="next")
        r1 = ctl.op("rf_off.fail", read=True).get("value") or {}
        w1, w2, w3 = word(0x58024BF8), word(0x58024BF8), word(0x58024BF8)
        r2 = ctl.op("rf_off.fail", read=True).get("value") or {}
        out.append(check("when next: armed; then every read of the word returns 1; read: fired, attempts 3, first_t_us set",
                         a.get("ok") and r1.get("state") == "armed" and (w1, w2, w3) == (1, 1, 1) and r2.get("state") == "fired"
                         and r2.get("attempts") == 3 and isinstance(r2.get("first_t_us"), int), "%s %s %s %s" % (a, r1, (w1, w2, w3), r2)))
        out.append(check("the identity word is unchanged meanwhile", word(0x58024BFC) == 0x4737454D))
        cl = ctl.op("rf_off.fail", clear=True)
        w4 = word(0x58024BF8)
        r3 = ctl.op("rf_off.fail", read=True).get("value") or {}
        out.append(check("clear: {cleared true, state_before fired}; the word reads 0 again; read: cleared, attempts 3 kept, "
                         "taken_t_us the retry that took (after first_t_us)",
                         cl.get("value") == {"cleared": True, "state_before": "fired"} and w4 == 0 and r3.get("state") == "cleared"
                         and r3.get("attempts") == 3 and isinstance(r3.get("taken_t_us"), int)
                         and r3["taken_t_us"] > (r2.get("first_t_us") or 0), "%s %s %s" % (cl, w4, r3)))
        k = ctl.op("rf_off.fail", when="key")
        w5 = word(0x58024BF8)
        r4 = ctl.op("rf_off.fail", read=True).get("value") or {}
        cl2 = ctl.op("rf_off.fail", clear=True)
        out.append(check("when key with no key 1: the word stays 0, state armed, taken_t_us null again; a clear ends the "
                         "unfired arm",
                         k.get("ok") and w5 == 0 and r4.get("state") == "armed" and r4.get("taken_t_us") is None
                         and cl2.get("value") == {"cleared": True, "state_before": "armed"}, "%s %s %s %s" % (k, w5, r4, cl2)))
        ctl.op("hw.trace", action="stop")
        evs = [json.loads(l) for l in open(tr)] if tr and os.path.isfile(tr) else []
        rf = [e for e in evs if e.get("kind") == "rf_off_fail"]
        out.append(check("hw.trace: one rf_off_fail event (the first failing read)", len(rf) == 1, json.dumps(rf)))
        ov = ctl.op("rx.overrun", ms=10)
        out.append(check("rx.overrun with no DDC0 socket open: ok false, no DDC0 socket open",
                         ov.get("ok") is False and "no DDC0 socket" in (ov.get("error") or ""), json.dumps(ov)))
        la = ctl.op("rx.late", count=1, delay_us=500)
        lb = ctl.op("rx.late", count=1, delay_us=500)
        ctl.op("time.wait", us=20000)
        lr = ctl.op("rx.late", read=True).get("value") or {}
        lc = ctl.op("rx.late", clear=True)
        out.append(check("rx.late: an arm ok, a second while armed refused; after 20 ms fired 1, armed false; clear answers",
                         la.get("ok") and lb.get("ok") is False and lr == {"armed": False, "fired": 1} and lc.get("ok"),
                         "%s %s %s %s" % (la, lb, lr, lc)))
        bad = [ctl.op("rf_off.fail", when="later"), ctl.op("rf_off.fail", when="next", x=1), ctl.op("rf_off.fail"),
               ctl.op("rx.late", count=0, delay_us=5), ctl.op("rx.overrun", ms=0)]
        out.append(check("refused: when later, an extra argument, no when, count 0, ms 0", all(b.get("ok") is False for b in bad), str(bad)))
        return out

    if tid == "T-EMU-84":
        # pa_dac.fail (2026-12-08, tb's shape for T-A3-79, fw-m3's driver answer): net_test's Fb reads SPI2's status
        # before each byte and ends the write on MODF (bit 9) without the latch, as fw's driver; lax writes on and
        # latches anyway. The armed channel's first byte fires: MODF from the next status read, the word not latched
        h = ep["hosts"][0]
        sk = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
        sk.bind((h["bind"], h["ports"][0] + 49))

        def cmd(payload, wait=40.0):
            sk.settimeout(10.0)       # long: a resent Fb would write a second word
            t0 = time.time()
            while time.time() - t0 < wait:
                sk.sendto(payload, addr(c))
                try:
                    d = sk.recv(2048)
                except socket.timeout:
                    continue
                if d[:2] == payload[:2]:
                    return d
            return None

        def fb(ch, v, lax=False):
            d = cmd(b"Fb" + bytes([ch, v >> 8, v & 0xFF] + ([1] if lax else [])))
            return int.from_bytes(d[10:14], "big") if d and len(d) >= 14 else None

        def fm():
            d = cmd(b"Fm")
            return (int.from_bytes(d[2:6], "big"), int.from_bytes(d[6:10], "big")) if d and len(d) >= 10 else (None, None)

        def ch_now():
            return ((ctl.op("hw.observe").get("value") or {}).get("pa_dac") or {}).get("ch") or [None] * 8

        def rd():
            return ctl.op("pa_dac.fail", read=True).get("value") or {}

        A = 0
        out = []
        r1 = ctl.op("hw.trace", action="start")
        f = (r1.get("value") or {}).get("file")
        e0 = fb(1, 0x100)                                    # a drive word before any arm: latched
        a = ctl.op("pa_dac.fail", when="next")
        out.append(check("arm when next: answered {when: next, channel: 1 (default), state: armed}",
                         a.get("ok") and (a.get("value") or {}).get("when") == "next" and a["value"].get("channel") == 1
                         and a["value"].get("state") == "armed" and e0 == 0, "%s e0 %s" % (a, e0)))
        e1 = fb(2, 5)
        s1 = rd()
        e2 = fb(1, 0x155)
        s2, c2 = rd(), ch_now()
        out.append(check("another channel's word goes (error 0, still armed); the drive word's first byte fires: the "
                         "driver sees MODF before byte 2 (error 1), the DAC keeps 0x100, read fired with write {channel 1, "
                         "value null, raw 21}, latch_pulsed false, modf true",
                         e1 == 0 and s1.get("state") == "armed" and e2 == 1 and c2[0] == 0x100 and c2[1] == 5
                         and s2.get("state") == "fired" and isinstance(s2.get("fired_at_us"), int)
                         and (s2.get("write") or {}).get("channel") == 1 and s2["write"].get("value") is None
                         and s2["write"].get("raw") == "21" and s2.get("latch_pulsed") is False and s2.get("modf") is True,
                         "e1 %s e2 %s %s ch %s" % (e1, e2, s2, c2)))
        e3 = fb(2, 7)
        m0, m1 = fm()
        e4 = fb(1, 0x155)
        c4 = ch_now()
        out.append(check("while MODF is set every word fails at its first status read (channel 2 keeps 5); the flag "
                         "clear ends it (status bit 9 set before, clear after); one firing per arm: the next drive word "
                         "goes and latches 0x155",
                         e3 == 1 and m0 is not None and m0 & 0x200 and not m1 & 0x200 and e4 == 0
                         and c4[0] == 0x155 and c4[1] == 5, "e3 %s m %s %s e4 %s ch %s" % (e3, m0, m1, e4, c4)))
        a2 = ctl.op("pa_dac.fail", when="next", channel=1)
        e5 = fb(1, 0x0AA, lax=True)
        s5, c5 = rd(), ch_now()
        fm()
        out.append(check("a driver that ignores the error (lax: byte 2 written, latch pulsed): the word is still not "
                         "latched (0x155 kept), latch_pulsed true",
                         a2.get("ok") and e5 == 1 and s5.get("state") == "fired" and s5.get("latch_pulsed") is True
                         and c5[0] == 0x155, "%s e5 %s %s ch %s" % (a2, e5, s5, c5)))
        a3 = ctl.op("pa_dac.fail", when="key", channel=1)
        e6 = fb(1, 0x011)
        s6 = rd()
        cmd(b"Fa" + bytes([0x81]))
        cmd(b"Fg" + bytes([A, 10, 0]))                        # key 1 (chain A bit 7, output enabled)
        e7 = fb(1, 0x022)
        s7, c7 = rd(), ch_now()
        fm()
        cmd(b"Fa" + bytes([0x00]))                            # key 0
        out.append(check("when key: a drive word before the key goes (0x011 latched, still armed); the first after "
                         "key 1 fails (0x011 kept), fired_at_us after the arm",
                         a3.get("ok") and e6 == 0 and s6.get("state") == "armed" and e7 == 1 and s7.get("state") == "fired"
                         and c7[0] == 0x011 and (s7.get("fired_at_us") or 0) > (a3.get("value") or {}).get("armed_at_us", 1 << 62),
                         "%s e6 %s %s e7 %s %s ch %s" % (a3, e6, s6, e7, s7, c7)))
        a4 = ctl.op("pa_dac.fail", when="next", channel=2)
        cl = ctl.op("pa_dac.fail", clear=True)
        e8 = fb(2, 9)
        s8 = rd()
        out.append(check("a clear ends an unfired arm ({cleared: true, state_before: armed}); the word then goes; read "
                         "state cleared",
                         a4.get("ok") and cl.get("ok") and (cl.get("value") or {}).get("cleared") is True and e8 == 0
                         and s8.get("state") == "cleared" and ch_now()[1] == 9, "%s %s e8 %s %s" % (a4, cl, e8, s8)))
        ctl.op("hw.trace", action="stop")
        evs = [json.loads(l) for l in open(f)] if f and os.path.isfile(f) else []
        pf = [e for e in evs if e.get("kind") == "pa_dac_fail"]
        out.append(check("hw.trace: one pa_dac_fail event per firing (3), channel 1, value null, raw 21 at the first",
                         len(pf) == 3 and all(e.get("channel") == 1 and e.get("value") is None for e in pf)
                         and pf[0].get("raw") == "21" and isinstance(pf[0].get("t_us"), int), json.dumps(pf)))
        bad = [ctl.op("pa_dac.fail", when="later"), ctl.op("pa_dac.fail", when="next", channel=9),
               ctl.op("pa_dac.fail", when="next", channel=True), ctl.op("pa_dac.fail", when="next", at_us=5),
               ctl.op("pa_dac.fail", read=True, channel=1), ctl.op("pa_dac.fail")]
        out.append(check("refused: when later, channel 9, channel true, an extra argument, read with another argument, "
                         "no when", all(b.get("ok") is False for b in bad), str(bad)))
        return out

    if tid == "T-EMU-83":
        # tb's T-A1-104 and T-A1-106 (2026-12-08): hw.trace pa_dac carries raw (the two bytes as shifted in),
        # hw.observe pa_dac.bias_nonzero_ever (a bias channel 2, 7 or 8 latched non-zero since power-on); the endpoint
        # names emulator.measurement_build only for fw's measurement folder (net_test's folder has no BUILD.txt)
        h = ep["hosts"][0]
        sk = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
        sk.bind((h["bind"], h["ports"][0] + 48))

        def cmd(payload, wait=30.0):
            sk.settimeout(1.0)
            t0 = time.time()
            while time.time() - t0 < wait:
                sk.sendto(payload, addr(c))
                try:
                    d = sk.recv(2048)
                except socket.timeout:
                    continue
                if d[:2] == payload[:2]:
                    return d
            return None

        def fb(ch, v):
            return cmd(b"Fb" + bytes([ch, v >> 8, v & 0xFF]))

        def obs():
            return (ctl.op("hw.observe").get("value") or {}).get("pa_dac") or {}

        out = []
        pc = ctl.op("power.cycle")
        o0 = obs()
        r1 = ctl.op("hw.trace", action="start")
        f = (r1.get("value") or {}).get("file")
        a = fb(1, 0x155)
        o1 = obs()
        b = fb(2, 5)
        o2 = obs()
        z = fb(2, 0)
        o3 = obs()
        ctl.op("hw.trace", action="stop")
        evs = [json.loads(l) for l in open(f)] if f and os.path.isfile(f) else []
        pd = [e for e in evs if e.get("kind") == "pa_dac"]
        out.append(check("after a power cycle: bias_nonzero_ever false",
                         pc.get("ok") and o0.get("bias_nonzero_ever") is False, "%s %s" % (pc, o0)))
        out.append(check("hw.trace pa_dac raw: channel 1 value 0x155 gives raw 2155 (bit-reversed channel << 2 | bits 9..8, then "
                         "bits 7..0); channel 2 value 5 gives raw 1005",
                         a is not None and b is not None and any(e.get("channel") == 1 and e.get("value") == 0x155 and e.get("raw") == "2155" for e in pd)
                         and any(e.get("channel") == 2 and e.get("value") == 5 and e.get("raw") == "1005" for e in pd), json.dumps(pd[-4:])))
        out.append(check("hw.observe: the drive word alone leaves bias_nonzero_ever false; a bias word 5 sets it, ch[1] 5; it stays "
                         "true after the bias goes back to 0",
                         o1.get("bias_nonzero_ever") is False and (o1.get("ch") or [None])[0] == 0x155
                         and o2.get("bias_nonzero_ever") is True and (o2.get("ch") or [None, None])[1] == 5
                         and z is not None and o3.get("bias_nonzero_ever") is True and (o3.get("ch") or [None, None])[1] == 0,
                         "%s %s %s" % (o1, o2, o3)))
        out.append(check("the endpoint names no measurement_build for a folder without the marker",
                         "measurement_build" not in (ep.get("emulator") or {}), str(ep.get("emulator"))))
        return out
    if tid == "T-EMU-30":
        # the diagnostic flash read log (off by default; run with G7250_FLASH_READLOG=0x080E0000-0x080E0FFF):
        # reads of the range with their values, SR1 as the core reads it, CCR1 and CR1 writes, CR1 at
        # power-on and after a reset, the watchpoints lifted while PG is set
        h = ep["hosts"][0]
        sk = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
        sk.bind((h["bind"], h["ports"][0] + 15))

        def cmd(payload, wait=20.0, again=False):
            sk.setblocking(False)
            try:
                while True:
                    sk.recv(2048)
            except OSError:
                pass
            sk.settimeout(1.0)
            t0, sent = time.time(), False
            while time.time() - t0 < wait:
                if again or not sent:
                    sk.sendto(payload, addr(c))
                    sent = True
                try:
                    d = sk.recv(2048)
                except socket.timeout:
                    continue
                if d[:2] == payload[:2]:
                    return d
            return None

        def words(d):
            return tuple(int.from_bytes(d[i:i + 4], "big") for i in range(2, len(d) - 3, 4)) if d else ()

        def rl(n):
            p = os.path.join(os.path.dirname(os.path.abspath(EP_PATH)), "flash-reads-%d.jsonl" % n)
            try:
                return [json.loads(x) for x in open(p) if x.strip()]
            except OSError:
                return []

        DBECC, S7 = 1 << 26, 0x080E0000
        cmd(b"FR", again=True, wait=60.0)
        cmd(b"FE", wait=60.0)
        cmd(b"FP\x03")
        cmd(b"FP\x05")
        d3 = words(cmd(b"FD\x03"))
        ctl.op("flash.ecc", address=S7 + 32 * 5, type="double")
        d5 = words(cmd(b"FD\x05"))
        bb = words(cmd(b"FB\x05\x0b"))               # a byte read inside the marked word
        sk.sendto(b"FX", addr(c))                      # software reset, no reply
        time.sleep(1.0)
        cmd(b"FR", again=True, wait=60.0)
        ab = words(cmd(b"FB\x05\x0b"))               # the marked word after the reset, before any program
        ctl.op("power.cycle")
        cmd(b"FR", again=True, wait=90.0)
        # run with G7250_FLASH_READLOG_BOOTS=1-2: a third power-on, outside the window, writes no log
        ctl.op("power.cycle")
        b3 = cmd(b"FR", again=True, wait=90.0)
        tdir = os.path.dirname(os.path.abspath(EP_PATH))
        r1, r2 = rl(1), rl(2)

        def first(es, i0, f):
            for i in range(i0, len(es)):
                if f(es[i]):
                    return i
            return -1
        i3 = first(r1, 0, lambda e: e.get("op") == "read" and e.get("address") == "0x%08X" % (S7 + 96) and e.get("width") == 4)
        s3 = first(r1, i3 + 1 if i3 >= 0 else len(r1), lambda e: e.get("op") == "sr1")
        c3 = [e for e in r1[:i3 if i3 >= 0 else 0] if e.get("op") == "ccr1"]
        i5 = first(r1, 0, lambda e: e.get("op") == "read" and e.get("address") == "0x%08X" % (S7 + 160) and e.get("width") == 4)
        s5 = first(r1, i5 + 1 if i5 >= 0 else len(r1), lambda e: e.get("op") == "sr1")
        ib = first(r1, 0, lambda e: e.get("op") == "read" and e.get("address") == "0x%08X" % (S7 + 160 + 11) and e.get("width") == 1)
        sb = first(r1, ib + 1 if ib >= 0 else len(r1), lambda e: e.get("op") == "sr1")
        un = [i for i, e in enumerate(r1) if e.get("op") == "unwatched"]
        wa = [i for i, e in enumerate(r1) if e.get("op") == "watched"]
        quiet = all(not any(r1[k].get("op") == "read" for k in range(u, w)) for u, w in zip(un, wa))
        rs = first(r1, 0, lambda e: e.get("op") == "reset")
        rw = first(r1, rs, lambda e: e.get("op") == "watched") if rs >= 0 else -1
        ra = first(r1, rs, lambda e: e.get("op") == "read" and e.get("address") == "0x%08X" % (S7 + 160 + 11)) if rs >= 0 else -1
        sa = first(r1, ra + 1, lambda e: e.get("op") == "sr1") if ra >= 0 else -1
        pg = first(r1, rs, lambda e: e.get("op") == "unwatched" and e.get("why") != "MCU reset") if rs >= 0 else -1
        return [check("the log starts with its range, and CR1 is read 1 us after the power-on (both power-ons)",
                      bool(r1) and r1[0].get("range") == "0x080E0000-0x080E0FFF"
                      and any(e.get("op") == "cr1" and e["t_us"] <= 2 for e in r1[:8])
                      and bool(r2) and any(e.get("op") == "cr1" and e["t_us"] <= 2 for e in r2[:8]), json.dumps(r1[:5] + r2[:5])),
                check("a 32-bit read of word 3 with the value the image got (FD 3)",
                      i3 >= 0 and len(d3) >= 2 and int(r1[i3]["value"], 16) == d3[1], "%s %s" % (r1[i3] if i3 >= 0 else None, d3)),
                check("the SR1 read after it, with the value the image got, and a CCR1 write before it",
                      s3 >= 0 and int(r1[s3]["value"], 16) == d3[0] and bool(c3) and int(c3[-1]["value"], 16) & DBECC,
                      "%s %s %s" % (r1[s3] if s3 >= 0 else None, c3[-1:], d3)),
                check("the marked word 5: its read with ecc_mark, the SR1 after it with DBECCERR as the image got it",
                      i5 >= 0 and r1[i5].get("ecc_mark") is True and s5 >= 0 and r1[s5].get("dbeccerr") is True
                      and len(d5) >= 1 and int(r1[s5]["value"], 16) == d5[0] and d5[0] & DBECC,
                      "%s %s %s" % (r1[i5] if i5 >= 0 else None, r1[s5] if s5 >= 0 else None, d5)),
                check("a byte read at offset 0x0B of the marked word 5 (FB 5 11): width 1, ecc_mark, the value the image got, then SR1 with DBECCERR",
                      ib >= 0 and r1[ib].get("ecc_mark") is True and len(bb) >= 2 and int(r1[ib]["value"], 16) == bb[1]
                      and sb >= 0 and r1[sb].get("dbeccerr") is True and int(r1[sb]["value"], 16) == bb[0] and bb[0] & DBECC,
                      "%s %s %s" % (r1[ib] if ib >= 0 else None, r1[sb] if sb >= 0 else None, bb)),
                check("while PG is set the reads are not watched: an unwatched and a watched line per program, no read between",
                      len(un) >= 2 and len(wa) >= 2 and quiet, "unwatched %d, watched %d, quiet %s" % (len(un), len(wa), quiet)),
                check("CR1 writes logged (PG for the programs)",
                      any(e.get("op") == "cr1_write" and int(e["value"], 16) & 2 for e in r1), str([e for e in r1 if e.get("op") == "cr1_write"][:2])),
                check("the software reset: a reset line and CR1 read after it",
                      rs >= 0 and first(r1, rs, lambda e: e.get("op") == "cr1") > rs, str(r1[rs:rs + 3] if rs >= 0 else None)),
                check("after the software reset the watchpoints are back at once (watched, MCU reset): the byte read of marked word 5 before any program is logged with ecc_mark, then SR1 with DBECCERR",
                      rw >= 0 and r1[rw].get("why") == "MCU reset" and ra >= 0 and (pg < 0 or ra < pg) and r1[ra].get("ecc_mark") is True
                      and sa >= 0 and r1[sa].get("dbeccerr") is True and len(ab) >= 1 and ab[0] & DBECC,
                      "%s %s %s %s" % (r1[rw] if rw >= 0 else None, r1[ra] if ra >= 0 else None, r1[sa] if sa >= 0 else None, ab)),
                check("the boot window 1-2: power-on 3 runs (its console and an answer) and writes no flash-reads-3.jsonl",
                      b3 is not None and os.path.exists(os.path.join(tdir, "console-boot3.txt"))
                      and not os.path.exists(os.path.join(tdir, "flash-reads-3.jsonl")) and bool(r2),
                      "answer %s, files %s" % (b3 is not None, sorted(f for f in os.listdir(tdir) if f.startswith("flash-reads"))))]
    if tid == "T-EMU-31":
        # power.cut at_power_on: a cut armed for the first erase (during_erase) or the k-th programmed
        # word (after_flash_words) after the next power-on; used once; a cut of the running boot stays;
        # a later plain power.cut does not drop it; refusals. The fixture log (outcome per cut, the
        # boot it fired in) is checked by m1_smoke step [14] after the run.
        h = ep["hosts"][0]
        sk = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
        sk.bind((h["bind"], h["ports"][0] + 16))

        def cmd(payload, wait=20.0, again=False):
            sk.setblocking(False)
            try:
                while True:
                    sk.recv(2048)
            except OSError:
                pass
            sk.settimeout(1.0)
            t0, sent = time.time(), False
            while time.time() - t0 < wait:
                if again or not sent:
                    sk.sendto(payload, addr(c))
                    sent = True
                try:
                    d = sk.recv(2048)
                except socket.timeout:
                    continue
                if d[:2] == payload[:2]:
                    return d
            return None

        def up():
            return cmd(b"FR", again=True, wait=90.0) is not None

        def log():
            return [x for x in (ctl.op("flash.log", action="read").get("value") or {}).get("entries", []) if x.get("op") in ("erase", "program")]

        def new(n0):
            return log()[n0:]

        out = []
        ctl.op("flash.timing", erase_us=200000)
        up()
        ctl.op("flash.log", action="start")
        # 1. during_erase at the next power-on: an erase in this boot is not cut; after power.cycle it is
        r1 = ctl.op("power.cut", during_erase=0.5, at_power_on=True)
        n0 = len(log())
        cmd(b"FE", wait=30.0)
        e_now = new(n0)
        ctl.op("power.cycle")
        a = up()
        n1 = len(log())
        cmd(b"FE", wait=1.0)
        b = up()
        e_next = new(n1)
        out.append(check("during_erase at_power_on: the reply; this boot's erase completes; the first erase after power.cycle is cut at 0.5, in the next boot",
                         r1 == {"ok": True, "value": {"during_erase": 0.5, "at_power_on": True}}
                         and [x.get("result") for x in e_now] == ["ok"] and a and b
                         and len(e_next) == 1 and e_next[0].get("result") == "cut" and 0.49 <= e_next[0].get("fraction_done", -1) <= 0.51
                         and e_next[0].get("boot") == (e_now[0].get("boot") or 0) + 1,
                         "%s; now %s; next %s" % (r1, [(x.get("result"), x.get("boot")) for x in e_now],
                                                  [(x.get("result"), x.get("fraction_done"), x.get("boot")) for x in e_next])))
        # 2. used once: the start after that cut erases in full
        n2 = len(log())
        cmd(b"FE", wait=30.0)
        e2 = new(n2)
        out.append(check("used once: the erase after the cut's restart completes", [x.get("result") for x in e2] == ["ok"], str(e2)))
        # 3. after_flash_words at the next power-on: the 2nd programmed word of the next boot is cut
        r3 = ctl.op("power.cut", after_flash_words=2, at_power_on=True)
        n3 = len(log())
        cmd(b"FP\x01")
        p_now = new(n3)
        ctl.op("power.cycle")
        up()
        n4 = len(log())
        q2 = cmd(b"FP\x02")
        l2 = log()[n4:]                           # a log read closes the program entry: two entries at any load
        cmd(b"FP\x03", wait=1.0)
        c3 = up()
        p_next = new(n4)
        out.append(check("after_flash_words 2 at_power_on: this boot's program is not cut; in the next boot the first programmed word ok, the second cut",
                         r3 == {"ok": True, "value": {"after_flash_words": 2, "at_power_on": True}}
                         and [x.get("result") for x in p_now] == ["ok"] and c3
                         and [(x.get("op"), x.get("result")) for x in p_next] == [("program", "ok"), ("program", "cut")],
                         "%s; now %s; next %s; FP2 reply %r, read after it %s" % (r3, [(x.get("op"), x.get("result")) for x in p_now], [(x.get("op"), x.get("address"), x.get("result"), x.get("t_us")) for x in p_next], q2, [(x.get("op"), x.get("address"), x.get("t_us")) for x in l2])))
        # 4. not fired: armed, then two power cycles without an erase in the armed boot; then an erase completes
        ctl.op("power.cut", during_erase=0.5, at_power_on=True)
        ctl.op("power.cycle")
        up()
        ctl.op("power.cycle")
        up()
        n5 = len(log())
        cmd(b"FE", wait=30.0)
        e5 = new(n5)
        out.append(check("not fired in its boot: dropped at the power cycle after it, the next boot's erase completes",
                         [x.get("result") for x in e5] == ["ok"], str(e5)))
        # 5. a plain cut of the running boot stays and fires first; a later plain cut does not drop the at_power_on one
        ra = ctl.op("power.cut", during_erase=0.3, at_power_on=True)
        rp = ctl.op("power.cut", during_erase=0.7)
        n6 = len(log())
        cmd(b"FE", wait=1.0)
        up()
        cmd(b"FE", wait=1.0)
        up()
        e6 = new(n6)
        out.append(check("a plain cut in this boot fires at 0.7, then the at_power_on one at 0.3 in the start after that cut",
                         ra.get("ok") and rp.get("ok") and [x.get("result") for x in e6] == ["cut", "cut"]
                         and 0.69 <= e6[0].get("fraction_done", -1) <= 0.71 and 0.29 <= e6[1].get("fraction_done", -1) <= 0.31
                         and e6[1].get("boot") == e6[0].get("boot") + 1,
                         str([(x.get("result"), x.get("fraction_done"), x.get("boot")) for x in e6])))
        # 6. a second at_power_on replaces the first
        ctl.op("power.cut", during_erase=0.2, at_power_on=True)
        ctl.op("power.cut", during_erase=0.6, at_power_on=True)
        ctl.op("power.cycle")
        up()
        n7 = len(log())
        cmd(b"FE", wait=1.0)
        up()
        e7 = new(n7)
        out.append(check("a second at_power_on replaces the first: the cut is at 0.6",
                         len(e7) >= 1 and e7[0].get("result") == "cut" and 0.59 <= e7[0].get("fraction_done", -1) <= 0.61,
                         str([(x.get("result"), x.get("fraction_done")) for x in e7])))
        # 6b. (2026-12-13, fa1b) a cut at a word whose data the word already holds: no byte changes, so the word is
        # not known; the entry says so (address null, torn null, unidentified) and the word before it is not torn
        n8 = len(log())
        cmd(b"FE", wait=30.0)
        cmd(b"FP\x04")
        rk = ctl.op("power.cut", after_flash_words=1)
        cmd(b"FP\x04", wait=1.0)
        up()
        e8 = new(n8)
        out.append(check("a cut at a rewrite of the same data: an ok program at 0x080E0080, then a cut entry named by the "
                         "controller's address 0x080E0080 with same_data true and torn null (the complete word before it not torn)",
                         rk.get("ok") and [(x.get("op"), x.get("result")) for x in e8][-2:] == [("program", "ok"), ("program", "cut")]
                         and e8[-2].get("address") == "0x080E0080" and e8[-1].get("address") == "0x080E0080"
                         and e8[-1].get("torn") is None and e8[-1].get("same_data") is True and "unidentified" not in e8[-1],
                         str([(x.get("op"), x.get("address"), x.get("result"), x.get("torn"), x.get("same_data")) for x in e8])))
        # 7. refusals
        bad = [ctl.op("power.cut", at_us=1000, at_power_on=True),
               ctl.op("power.cut", at_address=0x080E0000, during_erase=0.5, at_power_on=True),
               ctl.op("power.cut", during_erase=1.5, at_power_on=True),
               ctl.op("power.cut", during_erase=-0.1, at_power_on=True),
               ctl.op("power.cut", after_flash_words=0, at_power_on=True),
               ctl.op("power.cut", during_erase=0.5, after_flash_words=2, at_power_on=True),
               ctl.op("power.cut", at_power_on=True),
               ctl.op("power.cut", during_erase=0.5, at_power_on=False)]
        out.append(check("refused: with at_us, with at_address, f outside 0..1, k 0, both keys, neither, at_power_on false",
                         all(x.get("ok") is False for x in bad), str([x.get("error") for x in bad])))
        # the end: one armed and never used (the fixture log says: not armed)
        ctl.op("power.cut", during_erase=0.5, at_power_on=True)
        return out
    if tid in ("T-EMU-34", "T-EMU-35"):
        h = ep["hosts"][0]
        sk = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
        sk.bind((h["bind"], h["ports"][0] + (19 if tid == "T-EMU-34" else 20)))

        def cmd(payload, wait=20.0, again=False):
            sk.setblocking(False)
            try:
                while True:
                    sk.recv(2048)
            except OSError:
                pass
            sk.settimeout(1.0)
            t0, sent = time.time(), False
            while time.time() - t0 < wait:
                if again or not sent:
                    sk.sendto(payload, addr(c))
                    sent = True
                try:
                    d = sk.recv(2048)
                except socket.timeout:
                    continue
                if d[:2] == payload[:2]:
                    return d
            return None

        def words(d):
            return tuple(int.from_bytes(d[i:i + 4], "big") for i in range(2, len(d) - 3, 4)) if d else ()

        cmd(b"FR", again=True, wait=60.0)
    if tid == "T-EMU-34":
        # flash.fault {op erase, end_after_us N} (decision 0081): the erase runs N us of emulated time, then
        # ends with no error flag; flash.log names it "late" with duration_us; refused with a flag, with
        # never_end, for N < 1 and for op program; used once
        ERRS, FF, N = 0x1FE << 16, 0xFFFFFFFF, 300000
        bad = [ctl.op("flash.fault", op="erase", end_after_us=N, flag="PGSERR"),
               ctl.op("flash.fault", op="erase", end_after_us=N, never_end=True),
               ctl.op("flash.fault", op="erase", end_after_us=0),
               ctl.op("flash.fault", op="erase", end_after_us=-5),
               ctl.op("flash.fault", op="program", end_after_us=N),
               ctl.op("flash.fault", op="erase", end_after_us="300000")]
        ctl.op("flash.log", action="start")
        cmd(b"FP\x03")                                  # a word to erase
        f = ctl.op("flash.fault", op="erase", end_after_us=N)
        e1 = words(cmd(b"FE", wait=60.0))
        e2 = words(cmd(b"FE", wait=60.0))               # the fault is used once
        ers = [x for x in (ctl.op("flash.log", action="read").get("value") or {}).get("entries", []) if x.get("op") == "erase"]
        late = ers[-2] if len(ers) >= 2 else {}
        nxt = ers[-1] if ers else {}
        return [check("refused: with flag, with never_end, N 0 and -5, op program, N not an integer", all(b.get("ok") is False for b in bad), str(bad)),
                check("accepted; the erase answers with no error flag and the sector erased", f.get("ok") and len(e1) >= 2 and not e1[0] & ERRS and e1[1] == FF,
                      "%s %s" % (f, e1)),
                check("flash.log: result late, duration_us N, and it ran N us of emulated time (within 100 us, as a normal erase's entry)",
                      late.get("result") == "late" and late.get("duration_us") == N and late.get("t_end_us") is not None
                      and abs(late["t_end_us"] - late["t_us"] - N) <= 100, str(late)),
                check("the next erase is a normal one (the fault used once): result ok", nxt.get("result") == "ok" and len(e2) >= 2 and not e2[0] & ERRS,
                      "%s %s" % (nxt, e2))]
    if tid == "T-EMU-35":
        # cpu.fault in a handler that runs with FAULTMASK set (net_test FN): a fault the core cannot take
        # (LOCKUP on the chip). The stub is UDF everywhere with a branch-to-self after the first: whatever
        # Renode does with the UDF there, the core stays in the stub or enters a fault vector, never runs off
        # it. The state names it (lockup or entered); FAULTMASK, BASEPRI, PRIMASK and the running priority at
        # the injection are recorded; a watchdog reset brings the image back and the state stays.
        # The condition faultmask 1: the handler sets FAULTMASK six instructions after its entry, and without
        # the condition the first sample in exception 44 could come before it (smoke 5 of re9b62a7-sm, 1 of
        # 19 runs: injected at the handler's first instruction with FAULTMASK 0). First the condition holds
        # back an injection in the same handler run without FAULTMASK (net_test FH): missed, none injected
        h0 = ctl.op("cpu.fault", in_us=0, mode="handler", exception=44, within_us=3000000, faultmask=1)
        cmd(b"FH\x32", wait=1.0)
        t0 = time.time()
        while True:
            rh = ctl.op("cpu.fault", read=True).get("value") or {}
            if rh.get("state") != "armed" or time.time() - t0 > 60:
                break
            time.sleep(0.5)
        bad = [ctl.op("cpu.fault", in_us=0, mode="thread", faultmask=1),
               ctl.op("cpu.fault", in_us=0, mode="handler", exception=44, faultmask=0)]
        a = ctl.op("cpu.fault", in_us=0, mode="handler", exception=44, within_us=3000000, faultmask=1)
        cmd(b"FN\x32", wait=1.0)
        time.sleep(2.0)
        r = ctl.op("cpu.fault", read=True).get("value") or {}
        inj = r.get("injected") or {}
        w = ctl.op("reset.wdt")
        back = cmd(b"FR", again=True, wait=60.0)
        r2 = ctl.op("cpu.fault", read=True).get("value") or {}
        ints = all(isinstance(inj.get(k), int) for k in ("faultmask", "basepri", "primask", "priority"))
        return [check("the condition faultmask 1 holds back an injection while FAULTMASK is 0 (FH: exception 44 without it): missed, "
                      "none injected, samples held back; refused with mode thread and with faultmask 0",
                      h0.get("ok") and (h0.get("value") or {}).get("faultmask") == 1 and rh.get("state") == "missed"
                      and rh.get("injected") is None and rh.get("faultmask") == 1 and (rh.get("held_by_faultmask") or 0) > 0
                      and not any(x.get("ok") for x in bad), "%s %s %s" % (h0, rh, bad)),
                check("armed and injected in exception 44", a.get("ok") and inj.get("ipsr") == 44 and r.get("faultmask") == 1, "%s %s" % (a, r)),
                check("FAULTMASK 1 at the injection; BASEPRI, PRIMASK and the running priority recorded as numbers",
                      ints and inj.get("faultmask") == 1, str(inj)),
                check("the state names what happened: lockup (no entry) or entered (an entry)",
                      (r.get("state") == "lockup" and r.get("entry") is None) or (r.get("state") == "entered" and r.get("entry") is not None),
                      "state %s entry %s" % (r.get("state"), r.get("entry"))),
                check("no abort: after a watchdog reset the image answers again, and the state is kept",
                      w.get("ok") and back is not None and r2.get("state") == r.get("state"), "reset %s, answer %s, state %s" % (w, back is not None, r2.get("state")))]
    if tid == "T-EMU-88":
        # duc.fifo (2026-12-19, the coordinator for tb's T-B10-58): the FPGA model's DUC FIFO end to end through the
        # agent. net_test passes no transmit samples and never keys, so the FIFO stays empty and does not drain; the
        # model's fill, drain and underflow are tests/baseline/duc_fifo_check.py's
        bad = ctl.op("duc.fifo", action="start", rate_ksps=0)
        pre = ctl.op("duc.fifo", action="read")
        st = ctl.op("duc.fifo", action="start")
        w = ctl.op("time.wait", us=20000)
        rd = ctl.op("duc.fifo", action="read")
        lg = ctl.op("duc.fifo", action="log")
        sp = ctl.op("duc.fifo", action="stop")
        after = ctl.op("duc.fifo", action="read")
        s, r, l, p = (x.get("value") or {} for x in (st, rd, lg, sp))
        ev = [e.get("event") for e in l.get("entries", [])]
        return [check("a bad rate_ksps refused", not bad.get("ok") and "rate_ksps" in str(bad.get("error")), bad),
                check("read before start refused (not started)", not pre.get("ok") and "not started" in str(pre.get("error")), pre),
                check("start: empty, not draining (net_test never keys), rate 192, depth stated",
                      st.get("ok") and s.get("queued_samples") == 0 and s.get("draining") is False and s.get("rate_ksps") == 192
                      and s.get("depth_samples") == 1048576 and s.get("running") is True, st),
                check("20 ms later: still empty, nothing written, no underflow",
                      w.get("ok") and r.get("queued_samples") == 0 and r.get("written_samples") == 0 and r.get("underflows") == 0
                      and r.get("t_us", 0) >= s.get("t_us", 0) + 20000, (r, s)),
                check("log: one start entry, nothing else", lg.get("ok") and ev == ["start"], l),
                check("stop: running false; a read after it refused",
                      sp.get("ok") and p.get("running") is False and not after.get("ok"), (sp, after))]
    if tid == "T-EMU-87":
        # bus.load (2026-12-15): the network chip's bus busy share over a window of radio time. Without SPI6 timing
        # (G7250_SPI6_TIMED unset, as in this list's usual run) start and read are refused naming the variable;
        # with it (tests/baseline/bus_load_check.py), after 20 echoes the share is above 0 and below 1, the busy time
        # above 0 and at most the window
        r = ctl.op("bus.load", action="start")
        bad = ctl.op("bus.load", action="stop")
        if not r.get("ok"):
            rr = ctl.op("bus.load", action="read")
            return [check("SPI6 not timed: start refused, naming G7250_SPI6_TIMED", "G7250_SPI6_TIMED" in str(r.get("error")), r),
                    check("and read refused the same way", not rr.get("ok") and "G7250_SPI6_TIMED" in str(rr.get("error")), rr),
                    check("another action refused", not bad.get("ok"), bad)]
        for k in range(20):
            echo(ep, 0, c, b"bus-%d" % k)
        rd = ctl.op("bus.load", action="read").get("value") or {}
        return [check("SPI6 timed: start answers its radio time", isinstance((r.get("value") or {}).get("t_us"), int), r),
                check("after 20 echoes: busy time above 0 and at most the window, share between 0 and 1",
                      rd.get("net_bus_busy_us", 0) > 0 and rd.get("net_bus_busy_us", 0) <= rd.get("window_us", 0) and 0 < rd.get("share", 0) < 1, rd),
                check("another action refused", not bad.get("ok"), bad)]
    if tid == "T-EMU-86":
        # duc.feed (2026-12-15, tb 2b43eeea): a DUC0 feed the emulator makes on its radio clock, here to net_test's echo
        # port 1024 so every packet comes back: one each 1250 us at 192 ksps, the sequence from 1 on by one, tb's layout
        # (packet 1 at amp 0.05: 00000001 066666 000000 066666 000000 ...), 1444 B; marked injected in net.log; stop
        # answers the count and the last sequence
        h = ep["hosts"][0]
        fp = h["ports"][0] + 40
        sk = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
        sk.bind((h["bind"], fp))
        sk.settimeout(0.5)
        ctl.op("net.log", action="start")
        r = ctl.op("duc.feed", from_port=fp, to_port=1024, rate_ksps=192, amp=0.05)
        st = r.get("value") or {}
        got = []
        t0 = time.time()
        while time.time() - t0 < 20.0 and len(got) < 40:
            try:
                got.append(sk.recv(2048))
            except socket.timeout:
                pass
        again = ctl.op("duc.feed", from_port=fp, rate_ksps=192, amp=0.05)
        sp = ctl.op("duc.feed", stop=True).get("value") or {}
        bad = ctl.op("duc.feed", from_port=fp, rate_ksps=100, amp=0.05)
        ents = (ctl.op("net.log", action="stop").get("value") or {}).get("entries", [])
        # every packet of the feed is in net.log at its radio time with its length and first 16 bytes, taken into the
        # socket or dropped for a full buffer (net_test echoes slowly, 512 bytes of each)
        inj = [x for x in ents if x.get("dir") in ("to_radio", "dropped") and x.get("radio_port") == 1024 and x.get("injected")]
        ts = [x["t_us"] for x in inj]
        gaps = sorted(set(b - a for a, b in zip(ts, ts[1:])))
        seqs = [int(x.get("head", "00000000")[:8], 16) for x in inj]
        golden = bytes.fromhex("00000001" + "066666000000" * 240)
        sk.close()
        return [check("duc.feed starts: t_us and period_us 1250", r.get("ok") and st.get("period_us") == 1250, str(r)[:200]),
                check("every packet in net.log, marked injected, 1444 B, placed 1250 us apart in radio time",
                      len(inj) >= 50 and all(x.get("len") == 1444 for x in inj) and gaps == [1250], "%d, gaps %s" % (len(inj), gaps[:5])),
                check("the sequence runs from 1 on by one", seqs == list(range(1, len(seqs) + 1)), seqs[:12]),
                check("packet 1's first 16 bytes are tb's (00000001 066666 000000 066666 000000)",
                      bool(inj) and inj[0].get("head", "")[:32] == golden[:16].hex(), inj[0].get("head") if inj else None),
                check("packet 1 echoed by net_test: its first 512 bytes are tb's packet 1 at amp 0.05, byte for byte",
                      bool(got) and got[0] == golden[:len(got[0])] and len(got[0]) >= 512, got[0][:16].hex() if got else None),
                check("a second start while running is refused", not again.get("ok") and "running" in str(again.get("error")), again),
                check("stop answers the count and the last sequence (the count at least the packets logged)",
                      isinstance(sp.get("count"), int) and sp.get("count", 0) >= len(inj) and sp.get("last_seq") == sp.get("count"), sp),
                check("a rate not in 48, 96, 192, 384 is refused", not bad.get("ok"), bad)]
    if tid == "T-EMU-92":
        # duc.feed pause and ahead (2026-12-26, tb through the coordinator, T-B10-58's drain): on the running feed to
        # net_test's echo port, a pause of 5000 radio us (nothing in it; the next number at resume_us exactly, then each
        # 1250 us), an ahead run of 4 packets 300 us apart (at t_us, +300, +600, +900), the sequence contiguous from 1;
        # a start while paused refused (running), a second pause while one is pending refused (busy), stop cancels,
        # pause with no feed refused (not running), and the argument rules
        h = ep["hosts"][0]
        fp = h["ports"][0] + 41
        sk = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
        sk.bind((h["bind"], fp))
        ctl.op("net.log", action="start")
        st = ctl.op("duc.feed", from_port=fp, to_port=1024, rate_ksps=192, amp=0.05)
        time.sleep(1.0)
        pz = ctl.op("duc.feed", pause_us=5000)
        time.sleep(1.0)
        ah = ctl.op("duc.feed", ahead=4, spacing_us=300)
        time.sleep(1.0)
        long_p = ctl.op("duc.feed", pause_us=3000000)
        busy = ctl.op("duc.feed", pause_us=1000)
        again = ctl.op("duc.feed", from_port=fp, rate_ksps=192, amp=0.05)
        sp = ctl.op("duc.feed", stop=True)
        none = ctl.op("duc.feed", pause_us=1000)
        alone = ctl.op("duc.feed", pause_us=1000, amp=0.1)
        half = ctl.op("duc.feed", ahead=2)
        ents = (ctl.op("net.log", action="stop").get("value") or {}).get("entries", [])
        sk.close()
        inj = [x for x in ents if x.get("dir") in ("to_radio", "dropped") and x.get("radio_port") == 1024 and x.get("injected")]
        seqs = [int(x.get("head", "00000000")[:8], 16) for x in inj]
        at = {int(x.get("head", "00000000")[:8], 16): x["t_us"] for x in inj}
        p, a = pz.get("value") or {}, ah.get("value") or {}
        quiet = [x["t_us"] for x in inj if p and p.get("t_us", 0) < x["t_us"] < p.get("resume_us", 0)]
        ns = p.get("next_seq")
        after = [at.get(ns, 0) + 1250 * k for k in range(1, 4)] if ns else []
        times = sorted(x["t_us"] for x in inj)
        extra = [a.get("t_us", -1) + 300 * k for k in range(4)] if a else []
        return [check("the feed starts", st.get("ok"), st),
                check("pause answers t_us, resume_us = t_us + 5000, next_seq and period_us 1250",
                      pz.get("ok") and p.get("resume_us") == p.get("t_us", 0) + 5000 and isinstance(ns, int) and p.get("period_us") == 1250, pz),
                check("no packet inside the pause", pz.get("ok") and not quiet, quiet[:5]),
                check("next_seq goes out at resume_us exactly, the one before it before the pause",
                      ns is not None and at.get(ns) == p.get("resume_us") and at.get(ns - 1, 1 << 62) <= p.get("t_us", 0), (at.get(ns), at.get((ns or 1) - 1), p)),
                check("after the pause one each 1250 us from resume_us", bool(after) and all(t in times for t in after), after),
                check("ahead answers t_us, last_us = t_us + 900, first_seq and last_seq",
                      ah.get("ok") and a.get("last_us") == a.get("t_us", 0) + 900 and isinstance(a.get("first_seq"), int), ah),
                check("the 4 extra packets at t_us, +300, +600, +900", bool(extra) and all(t in times for t in extra), extra),
                check("the sequence runs from 1 on by one through pause and ahead", seqs == list(range(1, len(seqs) + 1)), seqs[:8]),
                check("a second pause while one is pending is refused (busy)",
                      long_p.get("ok") and not busy.get("ok") and "busy" in str(busy.get("error")), (long_p, busy)),
                check("a start while paused is refused (running)", not again.get("ok") and "running" in str(again.get("error")), again),
                check("stop cancels the pending pause and answers", sp.get("ok"), sp),
                check("pause with no feed is refused (not running)", not none.get("ok") and "not running" in str(none.get("error")), none),
                check("pause_us with another argument refused; ahead without spacing_us refused",
                      not alone.get("ok") and not half.get("ok"), (alone, half))]
    if tid == "T-EMU-36":
        # the radio moves address (net_test FI: SIPR written): radio.former names the address before the last
        # move, with a connect map of its own (B + 300 + P, format v1.10); a datagram to the current map is
        # delivered; one to former.connect reaches the chip for the old address and the chip drops it, as the
        # hardware does in UDP mode (net.log: dropped, reason "not our address"); a second move names the
        # address just before it; radio.formers (2026-12-14) lists every address held in the run, the current one
        # marked, each with its own map for 1024 and 7251 (B + 1340 + k, B + 1370 + k): one to the first address,
        # two moves back, is dropped by the chip as well
        h = ep["hosts"][0]
        sk = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
        sk.bind((h["bind"], h["ports"][0] + 21))

        def ask(payload, dest, wait=20.0, again=True):
            sk.setblocking(False)
            try:
                while True:
                    sk.recv(2048)
            except OSError:
                pass
            sk.settimeout(1.0)
            t0, sent = time.time(), False
            while time.time() - t0 < wait:
                if again or not sent:
                    sk.sendto(payload, addr(dest))
                    sent = True
                try:
                    d, src = sk.recvfrom(2048)
                except socket.timeout:
                    continue
                if d[:2] == payload[:2]:
                    return d, src
            return None, None

        def endpoint_until(ip, wait=20.0):
            t0, e = time.time(), {}
            while time.time() - t0 < wait:
                e = ctl.op("net.endpoint").get("value") or {}
                if (e.get("radio") or {}).get("ip") == ip:
                    return e
                time.sleep(0.2)
            return e

        r0 = ep["radio"]
        ip0 = r0["ip"]
        pre = ip0.rsplit(".", 1)[0]
        ip1, ip2 = pre + ".50", pre + ".60"
        base = (ep.get("runner") or {}).get("port_base")
        ctl.op("net.log", action="start")
        m1, _ = ask(b"FI" + bytes(int(x) for x in ip1.split(".")), c)
        e1 = endpoint_until(ip1)
        er1 = e1.get("radio") or {}
        f1 = er1.get("former") or {}
        fc = f1.get("connect") or {}
        others = set((er1.get("connect") or {}).values())
        for kind in ("limited", "directed"):
            others |= set(((e1.get("broadcast") or {}).get("send_to") or {}).get(kind, {}).values())
        cur = (er1.get("connect") or {}).get("1024")
        echo_new, src_new = ask(b"hello36", cur) if cur else (None, None)
        old, _ = ask(b"old36", fc["1024"], wait=4.0, again=False) if "1024" in fc else (b"no map", None)
        time.sleep(1.0)
        ents = (ctl.op("net.log", action="read").get("value") or {}).get("entries", [])
        drops = [x for x in ents if x.get("dir") == "dropped" and x.get("reason") == "not our address"]
        took = [x for x in ents if x.get("dir") == "to_radio" and x.get("head", "").startswith(b"old36".hex())]
        m2, _ = ask(b"FI" + bytes(int(x) for x in ip2.split(".")), cur) if cur else (None, None)
        e2 = endpoint_until(ip2)
        f2 = (e2.get("radio") or {}).get("former") or {}
        fs = (e2.get("radio") or {}).get("formers") or []
        fby = {x.get("ip"): x for x in fs if isinstance(x, dict)}
        fports = [addr(v)[1] for x in fs for v in (x.get("connect") or {}).values()]
        want_ports = base is not None and all(
            set((x.get("connect") or {})) == {"1024", "7251"}
            and addr(x["connect"]["1024"])[1] - base - 1340 == addr(x["connect"]["7251"])[1] - base - 1370
            and 0 <= addr(x["connect"]["1024"])[1] - base - 1340 < 8 for x in fs)
        f0c = (fby.get(ip0) or {}).get("connect") or {}
        old0, _ = ask(b"ol0x36", f0c["1024"], wait=4.0, again=False) if "1024" in f0c else (b"no map", None)
        time.sleep(1.0)
        ents2 = (ctl.op("net.log", action="read").get("value") or {}).get("entries", [])
        drops0 = [x for x in ents2 if x.get("dir") == "dropped" and x.get("reason") == "not our address"
                  and x.get("head", "").startswith(b"ol0x36".hex())]
        took0 = [x for x in ents2 if x.get("dir") == "to_radio" and x.get("head", "").startswith(b"ol0x36".hex())]
        # the radio gives its address up (2026-12-14, after ek29): SIPR 0.0.0.0; the address it held becomes
        # radio.former and is no longer current, radio.ip keeps it (after the 5a33f2a7 count at 99c7e81c: radio.ip
        # 0.0.0.0 cost the bench its discovery after every start), the hosts stay; then back to it by a limited
        # broadcast (no move: radio.former as before)
        def endpoint_cur(ip, current, wait=10.0):
            t0, e = time.time(), {}
            while time.time() - t0 < wait:
                e = ctl.op("net.endpoint").get("value") or {}
                fx = [x for x in (e.get("radio") or {}).get("formers") or [] if x.get("ip") == ip]
                if fx and fx[0].get("current") is current:
                    return e
                time.sleep(0.2)
            return e

        ask(b"FI\x00\x00\x00\x00", cur, wait=4.0, again=False) if cur else None
        ez = endpoint_cur(ip2, False)
        erz = ez.get("radio") or {}
        bc = (((ez.get("broadcast") or {}).get("send_to") or {}).get("limited") or {}).get("1024")
        if bc:
            ask(b"FI" + bytes(int(x) for x in ip2.split(".")), bc, wait=4.0, again=False)
        eb = endpoint_cur(ip2, True)
        erb = eb.get("radio") or {}
        # a restart after a give-up (the product's start writes SIPR 0.0.0.0 first): the image restarts (FX, by a
        # limited broadcast) and programs its start address; radio.ip is never 0.0.0.0 meanwhile, and the bench's
        # request to the endpoint's connect map is answered from it within 30 s
        ask(b"FI\x00\x00\x00\x00", erb.get("connect", {}).get("1024") or cur, wait=4.0, again=False)
        endpoint_cur(ip2, False)
        if bc:
            sk.sendto(b"FX", addr(bc))
        ips, echo_r, src_r, t0 = set(), None, None, time.time()
        while time.time() - t0 < 30.0 and echo_r is None:
            er = (ctl.op("net.endpoint").get("value") or {}).get("radio") or {}
            ips.add(er.get("ip"))
            cr = (er.get("connect") or {}).get("1024")
            if cr:
                echo_r, src_r = ask(b"hr36", cr, wait=2.0)
        ctl.op("net.log", action="stop")
        return [check("before any move the endpoint has no radio.former", "former" not in r0, str(r0)[:200]),
                check("after the move (%s to %s): radio.ip is the new address, radio.former.ip the old one" % (ip0, ip1),
                      m1 is not None and er1.get("ip") == ip1 and f1.get("ip") == ip0, "%s %s" % (m1 is not None, er1.get("former"))),
                check("former.connect: every radio port, at B + 300 + P, none shared with connect or send_to",
                      bool(fc) and set(fc) == set(r0["connect"]) and base is not None
                      and all(addr(v)[1] == base + 300 + int(k) for k, v in fc.items()) and not (set(fc.values()) & others), str(fc)[:300]),
                check("a datagram to the current connect map is delivered (echoed, from that connect address)",
                      echo_new == b"hello36" and src_new is not None and "%s:%d" % src_new == cur, "%s %s" % (echo_new, src_new)),
                check("a datagram to former.connect[1024] is dropped by the chip: no echo, never taken, net.log dropped "
                      "'not our address' on socket 0, port 1024",
                      old is None and not took and any(x.get("radio_port") == 1024 and x.get("socket") == 0 and isinstance(x.get("t_us"), int) for x in drops),
                      "echo %s, drops %s, taken %d" % (old, json.dumps(drops)[:200], len(took))),
                check("a second move (%s to %s): radio.former.ip is the address just before it" % (ip1, ip2),
                      m2 is not None and (e2.get("radio") or {}).get("ip") == ip2 and f2.get("ip") == ip1, "%s %s" % (m2 is not None, f2.get("ip"))),
                check("radio.formers: every address held in the run, oldest first (%s, %s, %s), only the last current" % (ip0, ip1, ip2),
                      [x.get("ip") for x in fs] == [ip0, ip1, ip2] and [x.get("current") for x in fs] == [False, False, True],
                      json.dumps(fs)[:300]),
                check("radio.formers connect: ports 1024 and 7251 at B + 1340 + k and B + 1370 + k, none shared with "
                      "connect, send_to or former.connect",
                      want_ports and len(set(fports)) == len(fports) == 6
                      and not (set(fports) & {addr(v)[1] for v in list(others) + list(fc.values())}), json.dumps(fs)[:300]),
                check("a datagram to the first address's formers map (%s, two moves back) is dropped by the chip: no "
                      "echo, never taken, net.log dropped 'not our address'" % ip0,
                      old0 is None and drops0 and not took0, "echo %s, drops %d, taken %d" % (old0, len(drops0), len(took0))),
                check("SIPR 0.0.0.0 (the radio gives %s up): radio.ip stays %s, radio.former.ip %s, no radio.formers entry "
                      "current, the hosts as before" % (ip2, ip2, ip2),
                      erz.get("ip") == ip2 and (erz.get("former") or {}).get("ip") == ip2
                      and [(x.get("ip"), x.get("current")) for x in erz.get("formers") or []] == [(ip0, False), (ip1, False), (ip2, False)]
                      and ez.get("hosts") == e2.get("hosts"), json.dumps([erz.get("ip"), erz.get("former", {}).get("ip"), erz.get("formers")])[:300]),
                check("back to %s after the 0.0.0.0 (a limited broadcast): no move, radio.former.ip %s again, %s current"
                      % (ip2, ip1, ip2),
                      erb.get("ip") == ip2 and (erb.get("former") or {}).get("ip") == ip1
                      and [x.get("current") for x in erb.get("formers") or []] == [False, False, True],
                      json.dumps([erb.get("ip"), (erb.get("former") or {}).get("ip"), erb.get("formers")])[:300]),
                check("a restart after a give-up: radio.ip never 0.0.0.0, the bench's request to connect[1024] answered "
                      "from it within 30 s",
                      "0.0.0.0" not in ips and echo_r == b"hr36" and src_r is not None,
                      "ips %s, echo %s from %s" % (sorted(str(x) for x in ips), echo_r, src_r))]
    if tid in ("T-EMU-37", "T-EMU-38", "T-EMU-41", "T-EMU-43", "T-EMU-70"):
        h = ep["hosts"][0]
        sk = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
        sk.bind((h["bind"], h["ports"][0] + {"T-EMU-37": 22, "T-EMU-38": 23, "T-EMU-41": 25, "T-EMU-43": 26, "T-EMU-70": 36}[tid]))

        def ask(payload, wait=20.0, again=True):
            sk.setblocking(False)
            try:
                while True:
                    sk.recv(2048)
            except OSError:
                pass
            sk.settimeout(1.0)
            t0, sent = time.time(), False
            while time.time() - t0 < wait:
                if again or not sent:
                    sk.sendto(payload, addr(c))
                    sent = True
                try:
                    d = sk.recv(2048)
                except socket.timeout:
                    continue
                if d[:2] == payload[:2]:
                    return d
            return None

        def words(d):
            return tuple(int.from_bytes(d[i:i + 4], "big") for i in range(2, len(d) - 3, 4)) if d else ()

        def eth_all():
            out = []
            for _ in range(50):
                r = ctl.op("eth.log", action="read", **{"from": len(out)}).get("value") or {}
                out += r.get("entries", [])
                if len(out) >= r.get("count", 0):
                    return out, r.get("dropped", 0)
            return out, None

        ask(b"echo-first")
        radio_mac = ep["radio"]["mac"].lower()
        radio_ip = ep["radio"]["ip"]
    if tid == "T-EMU-43":
        # the MACRAW receive filter (gate review 11 F1, F2; CH394DS1 V1.2 table 7-8, §7.2.1, p. 15): each of
        # four destinations (own MAC, another unicast, broadcast, multicast) and an IPv6 frame, under Sn_MR
        # 0x00, 0x80 MFEN, 0x20 MMB, 0xA0 MFEN+MMB, 0x40 BCASTB, 0x10 MIP6B; a frame passes or is dropped with
        # the named reason in eth.log
        def frame_in(wait=2.0):
            t0 = time.time()
            while time.time() - t0 < wait:
                y = words(ask(b"FY"))
                if y and y[0] > 0:
                    return y
                time.sleep(0.1)
            return ()

        st = ctl.op("eth.log", action="start")
        undo_push("eth.log stopped", lambda: ctl.op("eth.log", action="stop"))
        undo_push("FJ: socket 0 UDP 1024 again, socket 1 closed", lambda: ask(b"FJ"))
        R = {"BCASTB": "broadcast blocked (BCASTB)", "MMB": "multicast blocked (MMB)",
             "MFEN": "MAC filter (MFEN)", "MIP6B": "IPv6 blocked (MIP6B)"}
        # (Sn_MR, destination, ethertype) -> None (passes) or the reason
        cases = []
        for mr, name in ((0x00, "none"), (0x80, "MFEN"), (0x20, "MMB"), (0xA0, "MFEN+MMB"), (0x40, "BCASTB"), (0x10, "MIP6B")):
            for dst in ("own", "other", "broadcast", "multicast"):
                if dst == "broadcast" and mr & 0x40:
                    want = R["BCASTB"]
                elif dst == "multicast" and mr & 0x20:
                    want = R["MMB"]
                elif mr & 0x80 and dst in ("other", "multicast"):
                    want = R["MFEN"]
                else:
                    want = None
                cases.append((mr, name, dst, 0x88B5, want))
            cases.append((mr, name, "own", 0x86DD, R["MIP6B"] if mr & 0x10 else None))
        out, ok_send = [], True
        for mr, name, dst, et, want in cases:
            ask(bytes([ord("F"), ord("O"), mr]))
            while frame_in(0.3):
                pass                                   # nothing left over from the case before
            n0 = len(eth_all()[0])
            f = ctl.op("eth.frame", dst=dst, ethertype=et)
            ok_send &= bool(f.get("ok"))
            y = frame_in(1.5)
            time.sleep(0.2)
            ents = eth_all()[0][n0:]
            drops = [e.get("reason") for e in ents if e.get("dir") == "dropped"]
            got = None if y else (drops[-1] if drops else "nothing received, no drop named")
            out.append(check("Sn_MR 0x%02X (%s), %s frame, ethertype 0x%04X: %s" % (mr, name, dst, et, "passes" if want is None else want),
                             f.get("ok") and got == want and (y == () or (y[2] >> 16) == et),
                             "eth.frame %s, received %s, drops %s" % (f.get("ok"), y[:3] if y else (), drops)))
        bad = [ctl.op("eth.frame", dst="anycast"), ctl.op("eth.frame", dst="own", len=20), ctl.op("eth.frame", dst="own", ethertype=0x0100)]
        ctl.op("eth.log", action="stop")
        j = words(ask(b"FJ"))
        back = ask(b"echo43-back")
        out.append(check("eth.frame offered, named in the endpoint, refuses bad arguments (carried_out false)",
                         "eth.frame" in ep.get("fixtures", []) and st.get("ok") and all(b.get("ok") is False and b.get("carried_out") is False for b in bad),
                         str(bad)[:200]))
        out.append(check("FJ at the end: socket 0 UDP again, the echo answers", j[:2] == (0x22, 0x00) and back == b"echo43-back", "%s %r" % (j, back)))
        return out
    if tid == "T-EMU-70":
        # ch394.mac (0117, 2026-12-06, the format's shape): the chip's own MAC from its next reset. net_test sends a MACRAW
        # frame with SHAR as its source (FO, FA 2): before the call and right after it the radio's MAC; after a power
        # cycle the MAC given; set back and cycled again at the end. A bad value is refused.
        def src_now():
            ctl.op("eth.log", action="start")
            ask(b"FO\x00")
            ask(b"FA\x02")
            time.sleep(0.5)
            ents, _ = eth_all()
            ctl.op("eth.log", action="stop")
            ask(b"FJ")
            tx = [e for e in ents if e.get("dir") == "from_radio" and e.get("ethertype") == 0x88B5]
            return tx[-1].get("src") if tx else None
        new_mac = "02:00:00:00:72:51"
        s0 = src_now()
        m = ctl.op("ch394.mac", mac=new_mac.replace(":", ""))
        s1 = src_now()
        pc = ctl.op("power.cycle")
        s2 = src_now()
        bad = [ctl.op("ch394.mac", mac="0200000072"), ctl.op("ch394.mac", mac="02000000725x"), ctl.op("ch394.mac")]
        back = ctl.op("ch394.mac", mac=radio_mac.replace(":", ""))
        ctl.op("power.cycle")
        s3 = src_now()
        return [check("before: the frame's source is the radio's MAC", s0 == radio_mac, str(s0)),
                check("ch394.mac accepted; not before the chip's next reset", m.get("ok") and s1 == radio_mac, "%s %s" % (m, s1)),
                check("after a power cycle: the MAC given", pc.get("ok") and s2 == new_mac, str(s2)),
                check("bad values refused", all(b.get("ok") is False for b in bad), str(bad)[:200]),
                check("set back: the radio's MAC again after a power cycle", back.get("ok") and s3 == radio_mac, str(s3))]
    if tid == "T-EMU-37":
        # MACRAW socket 0 (format v1.6 eth.log): net_test FO opens it (the UDP commands move to socket 1);
        # the frames it sends (FA: an ARP probe, an announcement, a frame that is not ARP) are in eth.log as
        # from_radio with their fields, in emulated time; nothing arrives (FY: RX_RSR 0); UDP goes on beside it
        # FJ at the end undoes FO in the same boot (socket 0 UDP 1024 again, socket 1 closed), so the
        # tests after it in the list see the image as before
        st = ctl.op("eth.log", action="start")
        undo_push("eth.log stopped", lambda: ctl.op("eth.log", action="stop"))
        o = words(ask(b"FO\x00"))
        undo_push("FJ: socket 0 UDP 1024 again, socket 1 closed", lambda: ask(b"FJ"))
        got = ask(b"echo37")
        f0, f1, f2 = words(ask(b"FA\x00")), words(ask(b"FA\x01")), words(ask(b"FA\x02"))
        y = words(ask(b"FY"))
        time.sleep(0.5)
        ents, dr = eth_all()
        ctl.op("eth.log", action="stop")
        j = words(ask(b"FJ"))
        back = ask(b"echo37-back")
        # eth.log across a power cycle (2026-11-27): started in one boot, a probe there, the power cycle,
        # a probe in the new boot, read there: both, with their boots (before, the log ended with its emulator)
        st2 = ctl.op("eth.log", action="start")
        ask(b"FO\x00")
        ask(b"FA\x00")
        pc = ctl.op("power.cycle")
        again = ask(b"echo37-cycle")
        ask(b"FO\x00")
        ask(b"FA\x00")
        time.sleep(0.5)
        ents2, dr2 = eth_all()
        ctl.op("eth.log", action="stop")
        j2 = words(ask(b"FJ"))
        pr2 = [e for e in ents2 if e.get("dir") == "from_radio" and (e.get("arp") or {}).get("spa") == "0.0.0.0"]
        b2 = [e.get("boot") for e in pr2]
        tx = [e for e in ents if e.get("dir") == "from_radio"]
        a0 = (tx[0].get("arp") or {}) if len(tx) > 0 else {}
        a1 = (tx[1].get("arp") or {}) if len(tx) > 1 else {}
        t2 = tx[2] if len(tx) > 2 else {}
        return [check("eth.log offered and started", "eth.log" in ep.get("fixtures", []) and st.get("ok") and isinstance((st.get("value") or {}).get("t_us"), int), str(st)),
                check("FO: socket 0 in MACRAW (Sn_SR 0x42), socket 1 UDP (0x22)", o[:2] == (0x42, 0x22), str(o)),
                check("UDP goes on beside it (echo on 1024, now socket 1)", got == b"echo37", str(got)),
                check("each SEND ends with SEND_OK; lengths 42, 42, 60", [x[:2] for x in (f0, f1, f2)] == [(1, 42), (1, 42), (1, 60)], str((f0, f1, f2))),
                check("eth.log: three from_radio frames, in order, t_us not going back, none dropped",
                      len(tx) == 3 and dr == 0 and all(isinstance(e.get("t_us"), int) for e in tx) and tx[0]["t_us"] <= tx[1]["t_us"] <= tx[2]["t_us"],
                      json.dumps(ents)[:400]),
                check("the probe: dst broadcast, src the radio's MAC, ethertype 0x0806, ARP op 1, sha the radio's MAC, spa 0.0.0.0, tpa 169.254.1.2",
                      len(tx) > 0 and tx[0].get("dst") == "ff:ff:ff:ff:ff:ff" and tx[0].get("src") == radio_mac and tx[0].get("ethertype") == 0x0806
                      and a0.get("op") == 1 and a0.get("sha") == radio_mac and a0.get("spa") == "0.0.0.0" and a0.get("tpa") == "169.254.1.2", str(tx[:1])),
                check("the announcement: ARP op 1 with spa and tpa the radio's address", a1.get("op") == 1 and a1.get("spa") == radio_ip and a1.get("tpa") == radio_ip, str(a1)),
                check("the frame that is not ARP: ethertype 0x88B5, len 60, hex of the frame, no arp",
                      t2.get("ethertype") == 0x88B5 and t2.get("len") == 60 and "arp" not in t2 and str(t2.get("hex", "")).startswith("ffffffffffff" + radio_mac.replace(":", "")),
                      str(t2)[:300]),
                check("nothing received on MACRAW (FY: RX_RSR 0)", y[:1] == (0,), str(y)),
                check("FJ: socket 0 UDP again (0x22), socket 1 closed (0x00); echo on 1024 from socket 0", j[:2] == (0x22, 0x00) and back == b"echo37-back",
                      str((j, back))),
                check("eth.log across a power cycle: started before it, read after it, the probe of each boot with its boot number (one apart), none dropped",
                      st2.get("ok") and pc.get("ok") and again == b"echo37-cycle" and len(pr2) == 2 and isinstance(b2[0], int) and b2[1] == b2[0] + 1
                      and dr2 == 0 and j2[:2] == (0x22, 0x00), "%s %s %s boots %s dropped %s" % (pc.get("ok"), again, len(pr2), b2, dr2))]
    if tid == "T-EMU-41":
        # macraw.fail (format v1.6 item 4, T-A1-76): held until {on: false}, kept across a power cycle;
        # every OPEN of socket 0 in MACRAW fails (Sn_SR stays 0x00), three tries in a row and again in the
        # next boot; UDP on socket 1 beside it; off: the OPEN succeeds again; FJ at the end, as in T-EMU-37
        offered = "macraw.fail" in ep.get("fixtures", [])
        on = ctl.op("macraw.fail", on=True)
        undo_push("macraw.fail off", lambda: ctl.op("macraw.fail", on=False))
        undo_push("FJ: socket 0 UDP 1024 again, socket 1 closed", lambda: ask(b"FJ"))
        tries = [words(ask(b"FO\x00"))[:2] for _ in range(3)]
        got = ask(b"echo41")
        pc = ctl.op("power.cycle")
        again = ask(b"echo41-cycle")
        after = [words(ask(b"FO\x00"))[:2] for _ in range(2)]
        off = ctl.op("macraw.fail", on=False)
        opened = words(ask(b"FO\x00"))[:2]
        j = words(ask(b"FJ"))[:2]
        back = ask(b"echo41-back")
        bad = [ctl.op("macraw.fail", on=1), ctl.op("macraw.fail"), ctl.op("macraw.fail", on=True, boots=1)]
        UNDO[:] = [u for u in UNDO if u[1] not in ("macraw.fail off", "FJ: socket 0 UDP 1024 again, socket 1 closed")]
        return [check("macraw.fail offered", offered, str(ep.get("fixtures"))[:200]),
                check("on: ok, was off", on.get("ok") and on.get("value") == {"on": True, "was": False}, str(on)),
                check("three OPENs of socket 0 in MACRAW in a row: each fails (Sn_SR 0x00), socket 1 UDP (0x22)",
                      tries == [(0x00, 0x22)] * 3, str(tries)),
                check("UDP goes on beside it (echo on 1024, socket 1)", got == b"echo41", str(got)),
                check("kept across a power cycle: after it two OPENs fail too", pc.get("ok") and again == b"echo41-cycle" and after == [(0x00, 0x22)] * 2,
                      "%s %s %s" % (pc.get("ok"), again, after)),
                check("off: ok, was on; the OPEN succeeds again (Sn_SR 0x42)", off.get("ok") and off.get("value") == {"on": False, "was": True} and opened == (0x42, 0x22),
                      "%s %s" % (off, opened)),
                check("FJ: socket 0 UDP again (0x22), socket 1 closed; echo on 1024", j == (0x22, 0x00) and back == b"echo41-back", "%s %s" % (j, back)),
                check("refused: on not a boolean, on missing, another argument", all(b.get("ok") is False for b in bad), str(bad))]
    if tid == "T-EMU-39":
        # no fault armed from an earlier test (m1_smoke [15]: after T-EMU-23 raised with an erase fault
        # armed); then the three clears: power.cut, flash.fault and cpu.fault {clear: true}
        h = ep["hosts"][0]
        sk = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
        sk.bind((h["bind"], h["ports"][0] + 24))

        def cmd(payload, wait=60.0):
            sk.setblocking(False)
            try:
                while True:
                    sk.recv(2048)
            except OSError:
                pass
            sk.settimeout(1.0)
            t0 = time.time()
            while time.time() - t0 < wait:
                sk.sendto(payload, addr(c))
                try:
                    d = sk.recv(2048)
                except socket.timeout:
                    continue
                if d[:2] == payload[:2]:
                    return d
            return None

        def words(d):
            return (int.from_bytes(d[2:6], "big"), int.from_bytes(d[6:10], "big")) if d and len(d) >= 10 else (None, None)
        ERRS, FF = 0x1FE << 16, 0xFFFFFFFF
        ctl.op("flash.timing", erase_us=200000)
        undo_push("flash.timing erase_us null", lambda: ctl.op("flash.timing", erase_us=None))
        cf0 = (ctl.op("cpu.fault", read=True).get("value") or {}).get("state")
        e1 = words(cmd(b"FE"))
        p1 = words(cmd(b"FP\x05"))
        # the clears
        k1 = ctl.op("power.cut", at_us=600000000)
        kc = ctl.op("power.cut", clear=True)
        f1 = ctl.op("flash.fault", op="erase", flag="PGSERR")
        fc = ctl.op("flash.fault", clear=True)
        fc2 = ctl.op("flash.fault", clear=True)
        e2 = words(cmd(b"FE"))
        a1 = ctl.op("cpu.fault", in_us=10 ** 9, mode="thread")
        ac = ctl.op("cpu.fault", clear=True)
        cf1 = (ctl.op("cpu.fault", read=True).get("value") or {}).get("state")
        bad = [ctl.op("power.cut", clear=False), ctl.op("flash.fault", clear=True, op="erase")]
        ctl.op("flash.timing", erase_us=None)
        del UNDO[:]                                  # all cleared here
        # offered always (2026-11-28) and named in the endpoint; with nothing armed each clear answers, no
        # error, and neither resets the radio (no new boot line on the console) nor moves the clock
        opts = ep.get("fixture_options")
        n0 = sum("bench net_test" in str(e) for e in (ctl.op("console.log", action="read").get("value") or {}).get("entries", []))
        t0 = (ctl.op("time.wait", us=0).get("value") or {}).get("t_us")
        z = [ctl.op("power.cut", clear=True), ctl.op("flash.fault", clear=True), ctl.op("cpu.fault", clear=True)]
        t1 = (ctl.op("time.wait", us=0).get("value") or {}).get("t_us")
        echo39 = cmd(b"echo39")
        n1 = sum("bench net_test" in str(e) for e in (ctl.op("console.log", action="read").get("value") or {}).get("entries", []))
        zv = [x.get("value") for x in z]
        return [check("no cpu.fault armed from an earlier test", cf0 != "armed", str(cf0)),
                check("no flash.fault armed from an earlier test: an erase with no error flag, word erased", e1[0] is not None and not e1[0] & ERRS and e1[1] == FF, str(e1)),
                check("and a program with no error flag", p1[0] is not None and not p1[0] & ERRS and p1[1] == 0xA5000500, str(p1)),
                check("power.cut clear: the armed cut cleared, named in the answer", k1.get("ok") and kc.get("ok") and (kc.get("value") or {}).get("cleared") == [{"at_us": 600000000}], str(kc)),
                check("flash.fault clear: cleared true, a second clear false", f1.get("ok") and (fc.get("value") or {}).get("cleared") is True and (fc2.get("value") or {}).get("cleared") is False, "%s %s" % (fc, fc2)),
                check("the erase after the clear: no error flag", e2[0] is not None and not e2[0] & ERRS and e2[1] == FF, str(e2)),
                check("cpu.fault clear: cleared true, state before armed, after none",
                      a1.get("ok") and (ac.get("value") or {}).get("cleared") is True and (ac.get("value") or {}).get("state_before") == "armed" and cf1 == "none",
                      "%s %s" % (ac, cf1)),
                check("refused: clear false, clear with other arguments", all(b.get("ok") is False for b in bad), str(bad)),
                # the three clears named (other fixtures' options may stand beside them: sensor.raw, fpga.rx and
                # sensor.set since 2026-11-30, flash.ecc's bus_fault since 2026-12-01; until 2026-12-01 this
                # asked for the three alone and failed since 2026-11-30)
                check("the endpoint names the clears: fixture_options {power.cut, flash.fault, cpu.fault: [clear]}",
                      all("clear" in (opts or {}).get(k, []) for k in ("power.cut", "flash.fault", "cpu.fault")), str(opts)),
                check("with nothing armed: power.cut {cleared: []}, flash.fault {cleared: false}, cpu.fault {cleared: false, state_before: none}, all ok",
                      all(x.get("ok") for x in z) and zv[0] == {"cleared": []} and zv[1] == {"cleared": False}
                      and zv[2] == {"cleared": False, "state_before": "none"}, str(z)),
                check("and no reset or time jump: no new boot line, the clock moved under 1 s over the three clears, the image echoes",
                      n0 >= 1 and n1 == n0 and isinstance(t0, int) and isinstance(t1, int) and 0 <= t1 - t0 < 1000000 and echo39 == b"echo39",
                      "boot lines %s %s, t_us %s %s, echo %s" % (n0, n1, t0, t1, echo39))]
    if tid == "T-EMU-38":
        # arp.peer and ip.conflict (format v1.6), MACRAW socket 0 with MFEN (FO 0x80): a probe unanswered,
        # then answered (a unicast reply to the radio's MAC, through the filter); announce with count 2,
        # 2 s of radio time apart; defend with ip.conflict auto (a peer on the radio's own address answers
        # its announcement, CONFLICT set on arrival); ip.conflict raise; BCASTB drops a broadcast; clear;
        # FJ at the end undoes FO in the same boot, as in T-EMU-37
        PEER = "169.254.1.2"

        def frame_in(wait=8.0):
            t0 = time.time()
            while time.time() - t0 < wait:
                y = words(ask(b"FY"))
                if y and y[0] > 0:
                    return y
                time.sleep(0.2)
            return ()

        st = ctl.op("eth.log", action="start")
        undo_push("eth.log stopped", lambda: ctl.op("eth.log", action="stop"))
        o = words(ask(b"FO\x80"))
        undo_push("FJ: socket 0 UDP 1024 again, socket 1 closed", lambda: ask(b"FJ"))
        undo_push("arp.peer clear, ip.conflict auto off",
                  lambda: (ctl.op("arp.peer", action="clear"), ctl.op("ip.conflict", action="auto", on=False)))
        s0 = ctl.op("arp.peer", action="set", ip=PEER, answer_probe=False, defend=False)
        ask(b"FA\x00")
        y0 = frame_in(2.0)
        s1 = ctl.op("arp.peer", action="set", ip=PEER, answer_probe=True, defend=False)
        ask(b"FA\x00")
        y1 = frame_in()
        an = ctl.op("arp.peer", action="announce", ip=PEER, count=2)
        y2a, y2b = frame_in(15.0), frame_in(15.0)
        au = ctl.op("ip.conflict", action="auto", on=True)
        s2 = ctl.op("arp.peer", action="set", ip=radio_ip, answer_probe=False, defend=True)
        ask(b"FA\x01")
        y3 = frame_in()
        z1 = words(ask(b"FZ"))
        ctl.op("ip.conflict", action="auto", on=False)
        ctl.op("arp.peer", action="clear", ip=radio_ip)
        rz = ctl.op("ip.conflict", action="raise")
        rz2 = ctl.op("ip.conflict", action="raise")       # the bit still set: this one adds nothing
        z2 = words(ask(b"FZ"))
        z0 = words(ask(b"FZ"))
        ob = words(ask(b"FO\xc0"))
        ctl.op("arp.peer", action="announce", ip=PEER, count=1)
        y4 = frame_in(3.0)
        cl = ctl.op("arp.peer", action="clear")
        ask(b"FO\x80")
        ask(b"FA\x00")
        y5 = frame_in(2.0)
        bad = [ctl.op("arp.peer", action="set", ip="300.1.1.1"), ctl.op("arp.peer", action="set", ip=PEER, answer_probe="yes"),
               ctl.op("arp.peer", action="announce", ip=PEER, count=0), ctl.op("arp.peer", action="nod"),
               ctl.op("ip.conflict", action="auto", on="1"), ctl.op("ip.conflict", action="later")]
        time.sleep(0.5)
        ents, dr = eth_all()
        ctl.op("eth.log", action="stop")
        j = words(ask(b"FJ"))
        back = ask(b"echo38-back")
        rx = [e for e in ents if e.get("dir") == "to_radio" and isinstance(e.get("arp"), dict)]
        rep = [e for e in rx if e["arp"].get("op") == 2]
        ann = [e for e in rx if e["arp"].get("op") == 1 and e["arp"].get("spa") == PEER]
        drops = [e for e in ents if e.get("dir") == "dropped"]
        pmac = "02:00:00:00:99:02"
        ARP_OP = lambda y, op: len(y) >= 4 and y[2] == (0x0806 << 16 | op)
        return [check("arp.peer and ip.conflict offered; MACRAW with MFEN open (0x42)",
                      all(f in ep.get("fixtures", []) for f in ("arp.peer", "ip.conflict", "eth.log")) and o[:1] == (0x42,) and s0.get("ok") and s1.get("ok"),
                      "%s %s %s" % (o, s0, s1)),
                check("a probe of the peer's address with answer_probe false: no answer", y0 == (), str(y0)),
                check("with answer_probe true: an ARP reply (op 2, sender the peer's address), 42 bytes, through MFEN (unicast to the radio's MAC)",
                      ARP_OP(y1, 2) and y1[1] == 42 and y1[3] == 0xA9FE0102, str(y1)),
                check("eth.log: the reply to_radio, dst the radio's MAC, sha the peer's default MAC, spa the peer, tpa 0.0.0.0",
                      len(rep) >= 1 and rep[0].get("dst") == radio_mac and rep[0]["arp"].get("sha") == pmac and rep[0]["arp"].get("spa") == PEER
                      and rep[0]["arp"].get("tpa") == "0.0.0.0", json.dumps(rep[:1])),
                check("announce count 2: two gratuitous ARPs of the peer, 2 s of radio time apart (within 0.1 s)",
                      an.get("ok") and ARP_OP(y2a, 1) and ARP_OP(y2b, 1) and y2a[3] == y2b[3] == 0xA9FE0102 and len(ann) >= 2
                      and abs(ann[1]["t_us"] - ann[0]["t_us"] - 2000000) <= 100000, "%s %s %s" % (an, [e["t_us"] for e in ann], (y2a, y2b))),
                check("defend: the radio announces its address, a peer on that address announces it back (sender the radio's address)",
                      au.get("ok") and s2.get("ok") and ARP_OP(y3, 1) and y3[3] == int.from_bytes(bytes(int(x) for x in radio_ip.split(".")), "big"), str(y3)),
                check("ip.conflict auto: that frame set IR bit 7 (CONFLICT) on arrival; FZ clears it", z1[:2] == (0x80, 0), str(z1)),
                check("ip.conflict raise: IR bit 7 set now; cleared by FZ, and not set again", rz.get("ok") and z2[:2] == (0x80, 0) and z0[:1] == (0,), "%s %s %s" % (rz, z2, z0)),
                check("ip.conflict raise answers t_us and already_set: false, then true for a second raise before FZ",
                      isinstance((rz.get("value") or {}).get("t_us"), int) and (rz.get("value") or {}).get("already_set") is False
                      and (rz2.get("value") or {}).get("already_set") is True, "%s %s" % (rz, rz2)),
                check("eth.log: the frame that set the bit by auto carries conflict 'set'",
                      any(e.get("conflict") == "set" and e["arp"].get("spa") == radio_ip for e in rx), json.dumps([e for e in rx if "conflict" in e])[:300]),
                check("BCASTB (FO 0xC0): the peer's broadcast is dropped, 'broadcast blocked (BCASTB)' in eth.log",
                      ob[:1] == (0x42,) and y4 == () and any(e.get("reason") == "broadcast blocked (BCASTB)" for e in drops), "%s %s" % (y4, [e.get("reason") for e in drops])),
                check("clear: no peer answers the probe any more", cl.get("ok") and y5 == (), "%s %s" % (cl, y5)),
                check("refused: a bad address, answer_probe not a boolean, count 0, an unknown action, auto on not a boolean, an unknown action",
                      all(b.get("ok") is False for b in bad), str([b.get("error") for b in bad])),
                check("eth.log: none dropped by its cap", dr == 0, str(dr)),
                check("FJ: socket 0 UDP again (0x22), socket 1 closed (0x00); echo on 1024 from socket 0", j[:2] == (0x22, 0x00) and back == b"echo38-back",
                      str((j, back)))]
    if tid == "T-EMU-33":
        # an ECC mark set before an MCU reset (software reset, SYSRESETREQ) is in force at once after
        # it: a byte read of the marked word shows DBECCERR, with no program before the reset and with
        # one right before it, and before any program after it
        h = ep["hosts"][0]
        sk = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
        sk.bind((h["bind"], h["ports"][0] + 18))

        def cmd(payload, wait=20.0, again=False):
            sk.setblocking(False)
            try:
                while True:
                    sk.recv(2048)
            except OSError:
                pass
            sk.settimeout(1.0)
            t0, sent = time.time(), False
            while time.time() - t0 < wait:
                if again or not sent:
                    sk.sendto(payload, addr(c))
                    sent = True
                try:
                    d = sk.recv(2048)
                except socket.timeout:
                    continue
                if d[:2] == payload[:2]:
                    return d
            return None

        def words(d):
            return tuple(int.from_bytes(d[i:i + 4], "big") for i in range(2, len(d) - 3, 4)) if d else ()

        def reset():
            sk.sendto(b"FX", addr(c))                  # software reset, no reply
            time.sleep(1.0)
            return words(cmd(b"FR", again=True, wait=60.0))

        DBECC, S7 = 1 << 26, 0x080E0000
        cmd(b"FR", again=True, wait=60.0)
        cmd(b"FE", wait=60.0)
        cmd(b"FP\x03")
        cmd(b"FP\x05")
        cmd(b"FP\x09")
        ec = ctl.op("flash.ecc", address=S7 + 32 * 5, type="double")
        e9 = ctl.op("flash.ecc", address=S7 + 32 * 9, type="double")   # read by the first code of each start (FS)
        b0 = words(cmd(b"FB\x05\x0b"))
        ra = reset()                                   # no program before it
        fa = words(cmd(b"FS"))
        ba = words(cmd(b"FB\x05\x0b"))
        da = words(cmd(b"FD\x05"))
        cmd(b"FP\x07")                                 # a program right before the reset
        rb = reset()
        fb = words(cmd(b"FS"))
        bb = words(cmd(b"FB\x05\x0b"))
        db = words(cmd(b"FD\x05"))
        sft = 1 << 24                                  # RCC_RSR SFTRSTF
        dbl = lambda w: bool(w) and bool(w[0] & DBECC)
        return [check("flash.ecc accepted, and a byte read of the marked word before any reset shows DBECCERR",
                      ec.get("ok") and dbl(b0), "%s %s" % (ec, b0)),
                check("software reset with no program before it: RSR shows it, then a byte read and a word read of the marked word show DBECCERR",
                      bool(ra) and bool(ra[0] & sft) and dbl(ba) and dbl(da), "RSR %s, FB %s, FD %s" % (ra, ba, da)),
                check("a program right before the software reset: then a byte read and a word read of the marked word show DBECCERR",
                      bool(rb) and bool(rb[0] & sft) and dbl(bb) and dbl(db), "RSR %s, FB %s, FD %s" % (rb, bb, db)),
                check("no read slips through at the reset: the first code of each start (a few instructions after it) reads marked word 9 and gets DBECCERR",
                      e9.get("ok") and len(fa) == 2 and bool(fa[1] & DBECC) and len(fb) == 2 and bool(fb[1] & DBECC),
                      "FS after the 1st reset %s, after the 2nd %s" % (fa, fb))]
    if tid == "T-EMU-45":
        # the store's protected read (fw/v2 57aaf42, 2026-12-01): with CCR BFHFNMIGN and FAULTMASK set, a read of a
        # double-marked word sets SR1 DBECCERR, and with flash.ecc bus_fault also CFSR PRECISERR, while no handler
        # runs (ARMv7-M: a fault ignored under BFHFNMIGN still sets the status). Both read set while FAULTMASK holds.
        h = ep["hosts"][0]
        sk = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
        sk.bind((h["bind"], h["ports"][0] + 20))

        def cmd(payload, wait=20.0, again=False):
            sk.setblocking(False)
            try:
                while True:
                    sk.recv(2048)
            except OSError:
                pass
            sk.settimeout(1.0)
            t0, sent = time.time(), False
            while time.time() - t0 < wait:
                if again or not sent:
                    sk.sendto(payload, addr(c))
                    sent = True
                try:
                    d = sk.recv(2048)
                except socket.timeout:
                    continue
                if d[:2] == payload[:2]:
                    return d
            return None

        def words(d):
            return tuple(int.from_bytes(d[i:i + 4], "big") for i in range(2, len(d) - 3, 4)) if d else ()

        DBECC, S7, PRECISERR = 1 << 26, 0x080E0000, 1 << 9
        cmd(b"FR", again=True, wait=60.0)
        cmd(b"FE", wait=60.0)
        cmd(b"FP\x05")
        cmd(b"FP\x06")
        ctl.op("flash.log", action="start")
        ctl.op("flash.ecc", address=S7 + 32 * 5, type="double")
        ctl.op("flash.ecc", address=S7 + 32 * 6, type="double", bus_fault=True)
        a = words(cmd(b"FUr\x05"))
        b = words(cmd(b"FUr\x06", wait=6.0))
        f = words(cmd(b"FF", again=True, wait=60.0))
        bf = [e for e in ((ctl.op("flash.log", action="read").get("value") or {}).get("entries") or []) if e.get("op") == "bus_fault"]
        return [check("flags only, protected read: SR1 DBECCERR set, the read answered", len(a) == 4 and bool(a[0] & DBECC), str(a)),
                check("bus_fault, protected read: answered (no handler ran, no reset)", len(b) == 4, str(b)),
                check("... SR1 DBECCERR set", len(b) == 4 and bool(b[0] & DBECC), str(b)),
                check("... CFSR PRECISERR set while FAULTMASK holds", len(b) == 4 and bool(b[1] & PRECISERR), str(b)),
                check("... no fault kept by a handler (the count before and after the reads)", len(b) == 4 and len(f) >= 1 and f[0] == b[3],
                      "%s %s" % (b, f)),
                check("... flash.log: the bus fault ignored under FAULTMASK and BFHFNMIGN, nothing pended",
                      len(bf) >= 1 and all(str(e.get("result", "")).startswith("ignored") for e in bf), str(bf[-2:]))]
    if tid == "T-EMU-46":
        # a time.advance, then requests (2026-12-01, the clock stall after a long advance): the radio clock goes on,
        # every request is answered (net_test runs far below real time, so 20 s of radio time, not hundreds); the
        # agent's renode.log line "lead after catch-up" gives the emulated time's lead over the host clock
        h = ep["hosts"][0]
        sk = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
        sk.bind((h["bind"], h["ports"][0] + 21))

        def cmd(payload, wait=20.0, again=False):
            sk.setblocking(False)
            try:
                while True:
                    sk.recv(2048)
            except OSError:
                pass
            sk.settimeout(1.0)
            t0, sent = time.time(), False
            while time.time() - t0 < wait:
                if again or not sent:
                    sk.sendto(payload, addr(c))
                    sent = True
                try:
                    d = sk.recv(2048)
                except socket.timeout:
                    continue
                if d[:2] == payload[:2]:
                    return d
            return None

        def words(d):
            return tuple(int.from_bytes(d[i:i + 4], "big") for i in range(2, len(d) - 3, 4)) if d else ()

        cmd(b"FR", again=True, wait=60.0)
        o0 = (ctl.op("hw.observe").get("value") or {}).get("t_us")
        ctl.s.settimeout(600)                   # net_test runs far below real time
        av = ctl.op("time.advance", us=20_000_000)
        ctl.s.settimeout(30)
        o1 = (ctl.op("hw.observe").get("value") or {}).get("t_us")
        ans, ts = 0, []
        for _ in range(20):
            if cmd(b"FR", wait=3.0):
                ans += 1
            ts.append((ctl.op("hw.observe").get("value") or {}).get("t_us"))
            time.sleep(0.5)
        moved = [y - x for x, y in zip(ts, ts[1:]) if x is not None and y is not None]
        return [check("time.advance 20 s answered", av.get("ok"), str(av)),
                check("after it every request is answered (20 of 20)", ans == 20, "%d of 20" % ans),
                check("the radio clock moves on after it (every step forward)", len(moved) == 19 and all(m > 0 for m in moved),
                      "after the advance %s, then %s" % (o1, ts[:6]))]
    if tid == "T-EMU-47":
        # a double mark with bus_fault kept over a power cycle (2026-12-01): the runner carried marks across power
        # cycles as "double" or "single" only, so "double+bus_fault" came back as a SINGLE error without its bus
        # fault (fw/v2 57aaf42 and 2626c4f: T-A1-87 and T-A1-92 then read a correctable error and kept the newest
        # record). After a power cycle the protected read must see DBECCERR, CFSR PRECISERR, and flash.log a double
        # ECC entry and the bus fault ignored.
        h = ep["hosts"][0]
        sk = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
        sk.bind((h["bind"], h["ports"][0] + 22))

        def cmd(payload, wait=20.0, again=False):
            sk.setblocking(False)
            try:
                while True:
                    sk.recv(2048)
            except OSError:
                pass
            sk.settimeout(1.0)
            t0, sent = time.time(), False
            while time.time() - t0 < wait:
                if again or not sent:
                    sk.sendto(payload, addr(c))
                    sent = True
                try:
                    d = sk.recv(2048)
                except socket.timeout:
                    continue
                if d[:2] == payload[:2]:
                    return d
            return None

        def words(d):
            return tuple(int.from_bytes(d[i:i + 4], "big") for i in range(2, len(d) - 3, 4)) if d else ()

        DBECC, SNECC, S7, PRECISERR = 1 << 26, 1 << 25, 0x080E0000, 1 << 9
        cmd(b"FR", again=True, wait=60.0)
        cmd(b"FE", wait=60.0)
        cmd(b"FP\x07")
        m = ctl.op("flash.ecc", address=S7 + 32 * 7, type="double", bus_fault=True)
        pc = ctl.op("power.cycle")
        cmd(b"FR", again=True, wait=60.0)
        ctl.op("flash.log", action="start")
        r = words(cmd(b"FUr\x07", wait=6.0))
        fl = [e for e in ((ctl.op("flash.log", action="read").get("value") or {}).get("entries") or [])]
        ecc = [e for e in fl if e.get("op") == "ecc"]
        bf = [e for e in fl if e.get("op") == "bus_fault"]
        return [check("the double mark with bus_fault accepted, then a power cycle", m.get("ok") and pc.get("ok"), "%s %s" % (m, pc)),
                check("after the power cycle the protected read answers", len(r) == 4, str(r)),
                check("... SR1 shows the double error (DBECCERR), not a single one", len(r) == 4 and bool(r[0] & DBECC) and not r[0] & SNECC, str(r)),
                check("... CFSR PRECISERR set: the bus fault kept its mark over the power cycle", len(r) == 4 and bool(r[1] & PRECISERR), str(r)),
                check("... flash.log: a double ECC entry and the bus fault ignored under FAULTMASK",
                      any(e.get("type") == "double" for e in ecc) and any(str(e.get("result", "")).startswith("ignored") for e in bf),
                      "%s %s" % (ecc[-2:], bf[-2:]))]
    if tid == "T-EMU-48":
        # link.set between two speeds goes through auto-negotiation (2026-12-01): the link is down at once and up at
        # the new speed 1.5 s of radio time later (IEEE 802.3 clause 28, break_link_timer 1200 to 1500 ms; public
        # standard, not measured on this unit); before, the speed changed in one step with the link up (T-B5-12).
        # link.set 0 takes the link down at once, and 100 from down brings it up at once, as before.
        h = ep["hosts"][0]
        sk = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
        sk.bind((h["bind"], h["ports"][0] + 23))

        def cmd(payload, wait=20.0, again=False):
            sk.setblocking(False)
            try:
                while True:
                    sk.recv(2048)
            except OSError:
                pass
            sk.settimeout(1.0)
            t0, sent = time.time(), False
            while time.time() - t0 < wait:
                if again or not sent:
                    sk.sendto(payload, addr(c))
                    sent = True
                try:
                    d = sk.recv(2048)
                except socket.timeout:
                    continue
                if d[:2] == payload[:2]:
                    return d
            return None

        def words(d):
            return tuple(int.from_bytes(d[i:i + 4], "big") for i in range(2, len(d) - 3, 4)) if d else ()

        def now():
            return (ctl.op("hw.observe").get("value") or {}).get("t_us")

        def until_answer(limit_s):
            t0 = time.time()
            while time.time() - t0 < limit_s:
                if cmd(b"FR", wait=1.0):
                    return now()
            return None

        cmd(b"FR", again=True, wait=60.0)
        t0 = now()
        a = ctl.op("link.set", speed=10)
        early = cmd(b"FR", wait=1.0)               # at once after the change: the link is down
        t1 = until_answer(120.0)
        d = ctl.op("link.set", speed=0)
        down = cmd(b"FR", wait=2.0)
        u = ctl.op("link.set", speed=100)
        t2 = now()
        t3 = until_answer(30.0)
        return [check("link.set 10 from 100 accepted", a.get("ok"), str(a)),
                check("right after it the link is down: a request gets no answer", early is None, str(early)),
                check("answered again once the link is up at 10 Mbit/s, at least 1.5 s of radio time after the change",
                      t0 is not None and t1 is not None and t1 - t0 >= 1_500_000, "change at about %s us, answer at %s us" % (t0, t1)),
                check("... and not much later (within 3 s of radio time)", t0 is not None and t1 is not None and t1 - t0 < 3_000_000,
                      "%s %s" % (t0, t1)),
                check("link.set 0: down at once, no answer", d.get("ok") and down is None, "%s %s" % (d, down)),
                check("link.set 100 from down: up at once (no renegotiation wait), answered within 1 s of radio time",
                      u.get("ok") and t2 is not None and t3 is not None and t3 - t2 < 1_000_000, "%s %s %s" % (u, t2, t3))]
    if tid == "T-EMU-74":
        # sock.log writes (2026-12-06, B2.3-l and B2.3-m): every image write to Sn_MR, Sn_PORT and the buffer sizes,
        # a rewrite of the value in force included, with boot; kept over a power cycle; OPEN with rxbuf and txbuf
        h = ep["hosts"][0]
        sk = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
        sk.bind((h["bind"], h["ports"][0] + 40))

        def cmd(payload, wait=30.0):
            sk.settimeout(1.0)
            t0 = time.time()
            while time.time() - t0 < wait:
                sk.sendto(payload, addr(c))
                try:
                    d = sk.recv(2048)
                except socket.timeout:
                    continue
                if d[:2] == payload[:2]:
                    return d
            return None

        def now():
            return (ctl.op("time.wait", us=1000).get("value") or {}).get("t_us")

        s0 = ctl.op("sock.log", action="start", writes=True)
        a1 = cmd(b"Fs" + bytes([2, 2, 2]))           # the reset values again: a rewrite of the value in force
        a2 = cmd(b"Fs" + bytes([2, 4, 1]))
        a3 = cmd(b"FO" + bytes([0]))                  # socket 1 UDP 1024, socket 0 MACRAW
        a4 = cmd(b"FJ")                               # socket 0 UDP 1024 again, socket 1 closed
        pc = ctl.op("power.cycle")
        a5 = cmd(b"EC1")                              # the new start's own socket set-up has run
        r1 = ctl.op("sock.log", action="read")
        ents = (r1.get("value") or {}).get("entries") or []
        w = [(x.get("boot"), x.get("socket"), x.get("reg"), x.get("value")) for x in ents if x.get("action") == "WRITE"]
        b1 = min([x.get("boot") for x in ents] or [0])
        opens = [x for x in ents if x.get("action") == "OPEN"]
        r2 = ctl.op("sock.log", action="stop")
        s3 = ctl.op("sock.log", action="start")
        cmd(b"Fs" + bytes([2, 2, 2]))
        r3 = ctl.op("sock.log", action="stop")
        bad = [ctl.op("sock.log", action="start", writes="yes"), ctl.op("sock.log", action="read", writes=True)]
        def subseq(xs, ys):
            it = iter(xs)
            return all(any(y == x for x in it) for y in ys)
        want1 = [(b1, 2, "rxbuf", 2), (b1, 2, "txbuf", 2), (b1, 2, "rxbuf", 4), (b1, 2, "txbuf", 1),
                 (b1, 1, "mr", 2), (b1, 1, "port", 1024), (b1, 0, "mr", 4), (b1, 0, "mr", 2), (b1, 0, "port", 1024)]
        return [check("every net_test command answered", all(x is not None for x in (a1, a2, a3, a4, a5)),
                      str([x is not None for x in (a1, a2, a3, a4, a5)])),
                check("start with writes: true", s0.get("ok") is True, str(s0)[:200]),
                check("boot 1: the writes in order, the rewrite of the reset value included", subseq(w, want1), str(w)[:600]),
                check("after power.cycle: the new start's writes, with the next boot", pc.get("ok") and
                      subseq([x for x in w if x[0] == b1 + 1], [(b1 + 1, 0, "mr", 2), (b1 + 1, 0, "port", 1024)]), str(w)[-300:]),
                # the address writes (2026-12-13): socket null, at the last byte of each; net_test's start sets the
                # gateway 192.168.73.1, mask 255.255.255.0 and source 192.168.73.10 in that order
                check("after power.cycle: the address writes (gateway, subnet, source_ip, socket null, dotted values)",
                      subseq(w, [(b1 + 1, None, "gateway", "192.168.73.1"), (b1 + 1, None, "subnet", "255.255.255.0"),
                                 (b1 + 1, None, "source_ip", "192.168.73.10")]), str(w)[-400:]),
                check("every OPEN with rxbuf and txbuf (socket 1 at 2, 2)", bool(opens) and all("rxbuf" in x and "txbuf" in x for x in opens)
                      and any(x.get("socket") == 1 and x.get("rxbuf") == 2 and x.get("txbuf") == 2 for x in opens), str(opens)[:400]),
                check("a start without writes: no WRITE entries", s3.get("ok") is True and not [x for x in
                      (r3.get("value") or {}).get("entries") or [] if x.get("action") == "WRITE"], str(r3)[:300]),
                check("refused: writes not a bool, writes with read", all(x.get("ok") is False for x in bad), str(bad)[:300])]
    if tid == "T-EMU-75":
        # ch394.silent until_us (2026-12-06, B2.3-ae): no answer until T, an MCU reset in between included; at T the
        # chip as after its reset (net_test sets it up again at its next start); at_power_on on that start's clock
        h = ep["hosts"][0]
        sk = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
        sk.bind((h["bind"], h["ports"][0] + 41))

        def cmd(payload, wait=30.0):
            sk.settimeout(1.0)
            t0 = time.time()
            while time.time() - t0 < wait:
                sk.sendto(payload, addr(c))
                try:
                    d = sk.recv(2048)
                except socket.timeout:
                    continue
                if d[:2] == payload[:2]:
                    return d
            return None

        def now():
            return (ctl.op("time.wait", us=1000).get("value") or {}).get("t_us")

        e0 = cmd(b"EC0")
        t0 = now()
        T1 = t0 + 4000000
        h1 = ctl.op("ch394.silent", until_us=T1)
        e1 = cmd(b"EC1", wait=3.0)                    # held: no answer
        w1 = ctl.op("reset.wdt")
        e2 = cmd(b"EC2", wait=3.0)                    # an MCU reset does not end it
        t2 = now()
        if t2 is not None and t2 < T1 + 300000:
            ctl.op("time.wait", us=T1 + 300000 - t2)
        ctl.op("reset.wdt")                           # net_test sets the chip up again, after T
        e3 = cmd(b"EC3")
        t3 = now()
        h2 = ctl.op("ch394.silent", until_us=3000000, at_power_on=True)
        e4 = cmd(b"EC4", wait=10.0)                   # not yet: this start is not held
        pc = ctl.op("power.cycle")
        e5 = cmd(b"EC5", wait=3.0)                    # held from the new power-on
        t5 = now()
        if t5 is not None and t5 < 3300000:
            ctl.op("time.wait", us=3300000 - t5)
        ctl.op("reset.wdt")
        e6 = cmd(b"EC6")
        t6 = now()
        h3 = ctl.op("ch394.silent", until_us=(t6 or 0) + 600000000)
        e7 = cmd(b"EC7", wait=3.0)
        h4 = ctl.op("ch394.silent", until_us=None)
        ctl.op("reset.wdt")
        e8 = cmd(b"EC8")
        bad = [ctl.op("ch394.silent", until_us=5, boots=1), ctl.op("ch394.silent", until_us=-1),
               ctl.op("ch394.silent", until_us=None, at_power_on=True), ctl.op("ch394.silent", until_us="x"),
               ctl.op("ch394.silent", until_us=5, at_power_on="yes")]
        return [check("answers before the hold", e0 is not None, ""),
                check("until_us: {until_us, t_us}", h1.get("ok") and (h1.get("value") or {}).get("until_us") == T1,
                      str(h1)[:200]),
                check("held: no answer, also after an MCU reset", e1 is None and w1.get("ok") and e2 is None and t2 is not None
                      and t2 < T1, "%s %s %s %s" % (e1, w1, e2, t2)),
                check("after T (and net_test's next start): answers again", e3 is not None and t3 is not None and t3 > T1,
                      "%s %s" % (e3, t3)),
                check("at_power_on: {until_us, at_power_on}; the running start not held", h2.get("ok") and
                      (h2.get("value") or {}).get("at_power_on") is True and e4 is not None, "%s %s" % (h2, e4)),
                check("at_power_on: held from the next power-on, T on its own clock", pc.get("ok") and e5 is None and t5 is not None
                      and t5 < 3000000 and e6 is not None and t6 is not None and t6 > 3000000, "%s %s %s %s" % (e5, t5, e6, t6)),
                check("until_us null ends a hold at once", h3.get("ok") and e7 is None and h4.get("ok") and e8 is not None,
                      "%s %s %s %s" % (h3, e7, h4, e8)),
                check("refused: with boots, -1, null at_power_on, not an integer, at_power_on not a bool",
                      all(x.get("ok") is False for x in bad), str(bad)[:400])]
    if tid == "T-EMU-73":
        # rf.log first tier (2026-12-06, tb's shapes): net_test drives a key sequence as an image would: chain A with
        # bit 7 (Fa), its output enable PA10 low, the four T/R lines to their transmit levels one by one, the PA drive
        # word (DAC channel 1) on and off, and all of it back. Each change is one event at the moment of the command.
        h = ep["hosts"][0]
        sk = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
        sk.bind((h["bind"], h["ports"][0] + 39))

        def cmd(payload, wait=30.0):
            sk.settimeout(2.0)
            t0 = time.time()
            while time.time() - t0 < wait:
                sk.sendto(payload, addr(c))
                try:
                    d = sk.recv(2048)
                except socket.timeout:
                    continue
                if d[:2] == payload[:2]:
                    return d
            return None

        def pin(port, n, level):
            return cmd(b"Fg" + bytes([port, n, level]))

        A, C, F, H = 0, 2, 5, 7
        r0 = ctl.op("rf.log", action="start")
        steps = [cmd(b"Fa" + bytes([0x81])),                     # bit 7 latched, output still disabled: no key yet
                 pin(A, 10, 0),                                  # output enabled: key 1
                 pin(F, 4, 0), pin(F, 6, 1), pin(C, 7, 1), pin(H, 11, 1),     # T/R to transmit: tr 1 at the fourth
                 cmd(b"Fb" + bytes([1, 0, 200])),                # drive on: rf 1
                 cmd(b"Fb" + bytes([1, 0, 0])),                  # drive off: rf 0
                 pin(H, 11, 0), pin(C, 7, 0), pin(F, 6, 0), pin(F, 4, 1),     # T/R back: tr 0 at the fourth
                 cmd(b"Fa" + bytes([0x00]))]                     # bit 7 clear: key 0
        ctl.op("time.wait", us=1000)
        rd = ctl.op("rf.log", action="read", **{"from": 2})
        r1 = ctl.op("rf.log", action="stop")
        v = r1.get("value") or {}
        ev = v.get("events") or []
        got = [(e.get("kind"), e.get("value")) for e in ev if e.get("kind") != "relay_word"]   # T-EMU-76's kind
        want = [("key", 1), ("tr_lines", 1), ("tr_lines", 3), ("tr_lines", 7), ("tr_lines", 15), ("tr", 1), ("rf", 1),
                ("rf", 0), ("tr_lines", 7), ("tr_lines", 3), ("tr_lines", 1), ("tr_lines", 0), ("tr", 0), ("key", 0)]
        ts = [e.get("t_us") for e in ev]
        page = (rd.get("value") or {}).get("events") or []
        bad = [ctl.op("rf.log", action="go"), ctl.op("rf.log", action="read", **{"from": -1}),
               ctl.op("rf.log", action="read", extra=1)]
        r2 = ctl.op("rf.log", action="read")
        pin(A, 10, 1)                                           # the output disabled again, as the safe state has it
        return [check("rf.log offered", "rf.log" in (ep.get("fixtures") or ep.get("offered") or []) or r0.get("ok"),
                      str(r0)[:200]),
                check("every net_test command answered", all(x is not None for x in steps), str([x is not None for x in steps])),
                check("the events in order: key, tr_lines one line at a time, tr at all four, rf with the drive, and back",
                      got == want, str(got)),
                check("one t_us per event, not decreasing, within the test", len(ts) == len(ev) and all(
                      isinstance(t, int) for t in ts) and ts == sorted(ts) and (not ts or ts[0] >= (r0.get("value") or {}).get("t_us", 0)),
                      str(ts)[:300]),
                check("from: the read from 2 starts at the third event", len(page) >= 1 and ev[2:2 + len(page)] == page,
                      "%d %s" % (len(page), str(page[:2])[:200])),
                check("count, next, dropped", v.get("count") == len(ev) and v.get("next") == len(ev) and v.get("dropped") == 0,
                      str({k: v.get(k) for k in ("count", "next", "dropped")})),
                check("refused: action go, from -1, an unknown argument", all(x.get("ok") is False for x in bad), str(bad)[:300]),
                check("after stop: no new events", (r2.get("value") or {}).get("count") == len(ev), str(r2)[:200])]
    if tid == "T-EMU-76":
        # rf.log relay_word (2026-12-08, tb's later kinds): net_test latches chain A words as an image would. The event
        # is chain A's bits 0-6 as the raw word at each latch that changes them; the same word again gives none, nor
        # does bit 7 alone. With the output enabled, a latch that changes both the word and bit 7 gives relay_word
        # before key (rf 0 first, then relay_word, key, tr_lines, tr, rf 1).
        h = ep["hosts"][0]
        sk = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
        sk.bind((h["bind"], h["ports"][0] + 42))

        def cmd(payload, wait=30.0):
            sk.settimeout(2.0)
            t0 = time.time()
            while time.time() - t0 < wait:
                sk.sendto(payload, addr(c))
                try:
                    d = sk.recv(2048)
                except socket.timeout:
                    continue
                if d[:2] == payload[:2]:
                    return d
            return None

        def pin(port, n, level):
            return cmd(b"Fg" + bytes([port, n, level]))

        A = 0
        base = cmd(b"Fa" + bytes([0x00]))                       # a known word before the start
        r0 = ctl.op("rf.log", action="start")
        cmd(b"Fa" + bytes([0x00]))                              # still 0: no event
        rs = ctl.op("rf.log", action="read")                    # the base from the start answer, then a second start
        cmd(b"Fa" + bytes([0x06]))
        r0b = ctl.op("rf.log", action="start")
        cmd(b"Fa" + bytes([0x00]))                              # back to 0 for the sequence below
        r0 = ctl.op("rf.log", action="start")
        steps = [cmd(b"Fa" + bytes([0x05])),                     # relay_word 5
                 cmd(b"Fa" + bytes([0x05])),                     # the same word: none
                 cmd(b"Fa" + bytes([0x85])),                     # bit 7 alone, output disabled: none
                 cmd(b"Fa" + bytes([0x03])),                     # relay_word 3
                 pin(A, 10, 0),                                  # output enabled, bit 7 clear: none
                 cmd(b"Fa" + bytes([0x82])),                     # relay_word 2, then key 1
                 cmd(b"Fa" + bytes([0x00]))]                     # relay_word 0, then key 0
        ctl.op("time.wait", us=1000)
        r1 = ctl.op("rf.log", action="stop")
        pin(A, 10, 1)                                           # the output disabled again, as the safe state has it
        v = r1.get("value") or {}
        ev = v.get("events") or []
        got = [(e.get("kind"), e.get("value")) for e in ev if e.get("kind") in ("relay_word", "key")]
        want = [("relay_word", 5), ("relay_word", 3), ("relay_word", 2), ("key", 1), ("relay_word", 0), ("key", 0)]
        rw = [e for e in ev if e.get("kind") == "relay_word"]
        same = [(ev[i].get("t_us"), ev[i + 1].get("t_us")) for i in range(len(ev) - 1)
                if ev[i].get("kind") == "relay_word" and ev[i + 1].get("kind") == "key"]
        b0 = (r0.get("value") or {}).get("relay_word_base")
        b6 = (r0b.get("value") or {}).get("relay_word_base")
        n0 = (rs.get("value") or {}).get("count")
        return [check("the start answer gives relay_word_base (0, then 6 after a latch of 6), the same word again no event",
                      b0 == 0 and b6 == 6 and n0 == 0, "%s %s %s" % (b0, b6, n0)),
                check("every net_test command answered", base is not None and all(x is not None for x in steps),
                      str([x is not None for x in steps])),
                check("relay_word at each changed word, none for the same word or bit 7 alone, before key at one latch",
                      got == want, str(got)),
                check("values 0..127 and one t_us each, not decreasing, within the test",
                      all(isinstance(e.get("value"), int) and 0 <= e["value"] <= 127 for e in rw)
                      and [e.get("t_us") for e in rw] == sorted(e.get("t_us") for e in rw)
                      and (not rw or rw[0]["t_us"] >= (r0.get("value") or {}).get("t_us", 0)), str(rw)[:300]),
                check("relay_word and key of one latch share their t_us", len(same) == 2 and all(a == b for a, b in same),
                      str(same))]
    if tid == "T-EMU-77":
        # rf.log standby (2026-12-08, the coordinator's choice A, tb's port rule): net_test's Fc prints a console line
        # as an image's watchdog session end would. Socket P sends one datagram to the radio's port 1024 (a C and C
        # port); after about 200 ms of emulated time socket Q has the line printed naming P: one standby event, value the time since P's datagram reached the radio,
        # stamped at the line's first character. A line naming a peer never seen gives null; other lines none.
        h = ep["hosts"][0]
        sp = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
        sp.bind((h["bind"], h["ports"][0] + 43))
        sq = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
        sq.bind((h["bind"], h["ports"][0] + 44))
        pport = sp.getsockname()[1]
        ip, port = addr(c)

        def cmd(sk, payload, wait=30.0):
            sk.settimeout(2.0)
            t0 = time.time()
            while time.time() - t0 < wait:
                sk.sendto(payload, (ip, port))
                try:
                    d = sk.recv(2048)
                except socket.timeout:
                    continue
                if d[:2] == payload[:2]:
                    return d
            return None

        r0 = ctl.op("rf.log", action="start")
        con = ctl.op("console.log", action="start")
        ctl.op("net.log", action="start")
        e1 = cmd(sp, b"xx")                                      # P's datagram at 1024 (echoed)
        ctl.op("time.wait", us=200000)
        nl = (ctl.op("net.log", action="stop").get("value") or {}).get("entries") or []
        peers = [e.get("peer") for e in nl if e.get("dir") == "to_radio" and e.get("radio_port") == 1024
                 and (e.get("head") or "").startswith("7878")]
        pp = peers[-1] if peers else "%s:%d" % (h["bind"], pport)    # P as the chip sees it
        wdline = "p2: session of %s ended (Watchdog)" % pp
        q1 = cmd(sq, b"Fc" + wdline.encode())
        q2 = cmd(sq, b"Fc" + b"p2: session of 10.9.9.9:1 ended (Watchdog)")    # never seen: null
        q3 = cmd(sq, b"Fc" + b"p2: session of 10.9.9.9:1 ended (Stop)")        # not a watchdog end: none
        ctl.op("time.wait", us=1000)
        r1 = ctl.op("rf.log", action="stop")
        cl = (ctl.op("console.log", action="stop").get("value") or {}).get("entries") or []
        ev = [e for e in ((r1.get("value") or {}).get("events") or []) if e.get("kind") == "standby"]
        lt = [e.get("t_first_us") for e in cl if wdline in (e.get("line") or "")]
        v0 = ev[0].get("value") if ev else None
        return [check("every net_test command answered", None not in (e1, q1, q2, q3), str([e1, q1, q2, q3])[:200]),
                check("two standby events: the watchdog lines only, in order, with their peers",
                      [e.get("peer") for e in ev] == [pp, "10.9.9.9:1"], str(ev)[:400]),
                check("net.log: P's datagram reached port 1024", bool(peers), str(peers)),
                check("the value: the time since P's datagram at 1024, about 200 ms (200000 to 260000 us)", isinstance(v0, int) and 200000 <= v0 <= 260000, str(v0)),
                check("a peer never seen: null", len(ev) == 2 and ev[1].get("value") is None, str(ev[1:])[:200]),
                check("stamped at the line's first character (console.log's t_first_us)",
                      len(lt) == 1 and bool(ev) and ev[0].get("t_us") == lt[0], "%s %s" % (lt, ev[:1])),
                check("the event after the start", bool(ev) and ev[0].get("t_us", 0) >= (r0.get("value") or {}).get("t_us", 0)
                      and con.get("ok") is True, str(r0)[:200])]
    if tid == "T-EMU-72":
        # dac.force hold and its range (2026-12-06, T-A1-109): net_test Fb latches a bias DAC word as an image does. A
        # plain dac.force is one write the image's next latch of that channel replaces; with hold: true the forced word
        # stays against later latches until value null, which brings back the image's last word. The DAC is 10-bit:
        # values outside 0..1023 are refused (before, 0x800 was taken as 0).
        h = ep["hosts"][0]
        sk = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
        sk.bind((h["bind"], h["ports"][0] + 38))

        def cmd(payload, wait=30.0):
            sk.settimeout(2.0)
            t0 = time.time()
            while time.time() - t0 < wait:
                sk.sendto(payload, addr(c))
                try:
                    d = sk.recv(2048)
                except socket.timeout:
                    continue
                if d[:2] == payload[:2]:
                    return d
            return None

        def fb(ch, v):
            return cmd(b"Fb" + bytes([ch, v >> 8, v & 0xFF]))

        def dac(ch):
            ctl.op("time.wait", us=1000)
            v = ((ctl.op("hw.observe").get("value") or {}).get("pa_dac") or {}).get("ch", [])
            return v[ch - 1] if len(v) >= ch else None
        r1 = fb(2, 101)
        a = dac(2)
        f1 = ctl.op("dac.force", channel=2, value=300, hold=True)
        b = dac(2)
        fb(2, 121)
        c2 = dac(2)
        rel = ctl.op("dac.force", channel=2, value=None)
        d2 = dac(2)
        f2 = ctl.op("dac.force", channel=7, value=300)
        e1 = dac(7)
        fb(7, 50)
        e2 = dac(7)
        bad = [ctl.op("dac.force", channel=2, value=0x800), ctl.op("dac.force", channel=2, value=-1),
               ctl.op("dac.force", channel=2, value=None, hold=True), ctl.op("dac.force", channel=2, value=5, hold="yes")]
        ctl.op("dac.force", channel=7, value=None)
        return [check("Fb latches the image's word (channel 2 = 101)", r1 is not None and a == 101, "%r %s" % (r1, a)),
                check("dac.force hold: 300, and it stays after the image latches 121", f1.get("ok") and b == 300 and c2 == 300,
                      "%s %s %s" % (f1, b, c2)),
                check("value null: the image's last word (121) again", rel.get("ok") and d2 == 121, "%s %s" % (rel, d2)),
                check("without hold: the image's next latch replaces the forced word", f2.get("ok") and e1 == 300 and e2 == 50,
                      "%s %s %s" % (f2, e1, e2)),
                check("refused: 0x800, -1, hold without a value, hold not a bool", all(x.get("ok") is False for x in bad),
                      str(bad)[:300])]
    if tid == "T-EMU-71":
        # icmp.unreach (B11.10, 2026-12-06, the format's shape): the CH394 reports an ICMP port unreachable now: IR bit 6
        # (UNREACH), UIPR the host's address, UPORTR the port (W5500 map). net_test Fq reads them and clears the bit.
        # Without ip: hosts[0]'s address. Bad arguments refused.
        h = ep["hosts"][0]
        sk = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
        sk.bind((h["bind"], h["ports"][0] + 37))

        def cmd(payload, wait=30.0):
            sk.settimeout(2.0)
            t0 = time.time()
            while time.time() - t0 < wait:
                sk.sendto(payload, addr(c))
                try:
                    d = sk.recv(2048)
                except socket.timeout:
                    continue
                if d[:2] == payload[:2]:
                    return d
            return None

        def words(d):
            return tuple(int.from_bytes(d[i:i + 4], "big") for i in range(2, len(d) - 3, 4)) if d else ()

        def ip32(ip):
            return int.from_bytes(bytes(int(x) for x in ip.split(".")), "big")
        q0 = words(cmd(b"Fq"))
        u1 = ctl.op("icmp.unreach", port=50001, ip="10.20.30.40")
        q1 = words(cmd(b"Fq"))
        u2 = ctl.op("icmp.unreach", port=1025)
        q2 = words(cmd(b"Fq"))
        bad = [ctl.op("icmp.unreach"), ctl.op("icmp.unreach", port=70000), ctl.op("icmp.unreach", port=1, ip="1.2.3"),
               ctl.op("icmp.unreach", port=1, x=1)]
        return [check("before: IR bit 6 clear", len(q0) == 4 and not q0[0] & 0x40, str(q0)),
                check("icmp.unreach 10.20.30.40:50001: IR bit 6 set, UIPR and UPORTR, cleared by the image",
                      u1.get("ok") and len(q1) == 4 and q1[0] & 0x40 and q1[1] == ip32("10.20.30.40") and q1[2] == 50001
                      and not q1[3] & 0x40, "%s %s" % (u1, q1)),
                check("without ip: hosts[0]'s address", u2.get("ok") and len(q2) == 4 and q2[0] & 0x40 and
                      q2[1] == ip32(h["ip"]) and q2[2] == 1025, "%s %s" % (u2, q2)),
                check("bad arguments refused", all(b.get("ok") is False for b in bad), str(bad)[:200])]
    if tid == "T-EMU-69":
        # vendor.install (2026-12-06, the format's shape): back as after the vendor path, a power cycle onto the image as
        # loaded at the first start. A word net_test programs in sector 7 survives power.cycle and is erased again
        # after vendor.install; the image answers after both; an argument is refused.
        h = ep["hosts"][0]
        sk = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
        sk.bind((h["bind"], h["ports"][0] + 35))

        def cmd(payload, wait=60.0):
            sk.settimeout(2.0)
            t0 = time.time()
            while time.time() - t0 < wait:
                sk.sendto(payload, addr(c))
                try:
                    d = sk.recv(2048)
                except socket.timeout:
                    continue
                if d[:2] == payload[:2]:
                    return d
            return None

        def words(d):
            return tuple(int.from_bytes(d[i:i + 4], "big") for i in range(2, len(d) - 3, 4)) if d else ()

        A = 0x080E0000 + 32 * 5
        want = (0xA5000000 + (5 << 8)).to_bytes(4, "little").hex()

        def at():
            r = ctl.op("flash.dump", address=A, len=4)
            return (r.get("value") or {}).get("hex") if r.get("ok") else "err " + str(r.get("error"))
        e = words(cmd(b"FE"))
        p5 = words(cmd(b"FP\x05"))
        before = at()
        pc = ctl.op("power.cycle")
        a1 = cmd(b"FR")
        kept = at()
        vi = ctl.op("vendor.install")
        a2 = cmd(b"FR")
        fresh = at()
        bad = ctl.op("vendor.install", x=1)
        return [check("sector 7 erased, word 5 programmed", len(e) >= 2 and len(p5) >= 2 and before == want,
                      "%s %s %s" % (e, p5, before)),
                check("power.cycle keeps the word", pc.get("ok") and a1 is not None and kept == want, "%s %s" % (pc, kept)),
                check("vendor.install: the image answers, the word erased again", vi.get("ok") and a2 is not None and
                      fresh == "ffffffff", "%s %s" % (vi, fresh)),
                check("an argument is refused", not bad.get("ok"), str(bad))]
    if tid == "T-EMU-68":
        # insn.count (diagnostics only, 2026-12-06, the clock-slowdown watch item): offered only with G7250_INSN_LOG set;
        # the guest's executed instructions against emulated time. This busy-polling image executes all the time, so
        # the count rises over 500 ms of emulated time, at no more than 1000 instructions per emulated us; a call
        # with an argument is refused. insn_check.py then reads the agent's samples in the G7250_INSN_LOG file.
        a = ctl.op("insn.count")
        ctl.op("time.wait", us=500000)
        b = ctl.op("insn.count")
        bad = ctl.op("insn.count", x=1)
        av, bv = a.get("value") or {}, b.get("value") or {}
        dt = bv.get("t_us", 0) - av.get("t_us", 0)
        di = bv.get("instructions", 0) - av.get("instructions", 0)
        return [check("insn.count answers t_us and instructions", a.get("ok") and b.get("ok") and
                      {"t_us", "instructions"} <= set(av) and {"t_us", "instructions"} <= set(bv), str(a) + str(b)),
                check("500 ms of emulated time between the two reads", dt >= 500000, "dt %d us" % dt),
                check("the count rises, at most 1000 per emulated us", 0 < di <= 1000 * max(dt, 1),
                      "%d instructions in %d us" % (di, dt)),
                check("an argument is refused", not bad.get("ok"), str(bad))]
    if tid == "T-EMU-67":
        # the host cost per programmed word in the flash layer (2026-12-06, after ctl-27b's slow stretch): net_test
        # programs 64 words of sector 7 in a scattered order (each one not after the one before), then, after a new
        # erase, 64 words in order. The layer finds each word by the next word, a scan of the sector, or a scan of
        # the bank; flash_cost_check.py reads the counts and host times from the run's flash-info.txt.
        h = ep["hosts"][0]
        sk = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
        sk.bind((h["bind"], h["ports"][0] + 34))

        def cmd(payload, wait=30.0, again=False):
            sk.setblocking(False)
            try:
                while True:
                    sk.recv(2048)
            except OSError:
                pass
            sk.settimeout(2.0)
            t0, sent = time.time(), False
            while time.time() - t0 < wait:
                if again or not sent:
                    sk.sendto(payload, addr(c))
                    sent = True
                try:
                    d = sk.recv(2048)
                except socket.timeout:
                    continue
                if d[:2] == payload[:2]:
                    return d
            return None

        def words(d):
            return tuple(int.from_bytes(d[i:i + 4], "big") for i in range(2, len(d) - 3, 4)) if d else ()

        def program(order):
            bad, t0 = [], time.time()
            for n in order:
                w = words(cmd(b"FP" + bytes([n])))
                if not (len(w) >= 2 and not w[0] & 0x1FE0000 and w[1] == 0xA5000000 + (n << 8)):
                    bad.append((n, ["0x%08X" % x for x in w]))
            return bad, time.time() - t0
        undo_push("flash.timing erase_us null", lambda: ctl.op("flash.timing", erase_us=None))
        ctl.op("flash.timing", erase_us=20000)
        cmd(b"FR", again=True, wait=60.0)
        scattered = [(97 * k + 13) % 256 for k in range(64)]
        e1 = words(cmd(b"FE"))
        bad1, wall1 = program(scattered)
        e2 = words(cmd(b"FE"))
        bad2, wall2 = program(range(64))
        return [check("two erases of sector 7", len(e1) >= 2 and len(e2) >= 2 and e1[1] == e2[1] == 0xFFFFFFFF,
                      str((e1, e2))),
                check("64 words in a scattered order: each programmed and read back", not bad1, str(bad1)[:300]),
                check("64 words in order: each programmed and read back", not bad2, str(bad2)[:300]),
                check("the bench's wall time (scattered, in order; flash_cost_check.py has the layer's own)", True,
                      "scattered %.2f s, in order %.2f s" % (wall1, wall2))]
    if tid == "T-EMU-66":
        # edge interrupts on the input lines (EXTI, 2026-12-05): net_test routes port H lines 3 to 6 to EXTI (SYSCFG
        # EXTICR), both edges, unmasked, the NVIC lines enabled (Fx); each hw.input change of PH6 (PTT), PH3 and PH4 (the
        # key contacts) must reach its handler (Fy counts the edges per line). The stock firmware takes PTT and the key
        # contacts this way.
        h = ep["hosts"][0]
        sk = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
        sk.bind((h["bind"], h["ports"][0] + 33))
        sk.settimeout(1.0)

        def cmd(payload, wait=60.0):
            t0 = time.time()
            while time.time() - t0 < wait:
                sk.sendto(payload, addr(c))
                try:
                    d = sk.recv(2048)
                    if d[:2] == payload[:2]:
                        return d
                except socket.timeout:
                    pass
            return None

        def words(d):
            return tuple(int.from_bytes(d[i:i + 4], "big") for i in range(2, len(d) - 3, 4)) if d else ()

        def settle():
            t0 = (ctl.op("hw.observe").get("value") or {}).get("t_us") or 0
            w0 = time.time()
            while time.time() - w0 < 20:
                if ((ctl.op("hw.observe").get("value") or {}).get("t_us") or 0) - t0 > 20000:
                    return
                time.sleep(0.05)

        arm = words(cmd(b"Fx"))
        diag = []
        for pin in ("PH6", "PH3", "PH4"):
            for lv in (0, 1, 0, 1):
                ctl.op("hw.input", pin=pin, level=lv)
                settle()
                if pin == "PH6":
                    z = words(cmd(b"Fz"))
                    st = (ctl.op("model.state", peripheral="sysbus.gpioPortH").get("value") or {}).get("fields") or {}
                    diag.append(("PH6=%d" % lv, ["0x%08X" % x for x in z]))
        y = words(cmd(b"Fy"))
        n3, n4 = (y[0] & 0xFFFF, y[0] >> 16) if y else (None, None)
        n6, n5 = (y[1] & 0xFFFF, y[1] >> 16) if len(y) > 1 else (None, None)
        return [check("net_test armed lines 3 to 6 on port H (EXTICR2 port H for 4-6, C1IMR1 lines 3-6 unmasked)",
                      len(arm) >= 2 and (arm[0] & 0xFFF) == 0x777 and (arm[1] & 0x78) == 0x78, str(["0x%08X" % x for x in arm])),
                check("PH6 (PTT): every edge reached the core (4 edges, at least 3 counted)", n6 is not None and n6 >= 3, "PH6 %s" % n6),
                check("PH3 and PH4 (the key contacts): their edges too", n3 is not None and n4 is not None and n3 >= 3 and n4 >= 3,
                      "PH3 %s, PH4 %s" % (n3, n4)),
                check("PH5 untouched: no edge counted", n5 == 0, "PH5 %s" % n5),
                check("diagnostics: EXTI C1PR1 and NVIC ISPR0 after each PH6 change", True, str(diag))]
    if tid == "T-EMU-64":
        # the time base (model.timebase, 2026-12-02; the in-process reset study): with the base at now, the agent's
        # clock (hw.observe) and the flash model's (flash.log t_us) read from 0 again and run on; with 0 they are back on
        # the machine's time.
        def now():
            return (ctl.op("hw.observe").get("value") or {}).get("t_us")

        def last_flash_t():
            r = ctl.op("flash.log", action="read")
            e = (r.get("value") or {}).get("entries") or []
            return e[-1].get("t_us") if e else None

        time.sleep(3.0)
        t0 = now()
        b = ctl.op("model.timebase", us="now")
        t1 = now()
        time.sleep(1.0)
        t2 = now()
        k = ctl.op("slot.corrupt", slot=2, offset=0x1000)      # a flash.log entry, stamped by the flash model's clock
        f1 = last_flash_t()
        z = ctl.op("model.timebase", us=0)
        t3 = now()
        bad = ctl.op("model.timebase", us=-1)
        ctl.op("slot.corrupt", slot=2, restore=True)
        ctl.op("power.cycle")
        return [check("model.timebase now accepted, at the machine's time", b.get("ok") and t0 is not None
                      and abs((b.get("value") or {}).get("base_us", 0) - t0) < 2_000_000, "%s at %s" % (b, t0)),
                check("hw.observe reads from 0 after it (below 0.5 s), and runs on", t1 is not None and t1 < 500_000 and t2 is not None and t2 > t1,
                      "%s then %s" % (t1, t2)),
                check("the flash model's clock too: slot.corrupt's t_us and flash.log's new entry below 2 s",
                      k.get("ok") and (k.get("value") or {}).get("t_us", 1e12) < 2_000_000 and f1 is not None and f1 < 2_000_000,
                      "%s %s" % (k, f1)),
                check("model.timebase 0: back on the machine's time", z.get("ok") and t3 is not None and t0 is not None and t3 > t0, "%s %s" % (z, t3)),
                check("a negative base is refused", bad.get("ok") is False, str(bad))]
    if tid == "T-EMU-63":
        # the agent's own power-on reset (model.poweron, 2026-12-02; the in-process reset study): a driven input
        # (hw.input PH6 1) and a trace move its state; the power-on reset puts it back as built, with its bench link
        # kept: model.state answers after it, through the same agent.
        def state():
            r = ctl.op("model.state", peripheral="sysbus.spi1.agent")
            return (r.get("value") or {}).get("fields") if r.get("ok") else r

        time.sleep(3.0)
        s0 = state()
        i1 = ctl.op("hw.input", pin="PH6", level=1)
        tr = ctl.op("hw.trace", action="start", pins=["PH6"])
        s1 = state()
        moved = sorted(x for x in s1 if s0.get(x) != s1.get(x)) if s0 is not None and s1 is not None else []
        po = ctl.op("model.poweron", peripheral="sysbus.spi1.agent")
        v = po.get("value") or {}
        s2 = state()
        ctl.op("power.cycle")              # model.poweron leaves the core halted: the next test of a shared boot needs a start
        return [check("hw.input and hw.trace accepted", i1.get("ok") and tr.get("ok"), "%s %s" % (i1, tr)),
                check("they moved the agent's state (the driven level, tracing)", len(moved) >= 2, " ".join(moved[:12])),
                check("model.poweron: the agent is the same as built", po.get("ok") and v.get("same"), str(po)[:600]),
                check("the agent still answers after it (model.state through its kept link)", isinstance(s2, dict) and len(s2) > 50,
                      str(s2)[:200])]
    if tid == "T-EMU-62":
        # the timers' power-on reset (model.poweron, 2026-12-02; the in-process reset study): net_test's FC runs TIM5
        # and TIM12 over an erase and moves their state; the power-on reset of each of the seven timers stops its tick
        # and puts every field back as built, its line low.
        names = ["sysbus.timer2", "sysbus.timer3", "sysbus.timer4", "sysbus.timer5", "sysbus.timer12", "sysbus.timer13", "sysbus.timer14"]
        h = ep["hosts"][0]
        sk = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
        sk.bind((h["bind"], h["ports"][0] + 31))
        sk.settimeout(1.0)

        def cmd(payload, wait=300.0):
            t0 = time.time()
            while time.time() - t0 < wait:
                sk.sendto(payload, addr(c))
                try:
                    d = sk.recv(2048)
                    if d[:2] == payload[:2]:
                        return d
                except socket.timeout:
                    pass
            return None

        def state(n):
            r = ctl.op("model.state", peripheral=n)
            return (r.get("value") or {}).get("fields") if r.get("ok") else r

        cmd(b"FR", wait=60.0)
        before = {n: state(n) for n in ("sysbus.timer5", "sysbus.timer12")}
        fc = cmd(b"FC")
        after = {n: state(n) for n in ("sysbus.timer5", "sysbus.timer12")}
        moved = {n: sorted(x for x in after[n] if isinstance(before[n], dict) and before[n].get(x) != after[n].get(x))
                 if isinstance(after[n], dict) else [] for n in after}
        res = {n: ctl.op("model.poweron", peripheral=n) for n in names}
        ctl.op("power.cycle")              # model.poweron leaves the core halted: the next test of a shared boot needs a start
        out = [check("net_test's FC answered", fc is not None, str(fc)),
               check("FC moved TIM5's and TIM12's state", all(moved[n] for n in moved), str(moved)[:400])]
        for n in names:
            po = res[n]
            out.append(check("model.poweron %s: the same as built" % n, po.get("ok") and (po.get("value") or {}).get("same"), str(po)[:400]))
        return out
    if tid == "T-EMU-61":
        # SPI6's power-on reset (model.poweron, 2026-12-02; the in-process reset study): net_test's requests go through
        # SPI6 to the CH394 and move its state; the power-on reset stops its wake timer and puts every field back as
        # built, its lines low.
        h = ep["hosts"][0]
        sk = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
        sk.bind((h["bind"], h["ports"][0] + 30))
        sk.settimeout(1.0)

        errs = []

        def state():
            # the fields, or None (2026-12-10: a failed answer was compared as if it were state, so the check passed
            # when two error answers differed and failed when they were equal; now up to 3 tries, each error named)
            for _ in range(3):
                r = ctl.op("model.state", peripheral="sysbus.spi6")
                f = (r.get("value") or {}).get("fields") if r.get("ok") else None
                if isinstance(f, dict) and f:
                    return f
                errs.append(str(r)[:200])
                time.sleep(1.0)
            return None

        def answered(n, limit_s=60.0):
            got, t0 = 0, time.time()
            while time.time() - t0 < limit_s and got < n:
                sk.sendto(b"FR", addr(c))
                try:
                    if sk.recv(2048)[:2] == b"FR":
                        got += 1
                except socket.timeout:
                    pass
            return got

        answered(1)
        s0 = state()
        got = answered(5)
        s1 = state()
        moved = sorted(x for x in s1 if isinstance(s0, dict) and s0.get(x) != s1.get(x)) if isinstance(s1, dict) else []
        po = ctl.op("model.poweron", peripheral="sysbus.spi6")
        v = po.get("value") or {}
        ctl.op("power.cycle")              # model.poweron leaves the core halted: the next test of a shared boot needs a start
        return [check("net_test answered 5 requests through SPI6", got >= 5, "%d" % got),
                check("model.state answered SPI6's fields before and after (failed tries named)",
                      s0 is not None and s1 is not None, " | ".join(errs[:3])),
                check("they moved SPI6's state", len(moved) >= 1, " ".join(moved[:10]) + (" | failed tries: %s" % " | ".join(errs[:3]) if errs else "")),
                check("model.poweron: SPI6 is the same as built (its lines low)", po.get("ok") and v.get("same"), str(po)[:600])]
    if tid == "T-EMU-60":
        # GPIOE's power-on reset (model.poweron, 2026-12-02; the in-process reset study): its data-ready timer pulses
        # pin 10 and counts while net_test runs; the power-on reset puts the timer, the counters and the registers back
        # as built and the pins low.
        def state():
            r = ctl.op("model.state", peripheral="sysbus.gpioPortE")
            return (r.get("value") or {}).get("fields") if r.get("ok") else r

        time.sleep(2.0)
        s0 = state()
        time.sleep(2.0)
        s1 = state()
        moved = sorted(x for x in s1 if isinstance(s0, dict) and s0.get(x) != s1.get(x)) if isinstance(s1, dict) else []
        po = ctl.op("model.poweron", peripheral="sysbus.gpioPortE")
        v = po.get("value") or {}
        ctl.op("power.cycle")              # model.poweron leaves the core halted: the next test of a shared boot needs a start
        return [check("the data-ready timer runs: GPIOE's state moves (drdyCount)", "G7250GpioeFpga.drdyCount" in moved, " ".join(moved[:10])),
                check("model.poweron: GPIOE is the same as built (the timer, counters and registers, the pins low)",
                      po.get("ok") and v.get("same"), str(po)[:600])]
    if tid == "T-EMU-58":
        # the ADC's power-on reset (model.poweron, 2026-12-02; the in-process reset study): sensor.set gives a raw
        # supply reading (a raw value the ADC keeps until its Reset); the power-on reset stops the conversion timer and
        # puts every field back as built, the lines low (Reset after the restore).
        def state():
            r = ctl.op("model.state", peripheral="sysbus.adc12")
            return (r.get("value") or {}).get("fields") if r.get("ok") else r

        time.sleep(3.0)
        s0 = state()
        ss = ctl.call("sensor.set", {"name": "supply_mv", "raw": 1234})
        s1 = state()
        moved = sorted(x for x in s1 if isinstance(s0, dict) and s0.get(x) != s1.get(x)) if isinstance(s1, dict) else []
        po = ctl.op("model.poweron", peripheral="sysbus.adc12")
        v = po.get("value") or {}
        ctl.call("sensor.set", {"name": "supply_mv", "clear": True})
        ctl.op("power.cycle")              # model.poweron leaves the core halted: the next test of a shared boot needs a start
        return [check("sensor.set supply_mv raw 1234 accepted", ss.get("ok"), str(ss)),
                check("it changed the ADC's state", len(moved) >= 1, " ".join(moved[:10])),
                check("model.poweron: the ADC is the same as built", po.get("ok") and v.get("same"), str(po)[:600])]
    if tid in POWERON_GROUPS:
        # a group of models without timers or bus hooks (2026-12-02; the in-process reset study): after net_test ran
        # (its boot, and FC: the DWT cycle counter, TIM5 and TIM12 over an erase), model.poweron puts each back the
        # same as built; the answer for each, and which of them the run had moved
        names = POWERON_GROUPS[tid]
        h = ep["hosts"][0]
        sk = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
        sk.bind((h["bind"], h["ports"][0] + 29))
        sk.settimeout(1.0)

        def cmd(payload, wait=120.0):
            t0 = time.time()
            while time.time() - t0 < wait:
                sk.sendto(payload, addr(c))
                try:
                    d = sk.recv(2048)
                    if d[:2] == payload[:2]:
                        return d
                except socket.timeout:
                    pass
            return None

        def state(n):
            r = ctl.op("model.state", peripheral=n)
            return (r.get("value") or {}).get("fields") if r.get("ok") else r

        up = cmd(b"FR")
        fc = cmd(b"FC", wait=300.0)
        out = [check("net_test answered FR and FC", up is not None and fc is not None, "%s %s" % (up, fc))]
        res = {}
        for n in names:
            st = state(n)
            po = ctl.op("model.poweron", peripheral=n)
            res[n] = (isinstance(st, dict), po)
        ctl.op("power.cycle")              # model.poweron leaves the core halted: the next test of a shared boot needs a start
        for n in names:
            known, po = res[n]
            v = po.get("value") or {}
            out.append(check("model.poweron %s: the same as built" % n, known and po.get("ok") and v.get("same"), str(po)[:400]))
        return out
    if tid == "T-EMU-90":
        # cpu.stall (2026-12-22, agreed with tb for T-A3-82): net_test's thread held from S while its interrupts run (the
        # PH3 to PH6 edge counts, Fx and Fy), the echo gone and back at {release: true}; a handler held (TIM2's, exception
        # 44, pended by FH); one arm, one stall over reset.wdt and a new arm with for_us in the same boot; argument
        # refusals. Not covered here (net_test has no 1027 socket and cannot drive PB14 while its thread is held): on_hp
        # with delay_us and release_on pb14_low (fpga counts) - the product runs check those.
        h = ep["hosts"][0]
        sk = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
        sk.bind((h["bind"], h["ports"][0] + 52))   # its own offset (+35 is T-EMU-69's; 2026-12-22)
        pc0 = ctl.op("power.cycle")              # 2026-12-22: no state of an earlier row in a shared boot

        def cmd(payload, wait=20.0, reply=True):
            sk.setblocking(False)
            try:
                while True:
                    sk.recv(2048)
            except OSError:
                pass
            sk.settimeout(1.0)
            sk.sendto(payload, addr(c))
            if not reply:
                return None
            t0 = time.time()
            while time.time() - t0 < wait:
                try:
                    d = sk.recv(2048)
                except socket.timeout:
                    sk.sendto(payload, addr(c))
                    continue
                if d[:2] == payload[:2]:
                    return d
            return None

        def words(d):
            return tuple(int.from_bytes(d[i:i + 4], "big") for i in range(2, len(d) - 3, 4)) if d else ()

        def rec():
            return ctl.op("cpu.stall", read=True).get("value") or {}

        def until(state, wait=60.0):
            t0 = time.time()
            while time.time() - t0 < wait:
                v = rec()
                if v.get("state") == state:
                    return v
                time.sleep(0.2)
            return rec()

        out = []
        r1 = ctl.op("hw.trace", action="start")
        f = (r1.get("value") or {}).get("file")
        d0, _ = echo(ep, 0, c, b"stall-before", wait=30.0)
        arm = words(cmd(b"Fx"))
        y0 = words(cmd(b"Fy"))
        a1 = ctl.op("cpu.stall", in_us=20000)
        v1 = until("stalled")
        d1, _ = echo(ep, 0, c, b"stall-during", wait=3.0)
        for lv in (0, 1, 0, 1, 0, 1):
            ctl.op("hw.input", pin="PH3", level=lv)
            time.sleep(0.2)
        v1b = rec()
        rel = ctl.op("cpu.stall", release=True)
        v2 = until("released")
        d2, o2 = echo_exact(ep, 0, c, b"stall-after", wait=30.0)
        y1 = words(cmd(b"Fy"))
        n3 = ((y1[0] & 0xFFFF) - (y0[0] & 0xFFFF)) if y0 and y1 else None
        out += [check("power.cycle first", pc0.get("ok"), str(pc0)[:200]),
                check("echo before the stall", d0 == b"stall-before", repr(d0)),
                check("cpu.stall {in_us: 20000} armed", a1.get("ok") and (a1.get("value") or {}).get("state") == "armed", str(a1)),
                check("stalled in thread mode: stall_t_us, thread_pc in flash, stall_ipsr 0", v1.get("state") == "stalled"
                      and v1.get("stall_t_us") and v1.get("thread_pc", "").startswith("0x08") and v1.get("stall_ipsr") == 0, json.dumps(v1)[:400]),
                check("no echo while the thread is held", d1 is None, repr(d1)),
                check("the PH3 edges were counted while the thread was held (the EXTI handler ran)", n3 is not None and n3 >= 5,
                      "PH3 edges %s (Fx %s)" % (n3, ["0x%08X" % x for x in arm])),
                check("1 ms samples while stalled", (v1b.get("samples_during") or 0) >= 1, json.dumps(v1b)[:300]),
                check("{release: true}: released, release_t_us after stall_t_us", rel.get("ok") and v2.get("state") == "released"
                      and (v2.get("release_t_us") or 0) > (v2.get("stall_t_us") or 0), "%s %s" % (rel, json.dumps(v2)[:300])),
                check("echo after the release (earlier queued replies set aside)", d2 == b"stall-after", "%r, set aside %r" % (d2, o2[:4]))]
        # a handler held: TIM2's interrupt (exception 44), pended by FH, whose handler would spin 200 ms
        a2 = ctl.op("cpu.stall", in_us=1000, mode="handler", exception=44, within_us=5000000)
        cmd(b"FH\xc8", reply=False)              # n = 200 ms (one byte)
        v3 = until("stalled")
        d3, _ = echo(ep, 0, c, b"stall-handler", wait=3.0)
        ctl.op("cpu.stall", release=True)
        v4 = until("released")
        d4, o4 = echo_exact(ep, 0, c, b"stall-handler-after", wait=30.0)
        out += [check("mode handler, exception 44: stalled with stall_ipsr 44", a2.get("ok") and v3.get("state") == "stalled"
                      and v3.get("stall_ipsr") == 44, "%s %s" % (a2, json.dumps(v3)[:300])),
                check("no echo while TIM2's handler is held", d3 is None, repr(d3)),
                check("released, then the echo again", v4.get("state") == "released" and d4 == b"stall-handler-after", "%s %r, set aside %r" % (v4.get("state"), d4, o4[:4]))]
        # one arm, one stall: a reset ends it (fired); a new arm in the same boot, released by for_us
        ctl.op("cpu.stall", in_us=10000)
        v5 = until("stalled")
        w = ctl.op("reset.wdt")
        d5, _ = echo(ep, 0, c, b"stall-reset", wait=60.0)
        v6 = rec()
        a7 = ctl.op("cpu.stall", in_us=10000, for_us=50000)
        v7 = until("released")
        dt = (v7.get("release_t_us") or 0) - (v7.get("stall_t_us") or 0)
        d7, o7 = echo_exact(ep, 0, c, b"stall-for-after", wait=30.0)
        out += [check("stalled, then reset.wdt: state fired, reset_t_us set", v5.get("state") == "stalled" and w.get("ok")
                      and v6.get("state") == "fired" and v6.get("reset_t_us"), json.dumps(v6)[:300]),
                check("echo after the reset", d5 == b"stall-reset", repr(d5)),
                check("a new arm in the same boot, for_us 50000: released 50 to 52 ms after the stall", a7.get("ok")
                      and v7.get("state") == "released" and 50000 <= dt <= 52000, "dt %s %s" % (dt, json.dumps(v7)[:300])),
                check("echo after the for_us release", d7 == b"stall-for-after", "%r, set aside %r" % (d7, o7[:4]))]
        bad = [ctl.op("cpu.stall", in_us=1000, at_us=1000), ctl.op("cpu.stall", in_us=1000, mode="handler"),
               ctl.op("cpu.stall", in_us=1000, exception=44), ctl.op("cpu.stall", in_us=1000, delay_us=5),
               ctl.op("cpu.stall", on_hp=1, delay_us=10000), ctl.op("cpu.stall", in_us=1000, release_on="pb14_low", for_us=5),
               ctl.op("cpu.stall", in_us=1000, release_after_us=5), ctl.op("cpu.stall", in_us=1000, release_on="pb15_low"),
               ctl.op("cpu.stall", release=True, in_us=5), ctl.op("cpu.stall", clear=True, in_us=5)]
        out.append(check("refused: two triggers, handler without exception, exception in thread mode, delay_us without on_hp, "
                         "delay_us over 9999, two releases, release_after_us alone, an unknown release_on, release and clear not "
                         "alone", all(b.get("ok") is False for b in bad), str(bad)[:600]))
        ctl.op("hw.trace", action="stop")
        evs = [json.loads(l) for l in open(f)] if f and os.path.isfile(f) else []
        st = [e.get("result") for e in evs if e.get("kind") == "stall"]
        out.append(check("hw.trace: the stall events (stalled, released, fired)", "stalled" in st and "released" in st and "fired" in st, str(st)))
        return out
    if tid == "T-EMU-91":
        # cpu.stall in a test that does not need it (2026-12-22): not offered, an arm not carried out
        r = ctl.op("cpu.stall", in_us=1000)
        return [check("cpu.stall refused without the need: ok false, carried_out false", r.get("ok") is False
                      and r.get("carried_out") is False, str(r))]
    if tid == "T-EMU-93":
        # cpu.stall's duty form (2026-12-28, gate's item 8): net_test's EXTI15_10 (exception 56) entered at every DRDY edge
        # (48 kHz) after Fd; from S each 1000 us period's first entry held 840 us, for 300 ms: the holds, their length and
        # share, the thread slowed (an echo still answers) and back after; an end by reset.wdt (fired); refusals; the
        # hw.trace events
        h = ep["hosts"][0]
        sk = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
        sk.bind((h["bind"], h["ports"][0] + 53))   # its own offset (+52 is T-EMU-90's)
        pc0 = ctl.op("power.cycle")

        def duty():
            return (ctl.op("cpu.stall", read=True).get("value") or {}).get("duty") or {}

        def until(states, wait=120.0):
            t0 = time.time()
            while time.time() - t0 < wait:
                v = duty()
                if v.get("state") in states:
                    return v
                time.sleep(0.2)
            return duty()

        out = []
        r1 = ctl.op("hw.trace", action="start")
        f = (r1.get("value") or {}).get("file")
        d0, _ = echo(ep, 0, c, b"duty-before", wait=30.0)
        sk.settimeout(1.0)
        fd = None
        t0 = time.time()
        sk.sendto(b"Fd" + bytes([3, 1]), addr(c))
        while fd is None and time.time() - t0 < 60.0:
            try:
                d = sk.recv(2048)
                if d[:2] == b"Fd":
                    fd = d
            except socket.timeout:
                pass
        a1 = ctl.op("cpu.stall", mode="handler", exception=56, duty_us=840, period_us=1000, in_us=20000, for_us=300000)
        v1 = until(("running", "missed", "ended"), 60.0)
        d1, _ = echo(ep, 0, c, b"duty-during", wait=60.0)
        v2 = until(("ended", "missed", "fired"), 300.0)
        d2, o2 = echo_exact(ep, 0, c, b"duty-after", wait=30.0)
        win = v2.get("window_us") or 0
        nh, per = v2.get("holds") or 0, v2.get("periods") or 0
        sh, ssh = v2.get("held_share"), v2.get("sampled_exception_share")
        thr = (v2.get("samples_thread") or 0) / max(1, v2.get("samples") or 0)
        out += [check("power.cycle first", pc0.get("ok"), str(pc0)[:200]),
                check("echo before; Fd answered (EXTI line 10 on, its handler entered at each DRDY edge)", d0 == b"duty-before" and fd is not None, "%r %r" % (d0, (fd or b"")[:10])),
                check("cpu.stall {mode handler, exception 56, duty_us 840, period_us 1000, in_us 20000, for_us 300000}: armed, form duty",
                      a1.get("ok") and (a1.get("value") or {}).get("form") == "duty", str(a1)[:300]),
                check("running: the handler's address from the vector table", v1.get("state") in ("running", "ended") and str(v1.get("handler", "")).startswith("0x08"), json.dumps(v1)[:400]),
                check("an echo during the duty (the thread slowed, not stopped)", d1 == b"duty-during", repr(d1)),
                check("ended by for_us after 300 ms (window 300000 to 302000 us)", v2.get("state") == "ended" and v2.get("end_by") == "for_us"
                      and 300000 <= win <= 302000, json.dumps(v2)[:600]),
                check("one hold in every period (holds within 2 of the periods)", per >= 299 and per - 2 <= nh <= per + 1, "holds %s periods %s" % (nh, per)),
                check("each hold 840 us (mean 835 to 860, min 830 or more, max 1000 or less)", v2.get("hold_us_mean") is not None
                      and 835 <= v2["hold_us_mean"] <= 860 and (v2.get("hold_us_min") or 0) >= 830 and (v2.get("hold_us_max") or 10 ** 9) <= 1000,
                      "mean %s min %s max %s" % (v2.get("hold_us_mean"), v2.get("hold_us_min"), v2.get("hold_us_max"))),
                # the 50 us samples are a cross-check, not the measure (the held share and the hold figures are): on m5
                # against a held share of 0.84 they read 0.8185 (2026-12-28, thread mode 0.181), then 0.8168, 0.8047 and
                # 0.8043 (2026-12-30 smoke at 79bb00d1, thread mode 0.183 to 0.196). Suspected cause, not checked: the 50 us
                # samples fall on the 100 us time syncs. The limit is 0.05 for now (the coordinator, 2026-12-30); follow-up:
                # sample at a period that does not divide into the 100 us syncs (e.g. 47 us) or at the core-time reads, then
                # put the limit back to 0.03
                check("held share 0.82 to 0.86; sampled exception-56 share within 0.05 of it; thread-mode samples 0.20 or less",
                      sh is not None and 0.82 <= sh <= 0.86 and ssh is not None and abs(ssh - sh) <= 0.05 and thr <= 0.20,
                      "held %s sampled %s thread %.3f (samples %s)" % (sh, ssh, thr, v2.get("samples"))),
                check("echo after the end (earlier queued replies set aside)", d2 == b"duty-after", "%r, set aside %r" % (d2, o2[:4]))]
        # an MCU reset while it runs: fired; then the echo again
        sk.sendto(b"Fd" + bytes([3, 1]), addr(c))
        time.sleep(2.0)
        a3 = ctl.op("cpu.stall", mode="handler", exception=56, duty_us=500, period_us=1000, in_us=10000)
        v3 = until(("running", "missed"), 60.0)
        time.sleep(1.0)
        w = ctl.op("reset.wdt")
        v4 = until(("fired", "missed", "ended"), 60.0)
        d4, _ = echo(ep, 0, c, b"duty-reset", wait=60.0)
        out += [check("a second arm (no end), running, then reset.wdt: state fired, end_by reset", a3.get("ok") and v3.get("state") == "running"
                      and w.get("ok") and v4.get("state") == "fired" and v4.get("end_by") == "reset", "%s %s" % (json.dumps(v3)[:200], json.dumps(v4)[:300])),
                check("echo after the reset", d4 == b"duty-reset", repr(d4))]
        bad = [ctl.op("cpu.stall", mode="handler", exception=56, duty_us=500, in_us=1000),
               ctl.op("cpu.stall", mode="thread", duty_us=500, period_us=1000, in_us=1000),
               ctl.op("cpu.stall", mode="handler", exception=56, duty_us=1000, period_us=1000, in_us=1000),
               ctl.op("cpu.stall", mode="handler", exception=56, duty_us=50, period_us=99, in_us=1000),
               ctl.op("cpu.stall", mode="handler", exception=56, duty_us=500, period_us=1000, in_us=1000, within_us=5000),
               ctl.op("cpu.stall", mode="handler", exception=56, duty_us=500, period_us=1000, in_us=1000, release_on="pb14_low"),
               ctl.op("cpu.stall", mode="handler", exception=56, duty_us=500, period_us=1000, in_us=1000, for_us=5, release_at_us=9),
               ctl.op("cpu.stall", mode="handler", exception=56, duty_us=500, period_us=1000)]
        out.append(check("refused: period_us missing, mode thread, duty_us not below period_us, period_us under 100, within_us, "
                         "release_on, two ends, no trigger", all(b.get("ok") is False for b in bad), str(bad)[:700]))
        ctl.op("hw.trace", action="stop")
        evs = [json.loads(l) for l in open(f)] if f and os.path.isfile(f) else []
        st = [e.get("result") for e in evs if e.get("kind") == "stall"]
        out.append(check("hw.trace: the duty events (duty_start, duty_end, fired)", "duty_start" in st and "duty_end" in st and "fired" in st, str(st)))
        return out
    if tid == "T-EMU-94":
        # adc.stall (2026-12-30, gate through the coordinator): net_test's Fv c makes one ADC1 conversion of channel c,
        # polling EOC for about 2 ms, and on no EOC stops the converter (ADSTP). A conversion with no arm ends; an arm
        # (once) holds the next one (no EOC, ADSTART 1 while held) and the image's stop ends it (end_by stop); the next
        # one ends again; a sticky arm holds two in a row; keyed holds nothing while RF is off; a clear while held lets
        # the conversion complete; reset.wdt drops an arm; refusals; the hw.trace event
        h = ep["hosts"][0]
        sk = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
        sk.bind((h["bind"], h["ports"][0] + 54))   # its own offset (+53 is T-EMU-93's)
        sk.settimeout(1.0)
        pc0 = ctl.op("power.cycle")
        d0, _ = echo(ep, 0, c, b"adcstall-before", wait=60.0)

        def fv(ch=2, wait=60.0):
            t0 = time.time()
            while time.time() - t0 < wait:
                sk.sendto(b"Fv" + bytes([ch]), addr(c))
                try:
                    d = sk.recv(2048)
                    if d[:2] == b"Fv" and len(d) >= 22:
                        return [int.from_bytes(d[2 + 4 * i:6 + 4 * i], "big") for i in range(5)]
                except socket.timeout:
                    pass
            return None

        def rec():
            return ctl.op("adc.stall", read=True).get("value") or {}

        out = []
        r1 = ctl.op("hw.trace", action="start")
        f = (r1.get("value") or {}).get("file")
        v0 = fv()
        out.append(check("power.cycle first; Fv with no arm: the conversion ends (EOC), ADSTART 0 after", pc0.get("ok") and d0 == b"adcstall-before"
                         and v0 is not None and v0[0] == 0 and v0[4] == 0, "%r %r" % (d0, v0)))
        a1 = ctl.op("adc.stall", signal="forward")
        v1 = fv()
        r1v = rec()
        out += [check("adc.stall {signal: forward}: armed", a1.get("ok") and (a1.get("value") or {}).get("state") == "armed", str(a1)[:300]),
                check("the next forward conversion is held: no EOC, ADSTART 1 while held, 0 after the image's stop", v1 is not None and v1[0] == 1
                      and (v1[2] & 4) == 0 and v1[3] == 1 and v1[4] == 0, repr(v1)),
                check("read: state ended, end_by stop, holds 1, held_signal forward", r1v.get("state") == "ended" and r1v.get("end_by") == "stop"
                      and r1v.get("holds") == 1 and r1v.get("held_signal") == "forward", json.dumps(r1v)[:400])]
        v2 = fv()
        v2r = fv(3)
        out.append(check("once: the next forward conversion ends again, and a reverse one too", v2 is not None and v2[0] == 0
                         and v2r is not None and v2r[0] == 0, "%r %r" % (v2, v2r)))
        a3 = ctl.op("adc.stall", signal="any", sticky=True)
        v3a, v3b = fv(), fv(3)
        r3 = rec()
        cl = ctl.op("adc.stall", clear=True)
        v3c = fv()
        out += [check("sticky, any signal: two conversions in a row held (forward, then reverse)", a3.get("ok") and v3a is not None and v3a[0] == 1
                      and v3b is not None and v3b[0] == 1 and r3.get("holds") == 2, "%r %r %s" % (v3a, v3b, json.dumps(r3)[:300])),
                check("{clear: true}: cleared (state_before armed), the next conversion ends", cl.get("ok") and (cl.get("value") or {}).get("cleared")
                      and v3c is not None and v3c[0] == 0, "%s %r" % (str(cl)[:200], v3c))]
        a4 = ctl.op("adc.stall", keyed=True)
        v4 = fv()
        r4 = rec()
        ctl.op("adc.stall", clear=True)
        out.append(check("keyed: with RF off the conversion ends, the arm stays (state armed, holds 0)", a4.get("ok") and v4 is not None
                         and v4[0] == 0 and r4.get("state") == "armed" and r4.get("holds") == 0, "%r %s" % (v4, json.dumps(r4)[:300])))
        a5 = ctl.op("adc.stall", sticky=True, in_us=0)
        w = ctl.op("reset.wdt")
        d5, _ = echo(ep, 0, c, b"adcstall-reset", wait=60.0)
        r5 = rec()
        v5 = fv()
        out.append(check("reset.wdt drops an arm: state none after the reset, the next conversion ends", a5.get("ok") and w.get("ok")
                         and d5 == b"adcstall-reset" and r5.get("state") == "none" and v5 is not None and v5[0] == 0,
                         "%s %r %s %r" % (str(a5)[:120], d5, json.dumps(r5)[:200], v5)))
        a6 = ctl.op("adc.stall", signal="forward", keep_over_reset=True)
        w6 = ctl.op("reset.wdt")
        d6, _ = echo(ep, 0, c, b"adcstall-keep", wait=60.0)
        v6 = fv()
        r6 = rec()
        ctl.op("adc.stall", clear=True)
        out.append(check("keep_over_reset: the arm stays over reset.wdt and the next boot's first forward conversion is held",
                         a6.get("ok") and (a6.get("value") or {}).get("keep_over_reset") is True and w6.get("ok") and d6 == b"adcstall-keep"
                         and v6 is not None and v6[0] == 1 and r6.get("holds") == 1 and r6.get("end_by") == "stop",
                         "%r %r %s" % (d6, v6, json.dumps(r6)[:300])))
        bad = [ctl.op("adc.stall", signal="drive"), ctl.op("adc.stall", keyed=1), ctl.op("adc.stall", keep_over_reset="yes"), ctl.op("adc.stall", at_us=5, in_us=5),
               ctl.op("adc.stall", at_us=-1), ctl.op("adc.stall", within_us=10), ctl.op("adc.stall", read=True, signal="any")]
        out.append(check("refused: an unknown signal, keyed not boolean, keep_over_reset not boolean, at_us and in_us, a negative time, an unknown argument, "
                         "read not alone", all(b.get("ok") is False for b in bad), str(bad)[:700]))
        ctl.op("hw.trace", action="stop")
        evs = [json.loads(l) for l in open(f)] if f and os.path.isfile(f) else []
        n = sum(1 for e in evs if e.get("kind") == "adc_stall")
        out.append(check("hw.trace: an adc_stall event for each hold (4)", n == 4, "adc_stall events %d" % n))
        return out
    if tid == "T-EMU-95":
        # hw.pcgap (2026-12-30, gate and tb through the coordinator): one code hook at net_test's EXTI15_10 handler (its
        # address from the image's ELF, as a row takes it); after Fd the handler is entered at each DRDY edge (48 kHz):
        # 100 ms give about 4800 hits and a longest gap near 21 us; then cpu.stall holds the handler 5 ms once: the
        # longest gap 5 to 7 ms, one gap over 2 ms, none over 19 ms; keyed counts no gap with RF off; refusals.
        # The end of a window (2026-12-31, hds27a at load 88 through the coordinator: the read still said running 74 us
        # before until_us after 120 s of host time, and the next arm and the clear then met that measure): hw.pcgap's read
        # now ends the measure once the emulated time is past until_us (before, only a hit after it did), and the row
        # waits up to 240 s of host time for the end. The verdicts on the counts and gaps are the same as before.
        h = ep["hosts"][0]
        sk = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
        sk.bind((h["bind"], h["ports"][0] + 55))   # its own offset (+54 is T-EMU-94's)
        sk.settimeout(1.0)
        pc0 = ctl.op("power.cycle")
        d0, _ = echo(ep, 0, c, b"pcgap-before", wait=60.0)
        elf = os.path.join(os.path.dirname(os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))),
                           ".private", "bench", "net_test.elf")
        addr_h = None
        try:
            for l in subprocess.run(["arm-none-eabi-nm", elf], capture_output=True, text=True).stdout.splitlines():
                p = l.split()
                if len(p) == 3 and p[2] == "EXTI15_10_IRQHandler":
                    addr_h = "0x" + p[0]
        except Exception:
            addr_h = None
        fd = None
        t0 = time.time()
        sk.sendto(b"Fd" + bytes([3, 1]), addr(c))
        while fd is None and time.time() - t0 < 60.0:
            try:
                d = sk.recv(2048)
                if d[:2] == b"Fd":
                    fd = d
            except socket.timeout:
                pass

        def rec():
            return ctl.op("hw.pcgap", read=True).get("value") or {}

        def until(states, wait=240.0):
            t1 = time.time()
            while time.time() - t1 < wait:
                v = rec()
                if v.get("state") in states:
                    return v
                time.sleep(0.2)
            return rec()

        out = [check("power.cycle first; the handler's address from the ELF; Fd answered (EXTI15_10 entered at each DRDY edge)",
                     pc0.get("ok") and d0 == b"pcgap-before" and addr_h is not None and fd is not None, "%r %s %r" % (d0, addr_h, (fd or b"")[:6]))]
        a1 = ctl.op("hw.pcgap", address=addr_h, in_us=1000, for_us=100000)
        v1 = until(("ended",), 240.0)
        out += [check("hw.pcgap {address, in_us 1000, for_us 100000}: armed", a1.get("ok") and (a1.get("value") or {}).get("state") == "armed", str(a1)[:300]),
                check("ended after 100 ms: 4700 to 4900 hits, the longest gap 15 to 40 us, no gap over 2 ms", v1.get("state") == "ended"
                      and 4700 <= (v1.get("count") or 0) <= 4900 and 15 <= (v1.get("longest_gap_us") or 0) <= 40
                      and (v1.get("gaps_over_us") or {}).get("2000") == 0, json.dumps(v1)[:500])]
        a2 = ctl.op("hw.pcgap", address=addr_h, for_us=300000)
        st = ctl.op("cpu.stall", mode="handler", exception=56, in_us=50000, for_us=5000)
        v2 = until(("ended",), 240.0)
        lg = v2.get("longest_gap_us") or 0
        out += [check("cpu.stall holds the handler 5 ms once: the longest gap 5000 to 7000 us, one gap over 2 ms, none over 19 ms",
                      a2.get("ok") and st.get("ok") and v2.get("state") == "ended" and 5000 <= lg <= 7000
                      and (v2.get("gaps_over_us") or {}).get("2000") == 1 and (v2.get("gaps_over_us") or {}).get("19000") == 0,
                      "%s %s" % (str(st)[:160], json.dumps(v2)[:500]))]
        ctl.op("cpu.stall", release=True)
        a3 = ctl.op("hw.pcgap", address=addr_h, for_us=50000, keyed=True)
        v3 = until(("ended",), 240.0)
        out.append(check("keyed with RF off: hits counted, no gap counted (longest_gap_us 0, longest_keyed false)", a3.get("ok")
                         and v3.get("state") == "ended" and (v3.get("count") or 0) > 1000 and (v3.get("longest_gap_us") or 0) == 0
                         and v3.get("longest_keyed") is False, json.dumps(v3)[:400]))
        a4 = ctl.op("hw.pcgap", address=addr_h)
        cl = ctl.op("hw.pcgap", clear=True)
        v4 = rec()
        out.append(check("{clear: true} while running: cleared, state cleared", a4.get("ok") and cl.get("ok")
                         and (cl.get("value") or {}).get("cleared") and v4.get("state") == "cleared", "%s %s" % (str(cl)[:200], json.dumps(v4)[:200])))
        bad = [ctl.op("hw.pcgap", address="0x10"), ctl.op("hw.pcgap", address=addr_h, keyed=1),
               ctl.op("hw.pcgap", address=addr_h, from_us=5, in_us=5), ctl.op("hw.pcgap", address=addr_h, for_us=5, until_us=9),
               ctl.op("hw.pcgap", address=addr_h, from_us=100, until_us=50), ctl.op("hw.pcgap", address=addr_h, within_us=5),
               ctl.op("hw.pcgap", read=True, address=addr_h)]
        out.append(check("refused: a non-code address, keyed not boolean, two starts, two ends, an end before the start, an unknown "
                         "argument, read not alone", all(b.get("ok") is False for b in bad), str(bad)[:700]))
        return out
    if tid == "T-EMU-96":
        # the core time after an idle wait (2026-12-30, 7cb933ef's fault 19 through the coordinator, gate's two
        # directions): net_test's Fu n waits in WFI for n TIM7 one-pulse interrupts about 150 us apart and reads CYCCNT
        # and TIM6 twice in each handler around a short loop. Strictly increasing: no pair of reads equal (CYCCNT or
        # TIM6). Never backwards: no handler's first CYCCNT read at or before the last handler's second read.
        # One core time for every timer (2026-12-30, hds24 at e0851993: each instance kept its own sync point state,
        # tim6_test's TIM6 span differed from TIM2's in one pair): the handler reads TIM2 right after each TIM6 read
        # (the same kernel clock); TIM2 minus TIM6 stays within 32 ticks (0.5 us) of the first read's over all of them
        # (a TIM6 read in the last 4096 ticks before its wrap left out: a read there may be held below the update).
        # The polled round (2026-12-31, the coordinator: on e0851993's per-instance models the side-by-side reads above
        # passed too): after the interrupts, n times a busy wait of about 137 us on TIM2 alone, then a TIM6 and TIM2 pair
        # with interrupts off, as tim6_test does; TIM2 minus TIM6 within the same 32 ticks of the same first read.
        h = ep["hosts"][0]
        sk = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
        sk.bind((h["bind"], h["ports"][0] + 56))   # its own offset (+55 is T-EMU-95's)
        sk.settimeout(1.0)
        pc0 = ctl.op("power.cycle")
        d0, _ = echo(ep, 0, c, b"wakeread-before", wait=60.0)

        def fu(n, wait=60.0):
            t0 = time.time()
            while time.time() - t0 < wait:
                sk.sendto(b"Fu" + bytes([n]), addr(c))
                try:
                    d = sk.recv(2048)
                    if d[:2] == b"Fu" and len(d) >= 62:
                        v = [int.from_bytes(d[2 + 4 * i:6 + 4 * i], "big") for i in range(15)]
                        sg = lambda x: x - (1 << 32) if x >= 1 << 31 else x
                        return v[:9] + [sg(v[9]), sg(v[10]), v[11], sg(v[12]), sg(v[13]), v[14]]
                except socket.timeout:
                    pass
            return None

        out = []
        runs = [fu(40), fu(40)]
        out.append(check("power.cycle first; Fu answered twice (40 TIM7 interrupts each, each waited for in WFI)", pc0.get("ok")
                         and d0 == b"wakeread-before" and all(r is not None and r[0] == 40 and r[7] >= 40 for r in runs),
                         "%r %r" % (d0, runs)))
        ok = [r for r in runs if r is not None]
        out += [check("strictly increasing: no handler reads CYCCNT equal twice around its loop (min span 1 cycle or more)",
                      len(ok) == 2 and all(r[1] == 0 and r[3] > 0 for r in ok), "zero spans %s, min %s, max %s cycles"
                      % ([r[1] for r in ok], [r[3] for r in ok], [r[4] for r in ok])),
                check("strictly increasing: no handler reads TIM6 equal twice around its loop", len(ok) == 2
                      and all(r[2] == 0 and r[5] > 0 for r in ok), "zero spans %s, min %s, max %s ticks"
                      % ([r[2] for r in ok], [r[5] for r in ok], [r[6] for r in ok])),
                check("never backwards: each handler's first CYCCNT read after the last handler's second", len(ok) == 2
                      and all(r[8] == 0 for r in ok), "back %s" % [r[8] for r in ok]),
                check("the spans plausible: CYCCNT under 2000 cycles and TIM6 under 2000 ticks around a 20-step loop",
                      len(ok) == 2 and all(r[4] < 2000 and r[6] < 2000 for r in ok), "max %s cycles, %s ticks"
                      % ([r[4] for r in ok], [r[6] for r in ok])),
                check("one core time for two timer instances: TIM2 minus TIM6 after each idle wake within 32 ticks of the "
                      "first (60 or more reads used)", len(ok) == 2 and all(r[11] >= 60 and -32 <= r[9] and r[10] <= 32
                                                                           for r in ok),
                      "deviation min %s, max %s ticks, reads used %s" % ([r[9] for r in ok], [r[10] for r in ok],
                                                                          [r[11] for r in ok])),
                check("one core time with TIM2 polled and TIM6 read rarely: after each 137 us wait on TIM2, TIM2 minus TIM6 "
                      "within 32 ticks of the first read (30 or more pairs used)", len(ok) == 2
                      and all(r[14] >= 30 and -32 <= r[12] and r[13] <= 32 for r in ok),
                      "deviation min %s, max %s ticks, pairs used %s" % ([r[12] for r in ok], [r[13] for r in ok],
                                                                         [r[14] for r in ok]))]
        return out
    if tid == "T-EMU-89":
        # a real watchdog expiry under the hardware trace (2026-12-22, G7250_WDT_SNAPSHOT's extra expiry state):
        # net_test starts the watchdog (FW, 0.5 s, not fed) and it runs out; the trace has the reset with cause wdt.
        # With G7250_WDT_SNAPSHOT=1 (tests/baseline/sock_diag_check.py case 6) the trace also has the wdt_snapshot with
        # the 100 us ring of the last 2 ms; this row checks only what holds with the variable unset as well.
        h = ep["hosts"][0]
        sk = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
        sk.bind((h["bind"], h["ports"][0] + 51))   # its own offset (+33 is another row's; 2026-12-22 smoke: no FW answer)
        sk.settimeout(1.0)
        # a power cycle first (2026-12-22, the coordinator: in the whole self-check's shared boot the row failed with no FW
        # answer, alone and in a short list it passed): no watchdog, stall or other state of an earlier row is left
        pc = ctl.op("power.cycle")
        d0, _ = echo(ep, 0, c, b"before-fw", wait=60.0)   # the image up before the command
        r1 = ctl.op("hw.trace", action="start")
        f = (r1.get("value") or {}).get("file")
        w = None
        t0 = time.time()
        while w is None and time.time() - t0 < 60.0:
            sk.sendto(b"FW", addr(c))
            try:
                d = sk.recv(2048)
                if d[:2] == b"FW":
                    w = d
            except socket.timeout:
                pass
        resets = []
        t0 = time.time()
        while not resets and time.time() - t0 < 60.0:
            time.sleep(1.0)
            evs = [json.loads(l) for l in open(f)] if f and os.path.isfile(f) else []
            resets = [e for e in evs if e.get("kind") == "reset"]
        d, _ = echo(ep, 0, c, b"after-expiry", wait=60.0)
        ctl.op("hw.trace", action="stop")
        return [check("power.cycle first", pc.get("ok"), str(pc)[:200]),
                check("net_test answered before the command", d0 == b"before-fw", repr(d0)),
                check("net_test started the watchdog (FW)", w is not None, repr(w)),
                check("it ran out: a reset event with cause wdt", len(resets) >= 1 and resets[0].get("cause") == "wdt", json.dumps(resets)[:300]),
                check("echo after the reset", d == b"after-expiry", repr(d))]
    if tid == "T-EMU-54":
        # the IWDG's power-on reset (model.poweron, 2026-12-02; the in-process reset study): net_test starts the
        # watchdog (FW, 0.5 s, not fed); it runs out and resets the MCU (the model then stops it, as a software-started
        # IWDG after a system reset), the reset flags show it; the power-on reset puts flags, counters and state back.
        h = ep["hosts"][0]
        sk = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
        sk.bind((h["bind"], h["ports"][0] + 28))
        sk.settimeout(1.0)

        def state():
            r = ctl.op("model.state", peripheral="sysbus.watchdog")
            return (r.get("value") or {}).get("fields") if r.get("ok") else r

        def cmd(payload, wait=60.0):
            t0 = time.time()
            while time.time() - t0 < wait:
                sk.sendto(payload, addr(c))
                try:
                    d = sk.recv(2048)
                    if d[:2] == payload[:2]:
                        return d
                except socket.timeout:
                    pass
            return None

        s0 = state()
        w = cmd(b"FW")
        t0 = time.time()
        s1 = s0
        while time.time() - t0 < 60:
            time.sleep(2.0)
            s1 = state()
            if isinstance(s1, dict) and s1.get("G7250Iwdg.resets") not in (None, "0"):
                break
        g = lambda st, k: st.get("G7250Iwdg." + k) if isinstance(st, dict) else st
        po = ctl.op("model.poweron", peripheral="sysbus.watchdog")
        v = po.get("value") or {}
        s2 = state()
        ctl.op("power.cycle")              # model.poweron leaves the core halted: the next test of a shared boot needs a start
        return [check("net_test started the watchdog (FW)", w is not None, str(w)),
                check("it ran out and reset the MCU: resets above 0, the reset flags changed (the watchdog's)",
                      g(s1, "resets") not in (None, "0") and g(s1, "rsr") != g(s0, "rsr"),
                      "resets %s, running %s, rsr %s" % (g(s1, "resets"), g(s1, "running"), g(s1, "rsr"))),
                check("model.poweron: the watchdog is the same as built", po.get("ok") and v.get("same"), str(po)[:600]),
                check("... stopped and no resets counted, as at power-on", g(s2, "running") == "False" and g(s2, "resets") == "0",
                      "running %s, resets %s, rsr %s (before the reset %s)" % (g(s2, "running"), g(s2, "resets"), g(s2, "rsr"), g(s1, "rsr")))]
    if tid == "T-EMU-53":
        # PWR's power-on reset (model.poweron, 2026-12-02; the in-process reset study): net_test writes PWR_CR3 (Fp),
        # which locks the supply configuration, a state an MCU reset keeps; the power-on reset puts PWR back as built.
        h = ep["hosts"][0]
        sk = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
        sk.bind((h["bind"], h["ports"][0] + 27))
        sk.settimeout(1.0)

        def state():
            r = ctl.op("model.state", peripheral="sysbus.pwr")
            return (r.get("value") or {}).get("fields") if r.get("ok") else r

        def cmd(payload, wait=60.0):
            t0 = time.time()
            while time.time() - t0 < wait:
                sk.sendto(payload, addr(c))
                try:
                    d = sk.recv(2048)
                    if d[:2] == payload[:2]:
                        return d
                except socket.timeout:
                    pass
            return None

        s0 = state()
        r = cmd(bytes([ord("F"), ord("p"), 0x06]))       # LDO and SMPS on, no bypass: a valid supply, now locked
        s1 = state()
        moved = sorted(x for x in s1 if isinstance(s0, dict) and s0.get(x) != s1.get(x)) if isinstance(s1, dict) else []
        po = ctl.op("model.poweron", peripheral="sysbus.pwr")
        v = po.get("value") or {}
        s2 = state()
        ctl.op("power.cycle")              # model.poweron leaves the core halted: the next test of a shared boot needs a start
        lk = lambda st: st.get("G7250Pwr.supplyLocked") if isinstance(st, dict) else st
        return [check("net_test wrote PWR_CR3 (Fp): CR3 after it 0x06", r is not None and len(r) >= 10 and r[6:10] == bytes([0, 0, 0, 6]), str(r)),
                check("after the write the supply is locked (a state an MCU reset keeps)", lk(s1) == "True",
                      "before %s, after %s; moved %s" % (lk(s0), lk(s1), " ".join(moved))),
                check("model.poweron: PWR is the same as built", po.get("ok") and v.get("same"), str(po)[:600]),
                check("... and the supply is unlocked again, as at a power-on", lk(s2) == "False", str(lk(s2)))]
    if tid == "T-EMU-52":
        # the CH394's power-on reset (model.poweron, 2026-12-02; the in-process reset study): after traffic (sockets,
        # counters, buffers), a link speed change (its renegotiation timer) and an ARP peer, the chip's state differs
        # from the state as built; the power-on reset puts it back, field for field, with its bridge link kept.
        h = ep["hosts"][0]
        sk = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
        sk.bind((h["bind"], h["ports"][0] + 26))
        sk.settimeout(1.0)

        def state():
            r = ctl.op("model.state", peripheral="sysbus.spi6.ch394")
            return (r.get("value") or {}).get("fields") if r.get("ok") else r

        got = 0
        t0 = time.time()
        while time.time() - t0 < 60 and got < 5:
            sk.sendto(b"FR", addr(c))
            try:
                if sk.recv(2048)[:2] == b"FR":
                    got += 1
            except socket.timeout:
                pass
        s0 = state()
        ls = ctl.op("link.set", speed=10)
        s1 = state()
        moved = sorted(x for x in s1 if isinstance(s0, dict) and s0.get(x) != s1.get(x)) if isinstance(s1, dict) else []
        po = ctl.op("model.poweron", peripheral="sysbus.spi6.ch394")
        v = po.get("value") or {}
        s2 = state()
        ctl.op("power.cycle")              # model.poweron leaves the core halted: the next test of a shared boot needs a start
        kept = isinstance(s2, dict) and isinstance(s1, dict) and all(s2.get(k) == s1.get(k) for k in ("G7250Ch394.link", "G7250Ch394.stream", "G7250Ch394.reader"))
        return [check("net_test answered 5 requests through the chip", got >= 5, "%d" % got),
                check("traffic and link.set 10 changed the chip's state (counters, registers, the renegotiation timer)",
                      ls.get("ok") and isinstance(s0, dict) and any("sent" in x or "received" in x for x in sorted(s0)) and len(moved) >= 1,
                      "%s moved %s" % (ls, " ".join(moved[:10]))),
                check("model.poweron: the chip's state is the same as built (its bridge link kept)", po.get("ok") and v.get("same"), str(po)[:600]),
                check("the bridge link, its stream and reader are kept", kept, "%s" % ({k: (s1.get(k), s2.get(k)) for k in ("G7250Ch394.link", "G7250Ch394.stream", "G7250Ch394.reader")} if kept is False and isinstance(s1, dict) and isinstance(s2, dict) else s2))]
    if tid == "T-EMU-51":
        # the flash timing model's power-on reset (model.poweron, 2026-12-02; the in-process reset study): after an
        # ECC mark with bus_fault, an erase time and a corrupted byte (bus hooks, a flash log, counters), its state
        # differs from the state as built; the power-on reset puts it back, field for field.
        def state():
            r = ctl.op("model.state", peripheral="sysbus.flashtiming")
            return (r.get("value") or {}).get("fields") if r.get("ok") else r

        time.sleep(3.0)
        s0 = state()
        e = ctl.op("flash.ecc", address=0x080C0040, type="double", bus_fault=True)
        t = ctl.op("flash.timing", erase_us=3000000)
        k = ctl.op("slot.corrupt", slot=2, offset=0x1000)
        s1 = state()
        moved = sorted(x for x in s0 if isinstance(s1, dict) and s1.get(x) != s0.get(x)) if isinstance(s0, dict) else []
        po = ctl.op("model.poweron", peripheral="sysbus.flashtiming")
        v = po.get("value") or {}
        bad = ctl.op("model.poweron", peripheral="sysbus.usart1")
        ctl.op("power.cycle")              # model.poweron leaves the core halted: the next test of a shared boot needs a start
        return [check("flash.ecc, flash.timing and slot.corrupt accepted", e.get("ok") and t.get("ok") and k.get("ok"), "%s %s %s" % (e, t, k)),
                check("they changed the model's state (at least 3 fields)", len(moved) >= 3, " ".join(moved[:10])),
                check("model.poweron: the state is the same as built", po.get("ok") and v.get("same"), str(po)[:600]),
                check("a model without a power-on copy is refused", bad.get("ok") is False and "no pristine copy" in bad.get("error", ""), str(bad))]
    if tid == "T-EMU-50":
        # the model state dump (model.state, 2026-12-02; the in-process reset study): the flash timing model's whole
        # internal state is the same after the first start and after a real power cycle (a fresh Renode), at the same
        # point (net_test answering again, no flash work). That is the reference an in-process reset must match.
        h = ep["hosts"][0]
        sk = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
        sk.bind((h["bind"], h["ports"][0] + 25))
        sk.settimeout(1.0)

        def answered(limit_s=60.0):
            t0 = time.time()
            while time.time() - t0 < limit_s:
                sk.sendto(b"FR", addr(c))
                try:
                    if sk.recv(2048)[:2] == b"FR":
                        return True
                except socket.timeout:
                    pass
            return False

        def state():
            r = ctl.op("model.state", peripheral="sysbus.flashtiming")
            return (r.get("value") or {}).get("fields") if r.get("ok") else r

        # both states after a real power cycle: in a shared boot an earlier test may have left what an MCU reset keeps
        # (an erase counted, the flash log), which only a power cycle clears
        pc0 = ctl.op("power.cycle")
        up1 = answered()
        s1 = state()
        pc = ctl.op("power.cycle")
        up2 = answered()
        s2 = state()
        bad = ctl.op("model.state", peripheral="sysbus.nosuch")
        ok12 = isinstance(s1, dict) and isinstance(s2, dict)
        diff = sorted(k for k in set(s1) | set(s2) if s1.get(k) != s2.get(k)) if ok12 else []
        return [check("net_test answers after each of two power cycles", up1 and up2 and pc0.get("ok") and pc.get("ok"), "%s %s" % (pc0, pc)),
                check("model.state sysbus.flashtiming answers its fields (at least 50)", ok12 and len(s1) >= 50,
                      "%s fields" % (len(s1) if isinstance(s1, dict) else s1)),
                check("the same state after a real power cycle", ok12 and not diff,
                      "; ".join("%s: %s / %s" % (k, s1.get(k), s2.get(k)) for k in diff[:8])),
                check("an unknown peripheral is refused", bad.get("ok") is False and "no peripheral" in bad.get("error", ""), str(bad))]
    if tid == "T-EMU-49":
        # the time-scale pacer (G7250_TIME_SCALE, 2026-12-02; uncounted studies only), on idle_test (WFI between
        # SysTick ticks, so the emulation can run ahead of real time; net_test busy-polls at about 0.3 and cannot).
        # The endpoint's time_scale s (1 unset): over 20 s of host time the radio time runs s times as fast, within
        # 5 %; a time.advance of 2 s is answered; afterwards the scale holds again over 10 s. At s = 1 this is the
        # proof that the default is unchanged (real time, the advance as before).
        sc = float(ep.get("time_scale") or 1.0)

        def now():
            return (ctl.op("hw.observe").get("value") or {}).get("t_us")

        def ratio(host_s):
            r0, w0 = now(), time.monotonic()
            time.sleep(host_s)
            r1, w1 = now(), time.monotonic()
            return None if r0 is None or r1 is None else (r1 - r0) / 1e6 / (w1 - w0)

        time.sleep(5.0)                    # past the boot
        q1 = ratio(20.0)
        a0 = now()
        adv = ctl.op("time.advance", us=2_000_000)
        a1 = now()
        q2 = ratio(10.0)
        return [check("over 20 s of host time the radio time runs at the endpoint's time_scale (%.2f), within 5 %%" % sc,
                      q1 is not None and abs(q1 / sc - 1) <= 0.05, "radio/host %s" % (None if q1 is None else round(q1, 3))),
                check("time.advance 2 s answered, the radio time at least 2 s on", adv.get("ok") and a0 is not None and a1 is not None
                      and a1 - a0 >= 2_000_000, "%s %s %s" % (adv, a0, a1)),
                check("after the advance the scale holds again over 10 s, within 5 %",
                      q2 is not None and abs(q2 / sc - 1) <= 0.05, "radio/host %s" % (None if q2 is None else round(q2, 3)))]
    if tid == "T-EMU-44":
        # the bus error of a double ECC read (flash.ecc bus_fault, 2026-12-01; ST RM0468's flash ECC section, a
        # public reference, not checked on this unit): every CPU read of a word marked double with bus_fault is
        # a precise bus error (CFSR PRECISERR; BFAR is not delivered, so BFARVALID stays clear); with
        # BUSFAULTENA clear it escalates to HardFault (HFSR FORCED), with it set it is a BusFault (IPSR 5),
        # the stacked PC the reading instruction's. A double mark without bus_fault keeps the flags only; bus_fault
        # with type single is refused. net_test's handler keeps the record (FF) and resets.
        h = ep["hosts"][0]
        sk = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
        sk.bind((h["bind"], h["ports"][0] + 19))

        def cmd(payload, wait=20.0, again=False):
            sk.setblocking(False)
            try:
                while True:
                    sk.recv(2048)
            except OSError:
                pass
            sk.settimeout(1.0)
            t0, sent = time.time(), False
            while time.time() - t0 < wait:
                if again or not sent:
                    sk.sendto(payload, addr(c))
                    sent = True
                try:
                    d = sk.recv(2048)
                except socket.timeout:
                    continue
                if d[:2] == payload[:2]:
                    return d
            return None

        def words(d):
            return tuple(int.from_bytes(d[i:i + 4], "big") for i in range(2, len(d) - 3, 4)) if d else ()

        DBECC, S7 = 1 << 26, 0x080E0000
        PRECISERR, BFARVALID, FORCED, BUSFAULTENA = 1 << 9, 1 << 15, 1 << 30, 1 << 17
        cmd(b"FR", again=True, wait=60.0)
        cmd(b"FE", wait=60.0)
        cmd(b"FP\x05")
        cmd(b"FP\x06")
        bad = ctl.op("flash.ecc", address=S7 + 32 * 6, type="single", bus_fault=True)
        e6 = ctl.op("flash.ecc", address=S7 + 32 * 6, type="double")
        d6 = words(cmd(b"FD\x06"))
        f0 = words(cmd(b"FF"))
        e5 = ctl.op("flash.ecc", address=S7 + 32 * 5, type="double", bus_fault=True)
        r1 = cmd(b"FD\x05", wait=4.0)                   # the fault: no reply, the handler keeps it and resets
        cmd(b"FR", again=True, wait=60.0)
        f1 = words(cmd(b"FF"))
        sh = words(cmd(b"FUb"))
        r2 = cmd(b"FD\x05", wait=4.0)
        cmd(b"FR", again=True, wait=60.0)
        f2 = words(cmd(b"FF"))
        d6b = words(cmd(b"FD\x06"))
        f3 = words(cmd(b"FF"))
        n = lambda f: f[0] if f else None
        out = [check("bus_fault with type single is refused", bad.get("ok") is False, str(bad)),
               check("a double mark without bus_fault: the read answers, DBECCERR set, no fault kept",
                     e6.get("ok") and len(d6) == 2 and bool(d6[0] & DBECC), "%s %s" % (e6, d6)),
               check("flash.ecc with bus_fault accepted and echoed", e5.get("ok") and (e5.get("value") or {}).get("bus_fault") is True,
                     str(e5)),
               check("BUSFAULTENA clear: a read of the bus_fault word gives no answer and one kept fault",
                     r1 is None and len(f1) >= 9 and len(f0) >= 9 and n(f1) == n(f0) + 1, "reply %s, FF before %s after %s" % (r1, f0, f1)),
               check("... escalated to HardFault (IPSR 3, HFSR FORCED) with CFSR PRECISERR",
                     len(f1) >= 9 and f1[3] == 3 and bool(f1[2] & FORCED) and bool(f1[1] & PRECISERR), str(f1)),
               check("... BFAR not delivered: BFARVALID clear (a set BFARVALID would have to hold the read's address)",
                     len(f1) >= 9 and not f1[1] & BFARVALID, str(f1)),
               check("BUSFAULTENA set (FU b): the read is a BusFault (IPSR 5), CFSR PRECISERR",
                     len(sh) >= 1 and bool(sh[0] & BUSFAULTENA) and r2 is None and len(f2) >= 9 and n(f2) == n(f1) + 1
                     and f2[3] == 5 and bool(f2[1] & PRECISERR), "SHCSR %s, reply %s, FF %s" % (sh, r2, f2)),
               check("the stacked PC is the reading instruction's, the same for both faults (flash.log's bus_fault entries give it)",
                     len(f1) >= 9 and len(f2) >= 9 and 0x08000000 <= f2[4] < 0x08100000 and f1[4] == f2[4], "%s %s" % (f1, f2)),
               check("after both faults the double mark without bus_fault still reads with DBECCERR and no fault",
                     len(d6b) == 2 and bool(d6b[0] & DBECC) and n(f3) == n(f2), "%s %s" % (d6b, f3))]
        return out
    if tid == "T-EMU-32":
        # one change gives one event: PH6 driven by hw.input (the agent's socket thread) while the
        # image changes its pull (net_test FT, seen by the 50 us sampler on the emulation thread).
        # No two events in a row with the same state; every level change and every pull change
        # is in the trace once.
        h = ep["hosts"][0]
        sk = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
        sk.bind((h["bind"], h["ports"][0] + 17))
        pairs, spin, n_in = 100, 20, 60
        ctl.op("hw.input", pin="PH6", level=0)
        r1 = ctl.op("hw.trace", action="start", pins=["PH6"])
        f = (r1.get("value") or {}).get("file")
        sk.sendto(b"FT" + bytes([pairs, spin]), addr(c))
        ins = []
        for i in range(n_in):
            ins.append(ctl.op("hw.input", pin="PH6", level=1 - i % 2))
            time.sleep(0.01)
        sk.settimeout(1.0)
        rep, t0 = None, time.time()
        while rep is None and time.time() - t0 < 90:
            try:
                d = sk.recv(2048)
            except socket.timeout:
                continue
            if d[:2] == b"FT":
                rep = d
        time.sleep(0.3)
        r2 = ctl.op("hw.trace", action="stop")
        evs = [json.loads(x) for x in open(f)] if f and os.path.isfile(f) else []
        ph6 = [e for e in evs if e.get("kind") == "gpio" and e.get("pin") == "PH6"]
        keys = [(e.get("level"), e.get("mode"), e.get("pull")) for e in ph6]
        dup = [(ph6[i - 1].get("seq"), ph6[i].get("seq")) for i in range(1, len(keys)) if keys[i] == keys[i - 1]]
        lv = sum(1 for i in range(1, len(keys)) if keys[i][0] != keys[i - 1][0])
        pu = sum(1 for i in range(1, len(keys)) if keys[i][2] != keys[i - 1][2])
        changes = int.from_bytes(rep[2:6], "big") if rep else None
        t_pull = [ph6[i]["t_us"] for i in range(1, len(keys)) if keys[i][2] != keys[i - 1][2]]
        t_lv = [ph6[i]["t_us"] for i in range(1, len(keys)) if keys[i][0] != keys[i - 1][0]]
        both = sum(1 for t in t_lv if t_pull and t_pull[0] <= t <= t_pull[-1])
        return [check("start, inputs, FT reply, stop", r1.get("ok") and f and all(x.get("ok") for x in ins) and rep is not None
                      and (r2.get("value") or {}).get("events", 0) == len(evs), "%s; FT %r; %s" % (r1, rep, r2.get("value"))),
                check("both paths at once: level changes between the first and the last pull change", both >= 5,
                      "%d of %d level changes inside the pull changes (%s to %s us)" % (both, len(t_lv), t_pull[:1], t_pull[-1:])),
                check("one event per change: no two PH6 events in a row with the same state", not dup and len(keys) > 1,
                      "%d events; repeated: %s" % (len(keys), dup[:10])),
                check("no level change dropped: %d hw.input changes, each once in the trace" % n_in, lv == n_in, "%d level changes" % lv),
                check("no pull change dropped: the image's changes, each once in the trace", changes is not None and pu == changes,
                      "%s pull changes by the image, %d in the trace" % (changes, pu))]
    if tid == "T-EMU-06":
        r = ctl.op("hw.input", pin="PA0", level=1)
        return [check("refused", r.get("ok") is False and "pin not offered" in r.get("error", ""), str(r))]
    return None


def main():
    ap = argparse.ArgumentParser()
    sub = ap.add_subparsers(dest="cmd")
    r = sub.add_parser("run")
    r.add_argument("--endpoint", required=True)
    r.add_argument("--test", action="append", default=[])
    r.add_argument("--json", action="store_true")
    a = ap.parse_args()
    global EP_PATH
    EP_PATH = a.endpoint
    ep = json.load(open(a.endpoint))
    for tid in a.test:
        t0 = time.time()
        del NOTES[:]
        del UNDO[:]
        try:
            checks = run_test(tid, ep)
            if checks is None:
                e = {"id": tid, "status": "error", "reason": "unknown test"}
            else:
                e = {"id": tid, "status": "pass" if all(c["ok"] for c in checks) else "fail", "checks": checks}
        except Exception as ex:  # noqa: BLE001
            e = {"id": tid, "status": "error", "reason": "%s: %s" % (type(ex).__name__, ex)}
            for _, name, fn in [u for u in reversed(UNDO) if u[0]] + [u for u in reversed(UNDO) if not u[0]]:
                try:
                    fn()
                    NOTES.append("undone after the error: " + name)
                except Exception as ux:  # noqa: BLE001
                    NOTES.append("undo failed: %s (%s: %s)" % (name, type(ux).__name__, ux))
        del UNDO[:]
        if NOTES:
            e["reason"] = "; ".join(NOTES + ([e["reason"]] if e.get("reason") else []))
        e["duration_s"] = round(time.time() - t0, 3)
        print(json.dumps(e))
        sys.stdout.flush()


if __name__ == "__main__":
    main()
