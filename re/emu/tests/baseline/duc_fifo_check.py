#!/usr/bin/env python3
"""duc.fifo (2026-12-19, the coordinator for tb's T-B10-58, spec 0145 (c)): the FPGA model's DUC FIFO and its read-only
fixture. Holds when:
- the fixture server offers duc.fifo; with a stand-in agent start (rate_ksps default 192, or given), read, log (from)
  and stop send their agent command and answer the emulator's JSON; every wrong argument answers ok false with
  nothing sent;
- in Renode (skipped without the pinned Renode), the FPGA model alone (the processor halted; the bus driven from the
  monitor as the image drives it): a TX I/Q write of 50 samples (6 bytes each) fills the FIFO to 50 while unkeyed, and
  10 ms unkeyed drain nothing; from the key, 100 us drain 19.2 samples at 192 kS/s (30 or 31 queued); 1 ms more runs it
  empty: one underflow, held at 0; 10 more samples resume it (queued 10); after the key ends, 10 ms drain nothing; the
  log holds drain_start, underflow, resume and drain_stop in that order, with level entries; a 7-byte write counts one
  sample (whole samples only); a start at rate_ksps 96 answers rate 96; stop answers running false, a read after it is
  refused.

  python3 tests/baseline/duc_fifo_check.py
"""
import json
import os
import subprocess
import sys
import tempfile

E = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
os.chdir(E)
sys.path.insert(0, os.path.join(E, "harness", "g7250emu"))
import benchnet  # noqa: E402

ok = True


def check(name, c, detail=""):
    global ok
    ok &= bool(c)
    print("%s %s%s" % ("ok  " if c else "FAIL", name, "" if c else " | %s" % (str(detail)[:500],)))


class FakeAgent:
    def __init__(self):
        self.sent, self.answer = [], "ok"

    def ask(self, cmd, timeout=None, internal=False):
        self.sent.append(cmd)
        return self.answer


check("duc.fifo offered", "duc.fifo" in set(benchnet.FixtureServer.OFFERED), sorted(benchnet.FixtureServer.OFFERED)[-8:])
fa = FakeAgent()
fs = benchnet.FixtureServer(lambda: fa, lambda *a, **k: None)
ST = '{"t_us": 5.0, "queued_samples": 0, "running": true}'
try:
    cases = [
        ({"action": "start"}, "ok " + ST, "ducfifo start 192.0"),
        ({"action": "start", "rate_ksps": 96}, "ok " + ST, "ducfifo start 96.0"),
        ({"action": "start", "rate_ksps": 192.5}, "ok " + ST, "ducfifo start 192.5"),
        ({"action": "read"}, "ok " + ST, "ducfifo read"),
        ({"action": "log"}, 'ok {"count": 0, "entries": []}', "ducfifo log 0"),
        ({"action": "log", "from": 7}, 'ok {"count": 0, "entries": []}', "ducfifo log 7"),
        ({"action": "stop"}, "ok " + ST, "ducfifo stop"),
    ]
    for args, ans, cmd in cases:
        fa.sent.clear()
        fa.answer = ans
        r = fs.handle("duc.fifo", args)
        check("duc.fifo %s: sends %r, answers the emulator's JSON" % (json.dumps(args), cmd),
              r == {"ok": True, "value": json.loads(ans[3:])} and fa.sent == [cmd], (r, fa.sent))
    fa.answer = "err not started"
    fa.sent.clear()
    r = fs.handle("duc.fifo", {"action": "read"})
    check("duc.fifo read before start: ok false, the emulator's text", r == {"ok": False, "error": "not started"}, r)
    bad = [{}, {"action": "go"}, {"action": "start", "rate_ksps": 0}, {"action": "start", "rate_ksps": -5},
           {"action": "start", "rate_ksps": 10001}, {"action": "start", "rate_ksps": True}, {"action": "start", "rate_ksps": "192"},
           {"action": "start", "from": 1}, {"action": "read", "rate_ksps": 192}, {"action": "log", "from": -1},
           {"action": "log", "from": 1.5}, {"action": "log", "from": True}, {"action": "stop", "x": 1}]
    for args in bad:
        fa.sent.clear()
        r = fs.handle("duc.fifo", args)
        check("duc.fifo %s: ok false, nothing sent" % json.dumps(args), r.get("ok") is False and not fa.sent, (r, fa.sent))
finally:
    try:
        fs.srv.close()
    except OSError:
        pass

RN = os.path.join(E, "tools", "renode-1.17.0", "Renode.app", "Contents", "MacOS", "renode")
if not os.path.isfile(RN):
    print("duc_fifo_check: the Renode part skipped (no pinned Renode at tools/renode-1.17.0)")
    print("duc_fifo_check: %s" % ("ok" if ok else "FAIL"))
    sys.exit(0 if ok else 1)


def renode(lines):
    with tempfile.TemporaryDirectory() as d:
        p = os.path.join(d, "s.resc")
        open(p, "w").write("\n".join(lines))
        try:
            out = subprocess.run([RN, "--disable-xwt", "--console", "-e", "path add @%s" % E, "-e", "include @%s" % p],
                                 stdin=subprocess.DEVNULL, capture_output=True, text=True, timeout=240).stdout
        except subprocess.TimeoutExpired:
            print("  note Renode ran past 240 s: no output (a loaded host)")
            out = ""
    ls = [x.strip() for x in out.split("\n")]
    got = {}
    for i, x in enumerate(ls):
        if x.startswith("MARK "):
            # the answer is the next line that is neither a prompt "(...)" nor a Renode log line "[hh:mm:ss] [LEVEL]"
            # (a "Machine paused." line came first on m5, 2026-12-24) nor the next mark
            nxt = []
            for y in ls[i + 1:i + 10]:
                if y.startswith("MARK"):
                    break
                if y and not y.startswith("(") and not y.startswith("["):
                    nxt.append(y)
            got[x[5:]] = nxt[0] if nxt else ""
    return got, out


F = "sysbus.gpioPortE"
O = "sysbus WriteDoubleWord 0x58021014 0x%x"      # GPIOE ODR: D0-D7, CMD = PE8, STB = PE9 (HIS 80)


def tx(nbytes):
    """A TX I/Q write (command 0x03) of nbytes data bytes, as the image drives the bus."""
    ls = [O % 0x103, O % 0x303, O % 0x103]
    for k in range(nbytes):
        b = 0x11 + (k % 64)
        ls += [O % b, O % (b | 0x200), O % b]
    return ls


def js(v):
    v = v or ""
    try:
        return json.loads(v[3:]) if v.startswith("ok ") else {"_text": v}
    except ValueError:
        return {"_text": v}


g, out = renode(['mach create "main"', "machine LoadPlatformDescription @platforms/g7250_main.repl",
                 "i @models/csharp/G7250Gpioe.cs", "sysbus Unregister sysbus.gpioPortE",
                 "machine LoadPlatformDescription @platforms/g7250_main_fpga_his.repl", "cpu IsHalted true",
                 "sysbus WriteDoubleWord 0x58021000 0x55555",
                 'echo "MARK pre"', "%s DucRead" % F,
                 'echo "MARK start"', "%s DucStart 192 false" % F]
                + tx(300) +
                ['echo "MARK fill"', "%s DucRead" % F,
                 'emulation RunFor "00:00:00.010"',
                 'echo "MARK idle"', "%s DucRead" % F,
                 "%s DucKey true" % F,
                 'emulation RunFor "00:00:00.0001"',
                 'echo "MARK k100"', "%s DucRead" % F,
                 'emulation RunFor "00:00:00.001"',
                 'echo "MARK empty"', "%s DucRead" % F]
                + tx(60) +
                ['echo "MARK resume"', "%s DucRead" % F,
                 "%s DucKey false" % F,
                 'emulation RunFor "00:00:00.010"',
                 'echo "MARK off"', "%s DucRead" % F]
                + tx(7) +
                ['echo "MARK seven"', "%s DucRead" % F,
                 'echo "MARK log"', "%s DucLogRead 0" % F,
                 'echo "MARK stop"', "%s DucStop" % F,
                 'echo "MARK after"', "%s DucRead" % F,
                 'echo "MARK r96"', "%s DucStart 96 true" % F,
                 "quit", ""])
pre, st, fill, idle, k100, emp, res, off, sev, log, stop, r96 = (
    js(g.get(k)) for k in ("pre", "start", "fill", "idle", "k100", "empty", "resume", "off", "seven", "log", "stop", "r96"))
check("FPGA DUC FIFO: a read before start is refused", "not started" in (g.get("pre") or ""), g.get("pre"))
check("FPGA DUC FIFO: start at 192 unkeyed: empty, not draining, depth stated",
      st.get("queued_samples") == 0 and st.get("draining") is False and st.get("rate_ksps") == 192 and st.get("depth_samples") == 1048576, st)
check("FPGA DUC FIFO: 300 bytes of TX I/Q fill 50 samples while unkeyed",
      fill.get("queued_samples") == 50 and fill.get("written_samples") == 50, fill)
check("FPGA DUC FIFO: 10 ms unkeyed drain nothing", idle.get("queued_samples") == 50 and idle.get("draining") is False, idle)
check("FPGA DUC FIFO: from the key, 100 us drain 19.2 samples at 192 kS/s (30 or 31 queued)",
      k100.get("draining") is True and k100.get("queued_samples") in (30, 31), k100)
check("FPGA DUC FIFO: 1 ms more runs it empty: one underflow, held at 0",
      emp.get("queued_samples") == 0 and emp.get("underflows") == 1 and emp.get("empty_hold") is True, emp)
check("FPGA DUC FIFO: 10 more samples resume it (queued 10, still one underflow)",
      res.get("queued_samples") == 10 and res.get("underflows") == 1 and res.get("empty_hold") is False, res)
check("FPGA DUC FIFO: after the key ends, 10 ms drain nothing", off.get("queued_samples") == 10 and off.get("draining") is False, off)
check("FPGA DUC FIFO: a 7-byte write counts one sample (whole samples only)", sev.get("queued_samples") == 11, sev)
ev = [e.get("event") for e in (log.get("entries") or [])]
core = [e for e in ev if e != "level"]
check("FPGA DUC FIFO: the log: start, drain_start, underflow, resume, drain_stop in order, with level entries",
      core == ["start", "drain_start", "underflow", "resume", "drain_stop"] and "level" in ev, ev)
und = [e for e in (log.get("entries") or []) if e.get("event") == "underflow"]
dst = [e for e in (log.get("entries") or []) if e.get("event") == "drain_start"]
check("FPGA DUC FIFO: the underflow is stamped when it ran dry (50 samples at 192 kS/s: 260.4 us after the key)",
      und and dst and abs((und[0]["t_us"] - dst[0]["t_us"]) - 260.4) < 1.0, (dst, und))
check("FPGA DUC FIFO: stop answers running false; a read after it is refused",
      stop.get("running") is False and "not started" in (g.get("after") or ""), (stop, g.get("after")))
check("FPGA DUC FIFO: a start at rate_ksps 96, keyed: rate 96, draining", r96.get("rate_ksps") == 96 and r96.get("draining") is True, r96)
print("duc_fifo_check: %s" % ("ok" if ok else "FAIL"))
sys.exit(0 if ok else 1)
