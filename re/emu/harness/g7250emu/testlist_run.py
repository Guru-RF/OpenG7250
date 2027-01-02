#!/usr/bin/env python3
"""Product runs against a g7250-testlist v1.2 (docs/PRODUCT-RUNNER.md).

Called by product_run.py for test lists with "format": "g7250-testlist". Per
test (or once per list with "boot": "per-list") it boots the image on the Main
platform with the generic models, the network bridge and the bench agent,
writes endpoint.json, runs the test bench as a subprocess

    python3 -m testbench run --endpoint <endpoint.json> --test <id> --json

(cwd = the test-bench directory, local.config `testbench_dir` or env
G7250_TESTBENCH), and writes a g7250-testresult v1.2 file. Run directory:
.private/product-runs/<run-id>/ with per test console, network.pcapng and
trace-<n>.jsonl. Nothing from the emulator's internals goes into the result
apart from "not modelled: <peripheral>/<register>".
"""
from __future__ import annotations
import datetime
import hashlib
import json
import re
import os
import subprocess
import sys
import threading
import time

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import benchnet  # noqa: E402

FORMAT_MINOR = 12   # v1.12 (2026-11-30): fpga.frame, fpga.rx, supply.sim, the flag fixed_ports
# in every result and run report; also in the entry of the tests that read a word with a double error
CH394_ARP_NOTE = ("not modelled: the CH394's own ARP in UDP mode (gate review 11 F3): the model's SEND delivers at once, "
                  "with no ARP request on the link, Sn_DMAC not filled, no Sn_INT TIMEOUT; SEND_MAC is sent as SEND and FARP "
                  "has no effect (CH394DS1 V1.2 table 7-9, §7.2.3, §7.2.6, §7.1.1)")
BUS_FAULT_NOTE = ("not modelled: the bus fault of a double ECC read, flash and retained RAM (flash: only the flags "
                  "DBECCERR and FLASH_ECC_FA1R are set and the data reads as stored, unless the bench marks the word with "
                  "flash.ecc bus_fault, which also gives CFSR PRECISERR and a BusFault or, with BUSFAULTENA clear, a "
                  "HardFault, without BFAR; retained RAM: an ECC error is not "
                  "modelled at all, no fault status is set and the value is returned). A pass does not show that an image "
                  "survives the fault, and a run shows nothing about the branch for an unreadable retained word")
BUS_FAULT_TESTS = {"T-A1-87", "T-A1-92"}

# Not modelled with a known, limited reach: the image's own console or the log
# shows it, and only the tests that judge that function are marked; every other
# result stays as it is, with a run-level note (the coordinator's rule).
# MACRAW socket 0 is modelled since 2026-11-26 (eth.log): no marking of the link-local tests any more.


# Datagram delivery shift (CH394 arrival pacing): reported per burst of datagrams
# to the radio (a burst ends at 100 ms without one), so a test's judged burst can be
# told apart from the rest; the status is not converted.


# The last datagram taken per trial end (2026-12-27, the coordinator: T-A3-81 (a)'s keyed timeout, whose final
# keepalives reach the image in bursts up to 40 ms after the bench's last packet): for these tests the result's
# emulator block gets hp_last_taken, one entry per trial end on the port; a note, never a status (tb judges).
HP_LAST_TAKEN = {"T-A3-81": 1027}
HP_END_QUIET_US = 90000      # a trial end: a datagram taken, then this long without another on the port
HP_FINAL_US = 40000          # the final stretch before it whose first datagram and refusals are named
HP_LAST_CAP = 1000


def hp_last_taken(tdir, port):
    """Per trial end in net-log.jsonl (a datagram taken on port, then HP_END_QUIET_US without one, same boot):
    {boot, last_taken_us, read_us (the image's first read on that port after it, or null), first_us (the first taken
    datagram of the HP_FINAL_US before it), lag_ms (last_taken - first), refused (in that stretch), host_delay_max_ms};
    and the gap entries' times, so a reader sees which trial ends the ring may hide. ({ends: [...], gaps: [...]})"""
    path = os.path.join(tdir, "net-log.jsonl")
    if not os.path.isfile(path):
        return None
    ev, gaps = [], []
    for ln in open(path):
        try:
            e = json.loads(ln)
        except ValueError:
            continue
        if e.get("dir") == "gap":
            gaps.append({"t_us": e.get("t_us"), "dropped": e.get("dropped")})
        elif e.get("radio_port") == port and e.get("dir") in ("to_radio", "dropped", "recv"):
            ev.append(e)
    taken = [e for e in ev if e["dir"] == "to_radio"]
    ends = []
    for i, a in enumerate(taken):
        nxt = taken[i + 1] if i + 1 < len(taken) else None
        if nxt is not None and nxt.get("boot") == a.get("boot") and nxt["t_us"] - a["t_us"] < HP_END_QUIET_US:
            continue
        t = a["t_us"]
        stretch = [e for e in ev if e.get("boot") == a.get("boot") and t - HP_FINAL_US <= e["t_us"] <= t and e["dir"] != "recv"]
        firsts = [e["t_us"] for e in stretch if e["dir"] == "to_radio"]
        rd = [e["t_us"] for e in ev if e["dir"] == "recv" and e.get("boot") == a.get("boot") and e["t_us"] >= t][:1]
        ends.append({"boot": a.get("boot"), "last_taken_us": t, "read_us": rd[0] if rd else None,
                     "first_us": min(firsts) if firsts else t, "lag_ms": round((t - (min(firsts) if firsts else t)) / 1000.0, 3),
                     "refused": sum(1 for e in stretch if e["dir"] == "dropped"),
                     "host_delay_max_ms": round(max([e.get("host_delay_us", 0) or 0 for e in stretch] or [0]) / 1000.0, 1)})
        if len(ends) >= HP_LAST_CAP:
            break
    return {"port": port, "ends": ends, "gaps": gaps}


def shift_bursts(tdir):
    path = os.path.join(tdir, "net-log.jsonl")
    if not os.path.isfile(path):
        return []
    ents = []
    for ln in open(path):
        try:
            e = json.loads(ln)
        except ValueError:
            continue
        if e.get("dir") in ("to_radio", "dropped"):
            ents.append(e)
    # grouped per boot and radio port (2026-12-26, the coordinator, T-B3-36): datagrams to other ports within 100 ms,
    # such as management requests through the host bridge, no longer join a burst placed by net.inject
    bursts, cur_of = [], {}
    for e in ents:
        key = (e.get("boot"), e.get("radio_port"))
        cur = cur_of.get(key)
        if cur is None or e["t_us"] - cur["last"] > 100000:
            cur = {"boot": e.get("boot"), "radio_port": e.get("radio_port"), "first_t_us": e["t_us"], "last": e["t_us"],
                   "count": 0, "dropped": 0, "max_shift_us": 0}
            cur_of[key] = cur
            bursts.append(cur)
        cur["last"] = e["t_us"]
        cur["count"] += 1
        cur["dropped"] += e["dir"] == "dropped"
        cur["max_shift_us"] = max(cur["max_shift_us"], abs(int(e.get("shift_us", 0))))
    for b in bursts:
        b["last_t_us"] = b.pop("last")
    bursts.sort(key=lambda b: (b["first_t_us"], b["radio_port"] or 0))
    return bursts


# The bench names the bursts a check judges: "[burst NAME, host wall T0-T1]" (epoch s).
# A test whose judged burst had a datagram shifted by more than its limit is "not
# evidence" (status error), not pass or fail.
SHIFT_LIMIT_US = {"T-B5-20": 200}
# tests whose bench names no burst in its checks but judges timing on the datagrams' radio times: any burst of the test
# (3 datagrams or more) shifted past the limit makes a pass or fail "not evidence" (an error). T-B3-36 (2026-12-10, the
# coordinator): its 20 Set IPs within 1 s and its 60 s store-write gap (a 0.4 ms margin was seen) are judged on radio
# times, and under the soft part's load the burst's delivery shifted by 27 to 30 ms
SHIFT_LIMIT_ALL_US = {"T-B3-36": 1000}
# the radio ports whose bursts the rule looks at (2026-12-26, the coordinator): T-B3-36 judges its Set IP burst (port
# 1024, placed by net.inject since tb moved it there) and the store writes it causes, not the management requests the
# bench sends through the host bridge (port 7251), whose live delivery may shift by tens of ms without touching a verdict
SHIFT_LIMIT_ALL_PORTS = {"T-B3-36": {1024}}
_BURST = re.compile(r"\[burst ([^,\]]+), host wall ([0-9.]+)-([0-9.]+)\]")


def judged_bursts(entry, tdir):
    """{name: (count, dropped, max_shift_us)} for the bursts named in the checks."""
    names = {}
    for c in entry.get("checks", []):
        for m in _BURST.finditer("%s %s" % (c.get("name", ""), c.get("detail", ""))):
            names[m.group(1)] = (float(m.group(2)), float(m.group(3)))
    if not names:
        return {}
    path = os.path.join(tdir, "net-log.jsonl")
    ents = []
    if os.path.isfile(path):
        for ln in open(path):
            try:
                e = json.loads(ln)
            except ValueError:
                continue
            if e.get("dir") in ("to_radio", "dropped") and "t_wall" in e:
                ents.append(e)
    out = {}
    for n, (t0, t1) in names.items():
        sel = [e for e in ents if t0 - 0.002 <= e["t_wall"] <= t1 + 0.002]
        out[n] = {"host_wall": [t0, t1], "count": len(sel), "dropped": sum(e["dir"] == "dropped" for e in sel),
                  "max_shift_us": max([abs(int(e.get("shift_us", 0))) for e in sel] or [0])}
    return out


def emu_build_reason(spec, e):
    """An emulator test build's evidence run (the list's emu_build, lane/mklist.py --emu-build): a row whose reason names a
    package parameter the folder lacks (tb: "needs params.package_...", "needs a real package (params.package_...)")
    gets the run's note in front ("no packages: emulator test build (Annex P)"). Changes e in place."""
    eb = spec.get("emu_build") if isinstance(spec, dict) else None
    if not eb or "params.package" not in (e.get("reason") or ""):
        return
    if not e["reason"].startswith(eb["note"]):
        e["reason"] = "%s; %s" % (eb["note"], e["reason"])


def agent_timeout_block(e, fx, ask_s):
    """The agent request timeout a row ran with (2026-12-27, tb's T-A3-13): named in the result's emulator block when
    the job set G7250_AGENT_ASK_S or a call sent agent_timeout_s: {job_s (the env's value, or null), default_s,
    calls: [{op, s}] (each call that set its own, in order)}; nothing when neither."""
    env = os.environ.get("G7250_AGENT_ASK_S", "").strip()
    calls = [{"op": x.get("of"), "s": x["agent_timeout_s"]} for x in fx if x.get("op") == "call" and "agent_timeout_s" in x]
    if env or calls:
        e.setdefault("emulator", {})["agent_timeout"] = {"job_s": ask_s if env else None,
                                                         "default_s": benchnet.AGENT_ASK_DEFAULT_S, "calls": calls}


def shift_all_verdict(tid, e, bursts):
    """SHIFT_LIMIT_ALL_US: a pass or fail of a listed test becomes an error ("not evidence") when any burst of 3
    datagrams or more was delivered shifted past the test's limit in emulated time. Changes e in place."""
    lim = SHIFT_LIMIT_ALL_US.get(tid)
    ports = SHIFT_LIMIT_ALL_PORTS.get(tid)
    if ports is not None:   # a burst without a port (an older net.log) still counts
        bursts = [b for b in bursts if b.get("radio_port") is None or b.get("radio_port") in ports]
    worst = max([b["max_shift_us"] for b in bursts if b.get("count", 0) >= 3] or [0])
    if lim is not None and worst > lim and e.get("status") in ("pass", "fail"):
        e["reason"] = ("not evidence: datagram delivery shifted by up to %d us in emulated time in a burst of the test "
                       "(> %d us); bench: %s %s" % (worst, lim, e.get("status"), e.get("reason") or ""))
        e["status"] = "error"


BOOT_WALL_TIMEOUT = 180.0     # host seconds for the emulator to connect and its machine to start
# The image's address wait (Boot.wait_ready) counts in radio time where the emulator's clock answers: it ends without
# an address only when both floors are reached, BOOT_ADDR_RADIO_S of emulated time and BOOT_ADDR_HOST_S of host
# time (an image error), or at the wall cap G7250_BOOT_WALL_CAP_S (default 1800 s host), which is a runner fault
# that names the load and the radio time reached, not an image error (the coordinator, 26 Dec: at load 90 to 110 a
# 180 s host wait gave 52 address errors in one lane while the emulator ran far below radio speed).
BOOT_ADDR_RADIO_S = 180.0
BOOT_ADDR_HOST_S = 180.0


def boot_wall_cap():
    try:
        return max(BOOT_ADDR_HOST_S, float(os.environ.get("G7250_BOOT_WALL_CAP_S", "1800")))
    except ValueError:
        return 1800.0


def _gate_say(line):
    """A row load gate line: to the descriptor G7250_ROW_LOAD_GATE_FD names (m1_smoke passes its own output), else
    stderr; never raises."""
    line = line.rstrip("\n") + "\n"
    try:
        fd = os.environ.get("G7250_ROW_LOAD_GATE_FD")
        if fd:
            os.write(int(fd), line.encode())
            return
    except (OSError, ValueError):
        pass
    try:
        sys.stderr.write(line)
        sys.stderr.flush()
    except OSError:
        pass


def row_load_gate(tid, sleep=time.sleep, loadavg=os.getloadavg, clock=time.time):
    """The row load gate (2027-01-02, the coordinator, after hds30: its runner self-check started at load 8.6 and ended
    at 65, and its host-time rows failed there; gate 612 N1: no silent or unbounded wait). With G7250_ROW_LOAD_GATE=<n>
    a row first waits, sampling every 60 s, while the 1- or 5-min load is at or above n; a line at the wait's start and
    at its end. G7250_ROW_LOAD_GATE_CAP_S (default 43200) bounds one wait: at the cap the wait stops and the reason is
    returned (the row and every later row an error with it). Without the variable, or with no load reading, no wait."""
    g = os.environ.get("G7250_ROW_LOAD_GATE")
    if not g:
        return None
    try:
        g = float(g)
        cap = float(os.environ.get("G7250_ROW_LOAD_GATE_CAP_S", "43200"))
    except ValueError:
        return "runner: row load gate: G7250_ROW_LOAD_GATE %r or its cap is no number" % g

    def la():
        try:
            return tuple(loadavg())
        except OSError:
            return None

    def fmt(x):
        return "%.2f %.2f %.2f" % x[:3]

    x = la()
    if x is None or (x[0] < g and x[1] < g):
        return None
    t0 = clock()
    _gate_say("  row gate %s: waits from %s, load %s, until the 1- and 5-min load are under %g (cap %d s)"
              % (tid, time.strftime("%H:%M:%S"), fmt(x), g, cap))
    while True:
        sleep(60)
        x = la()
        waited = clock() - t0
        if x is None or (x[0] < g and x[1] < g):
            _gate_say("  row gate %s: runs from %s after %d s, load %s"
                      % (tid, time.strftime("%H:%M:%S"), waited, fmt(x) if x else "none"))
            return None
        if waited >= cap:
            why = ("runner: row load gate cap: the 1- or 5-min load stayed at or above %g for %d s before %s "
                   "(load %s at %s); this row and the later ones not run" % (g, waited, tid, fmt(x), time.strftime("%H:%M:%S")))
            _gate_say("  row gate %s: stops at the cap, %s" % (tid, why))
            return why


def _sha256(path):
    h = hashlib.sha256()
    with open(path, "rb") as f:
        for b in iter(lambda: f.read(1 << 20), b""):
            h.update(b)
    return h.hexdigest()


def testbench_dir(repo):
    d = os.environ.get("G7250_TESTBENCH")
    if not d:
        cfg = os.path.join(repo, "local.config")
        if os.path.isfile(cfg):
            for ln in open(cfg):
                k, _, v = ln.partition("=")
                if k.strip() == "testbench_dir":
                    d = v.split("#")[0].strip()
    return d


def testbench_commit(tbdir, repo):
    """The test bench's own commit: a .tb-commit file in the bench directory
    (written when a tree is unpacked without git), else the commit of the git
    work tree the bench directory belongs to, unless that is this repository."""
    if not tbdir:
        return ""
    marker = os.path.join(tbdir, ".tb-commit")
    if os.path.isfile(marker):
        return open(marker).read().strip()[:12]
    top = subprocess.run(["git", "-C", tbdir, "rev-parse", "--show-toplevel"], capture_output=True, text=True).stdout.strip()
    mine = subprocess.run(["git", "-C", repo, "rev-parse", "--show-toplevel"], capture_output=True, text=True).stdout.strip()
    if not top or top == mine:
        return "unknown"
    return subprocess.run(["git", "-C", tbdir, "rev-parse", "--short", "HEAD"], capture_output=True, text=True).stdout.strip()


class Boot:
    """One emulator process with its bridge, agent and fixture server."""

    def __init__(self, pr, elf, out, boot="standin", pwr_cr3=None, no_address=False, flash_erase_us=0, flash_preload=(),
                 dhcp_on=False, fault_stub=False):
        self.pr, self.elf, self.out, self.boot = pr, elf, out, boot
        self.pwr_cr3, self.no_address = pwr_cr3, no_address
        self.flash_erase_us, self.flash_preload = flash_erase_us, list(flash_preload)
        os.makedirs(out, exist_ok=True)
        # A setup that fails frees what it opened at once (2026-12-14, the coordinator, after the 5a33f2a7 count: a
        # refused BUILD.txt line left the row's bridge bound, and every later row of the lane waited 900 s for its own
        # port base): the error goes on to the row, naming the cause, and the next row finds the base free
        self.proc = None
        try:
            self._setup(pr, elf, out, dhcp_on, fault_stub)
        except BaseException:
            self.abandon()
            raise

    def abandon(self):
        """Free whatever a failed setup opened: the emulator, the fixture server, the agent, the bridge."""
        for name in ("proc", "fixtures", "agent", "bridge"):
            o = getattr(self, name, None)
            if o is None:
                continue
            try:
                if name == "proc":
                    self.stop_emulator()
                else:
                    o.close()
            except Exception:  # noqa: BLE001
                if name == "proc":
                    try:
                        o.kill()
                    except Exception:  # noqa: BLE001
                        pass

    def _setup(self, pr, elf, out, dhcp_on, fault_stub):
        self.bridge = benchnet.Bridge(os.path.join(out, "network.pcapng"))
        self.agent = benchnet.Agent(out)
        self.fixtures = benchnet.FixtureServer(lambda: self.agent, self.power_cycle, lambda: self.bridge)
        self.fixtures.image_dir = os.path.dirname(os.path.abspath(elf))     # store.map (0104): the image folder
        # emulator.measurement_build (2026-12-08, tb and fw, T-A1-104, T-A1-106): the image folder's BUILD.txt carries the
        # exact line "measurement_build: true" in fw's measurement folder only; nothing else of the file is read
        self.bridge.measurement_build = benchnet.measurement_build(self.fixtures.image_dir)
        # emulator.build_prf3 (2026-12-13): the BUILD.txt line "build_prf3: <mode>" when the folder has one
        self.bridge.build_prf3 = benchnet.build_prf3(self.fixtures.image_dir)
        self.bridge.image_text = benchnet.image_text(self.fixtures.image_dir)
        self.fixtures.flash_preloaded = bool(self.flash_preload)      # flash.dump is refused then
        # the cpu.fault stub memory (0x0FFF0000) only for a test that needs cpu.fault (2026-12-01); without it cpu.fault
        # is not in the endpoint's fixtures and an arming call answers ok false
        self.fault_stub = self.fixtures.fault_stub = bool(fault_stub)
        self.bridge.now_us = self.agent.now_us
        self.proc = None
        self.dead_pids = set()
        self.deaths, self.quit_signals = [], []    # (boot, exit code) of processes that ended unasked; by a signal at quit
        self.boots = 0
        self.log = os.path.join(out, "renode.log")
        self.flash = None
        self.cycle_lock = threading.Lock()
        self.agent.on_cut = lambda: self.power_cycle(cut=True)
        if dhcp_on:
            self.bridge.dhcp.running = True     # the LAN's DHCP server answers from power-on
        self.start()

    def start(self):
        self.boots += 1
        console = os.path.join(self.out, "console.txt" if self.boots == 1 else "console-boot%d.txt" % self.boots)
        open(console, "w").close()
        resc = os.path.join(self.out, "run.resc")
        open(resc, "w").write(self.pr.build_product_resc(self.elf, self.out, console, self.log,
                                                         self.bridge.ch_port, self.agent.port, self.boot,
                                                         flash_image=self.flash,
                                                         pwr_cr3=self.pwr_cr3 if self.boots == 1 else None,
                                                         flash_erase_us=self.flash_erase_us,
                                                         flash_preload=self.flash_preload,
                                                         boot_forces=list(getattr(getattr(self, "fixtures", None), "boot_forces", [])),
                                                         boot_lines=(self.fixtures.boot_lines() if getattr(self, "fixtures", None) else []),
                                                         fault_stub=getattr(self, "fault_stub", False)))
        env = dict(os.environ)
        # CH394 socket log of this boot (OPEN/CLOSE with port and emulated time)
        env["G7250_SOCKLOG"] = os.path.join(self.out, "sockets.jsonl" if self.boots == 1 else "sockets-boot%d.jsonl" % self.boots)
        self.quitting = False
        self.proc = subprocess.Popen([self.pr.bootcore.RENODE, "--disable-xwt", "--console",
                                      "-e", "path add @%s" % self.pr.REPO, "-e", "include @%s" % resc],
                                     stdin=subprocess.PIPE, stdout=subprocess.DEVNULL,
                                     stderr=subprocess.DEVNULL, text=True, env=env)
        RENODE_PIDS.add(self.proc.pid)

    def process_died(self):
        """Record an emulator process that ended although nobody asked it to."""
        if self.proc and self.proc.poll() is not None and not getattr(self, "quitting", False) and self.proc.pid not in self.dead_pids:
            self.dead_pids.add(self.proc.pid)
            self.deaths.append((self.boots, self.proc.returncode))
        return self.deaths

    def stop_emulator(self):
        self.process_died()
        self.quitting = True
        if self.proc and self.proc.poll() is None:
            try:
                self.proc.stdin.write("quit\n")
                self.proc.stdin.flush()
                self.proc.wait(timeout=15)
            except Exception:  # noqa: BLE001
                self.proc.kill()
        if self.proc and (self.proc.poll() or 0) < 0 and not any(b == self.boots for b, _ in self.deaths):
            self.quit_signals.append((self.boots, self.proc.returncode))      # ended by a signal when told to quit
        self.agent.conn = None
        self.bridge.ch = None

    def save_ethlog(self):
        """Append the CH394's MACRAW frame log of this emulator (always on, emulated time) to eth-log.jsonl."""
        path = os.path.join(self.out, "eth-log.jsonl")
        nxt = 0
        with open(path, "a") as f:
            for _ in range(200):
                r = self.agent.ask("ethlog runner %d" % nxt, timeout=30, internal=True)
                if not r or not r.startswith("ok "):
                    break
                v = json.loads(r[3:])
                for e in v.get("entries", []):
                    if not self.agent.before_cut(e):
                        continue
                    e["boot"] = self.boots
                    f.write(json.dumps(e) + "\n")
                if v.get("next", 0) >= v.get("count", 0) or v.get("next", 0) == nxt:
                    break
                nxt = v["next"]
        return path

    def save_netlog(self):
        """Append the CH394's own datagram log of this emulator (always on: every
        datagram at the radio and every drop, emulated time) to net-log.jsonl."""
        path = os.path.join(self.out, "net-log.jsonl")
        nxt = 0
        with open(path, "a") as f:
            for _ in range(200):
                r = self.agent.ask("netlog runner %d" % nxt, timeout=30, internal=True)
                if not r or not r.startswith("ok "):
                    break
                v = json.loads(r[3:])
                for e in v.get("entries", []):
                    if not self.agent.before_cut(e):
                        continue
                    e["boot"] = self.boots
                    f.write(json.dumps(e) + "\n")
                if v.get("next", 0) >= v.get("count", 0) or v.get("next", 0) == nxt:
                    break
                nxt = v["next"]
        try:
            self.save_ethlog()
        except Exception:  # noqa: BLE001
            pass
        return path

    def power_cycle(self, cut=False, fresh=False):
        """Power off and on again. Flash keeps its contents (dumped from the
        running emulator and loaded into the new one); RAM does not. With fresh
        (vendor.install, 2026-12-06) the flash is not kept: the new emulator loads
        the image as at the run's first start (erased flash, the ELF, the preloads),
        and the ECC marks of the old flash are dropped with it."""
        with self.cycle_lock:
            return self._power_cycle(cut, fresh)

    def _power_cycle(self, cut, fresh=False):
        self.agent.cycling = True
        t_begin = time.time()
        try:
            tracing = self.agent.trace is not None and not self.agent.trace.closed
            seq = 0
            if tracing:
                seq = sum(1 for _ in open(self.agent.trace.name))
            if not cut:
                r = self.agent.ask("halt", internal=True)      # supply gone: the core stops first, the state is taken
                self.agent.cut_us = int(r.split()[1]) if r and r.startswith("ok ") else None
            if os.environ.get("G7250_TEST_CUT_DELAY_S"):       # self-checks: a runner that is slow after the cut
                time.sleep(float(os.environ["G7250_TEST_CUT_DELAY_S"]))
            self.save_netlog()
            try:
                self.fixtures.sock_pull()
                self.fixtures.eth_pull()
                self.fixtures.console_pull()
                self.fixtures.before_power_cycle(cut)
            except Exception:  # noqa: BLE001
                pass
            if fresh:
                self.flash = None                       # the image as loaded at the first start
                self.fixtures.ecc = {}
            else:
                dump = os.path.join(self.out, "flash-%d.bin" % self.boots)
                if self.agent.ask("flashdump " + dump, timeout=30, internal=True) == "ok":
                    self.flash = dump
            t_quit = time.time()
            self.stop_emulator()
            t_start = time.time()
            self.agent.conn = None          # the old emulator's link: wait for the new one
            self.agent.cut_us = None
            self.start()
            self.fixtures.sock_new_boot(self.boots)
            self.agent.wait_connected(BOOT_WALL_TIMEOUT)
            # the agent connects while the start-up script still runs, before the flash is loaded and the
            # machine started: a power cycle or cut right after this one would dump an empty flash (step
            # [15] on 2026-11-27: boot 3 had no image). Return only once emulated time runs
            t_run = time.time()
            while time.time() - t_run < BOOT_WALL_TIMEOUT:
                r = self.agent.ask("time", internal=True)
                if r and r.startswith("time ") and int(r.split()[1]) > 0:
                    break
                if self.proc.poll() is not None:
                    break
                time.sleep(0.05)
            parts = {"before_quit_s": round(t_quit - t_begin, 3), "quit_s": round(t_start - t_quit, 3),
                     "start_s": round(time.time() - t_start, 3)}
            if tracing:
                self.agent.append_event({"seq": seq, "t_us": 0, "kind": "reset", "cause": "power"})
                self.agent.ask(("trace start @%d %s" % (seq + 1, " ".join(self.fixtures.trace_pins))).strip(), internal=True)
            return parts
        finally:
            self.agent.cycling = False

    def wait_ready(self):
        if not self.agent.wait_connected(BOOT_WALL_TIMEOUT):
            return "emulator did not start"
        if self.no_address:
            time.sleep(3.0)
            if self.bridge.radio_ip is None:
                self.bridge.set_radio("0.0.0.0", "255.255.255.0")   # endpoint only; the image has no address
            return None
        t0 = time.time()
        cap = boot_wall_cap()
        r0 = radio_s = None           # emulated seconds: the first clock answer, and the time since it
        t_ask = 0.0
        while self.bridge.radio_ip is None:
            host_s = time.time() - t0
            if self.proc.poll() is not None:
                return "emulator exited during boot"
            if host_s > 2.0 and self.agent.ask("halted") == "halted 1":
                return "no image started (boot: %s)" % self.pr.BOOT_MODES[self.boot][1]
            if time.time() - t_ask >= 0.5:
                t_ask = time.time()
                us = self.agent.now_us()
                if us is not None:
                    if r0 is None:
                        r0 = us / 1e6
                    radio_s = us / 1e6 - r0
            if host_s >= BOOT_ADDR_HOST_S and (radio_s is None or radio_s >= BOOT_ADDR_RADIO_S):
                break                 # both floors reached (no clock answer: host time only, as before)
            if host_s >= cap:
                return ("runner: the address wait's wall cap of %.0f s host ran out after %.1f s of radio time (floor "
                        "%.0f s); host load %s (1, 5 min); a slow emulator, not an image result"
                        % (cap, radio_s or 0.0, BOOT_ADDR_RADIO_S, "%.1f %.1f" % os.getloadavg()[:2]))
            time.sleep(0.1)
        if self.bridge.radio_ip is None:
            return ("the image configured no IP address on the Ethernet controller within %.0f s of radio time "
                    "(%.0f s host)" % (radio_s if radio_s is not None else 0.0, time.time() - t0)
                    if radio_s is not None else
                    "the image configured no IP address on the Ethernet controller within %.0f s (host; no emulator "
                    "clock answer)" % (time.time() - t0))
        return None

    def close(self):
        self.stop_emulator()
        self.fixtures.close()
        self.agent.close()
        self.bridge.close()


RENODE_PIDS = set()          # every Renode this run started (Boot.start): its crash reports are ours
CRASH_DIR = os.path.join(os.path.expanduser("~"), "Library", "Logs", "DiagnosticReports")
CRASH_FOLDER_STATE = {}       # "read", "absent" (no report ever written for this user) or "not readable"
_IPS_PID = re.compile(r'"pid"\s*:\s*(\d+)')


def ips_pid(path):
    """The crashed process's pid from a macOS .ips report (its first "pid" field), or None."""
    try:
        with open(path, errors="replace") as f:
            m = _IPS_PID.search(f.read(1 << 20))
    except OSError:
        return None
    return int(m.group(1)) if m else None


def crash_reports(t0, t1, pids=None, others=None, folder=None):
    """macOS crash reports of this run's emulators (names only) written between two wall times. A report counts
    only when its pid is one of this run's Renode pids (2026-11-29: two lanes on one host see each other's
    reports); the time in its name is the second filter. A report in the window with another pid is "another
    process's crash" and goes to others (name and pid), never into the result; one whose pid can't be read
    counts as ours, named so."""
    pids = RENODE_PIDS if pids is None else pids
    d = folder or CRASH_DIR
    try:
        names = os.listdir(d)
    except FileNotFoundError:
        # no crash report was ever written for this user (macOS makes the folder at the first one): none,
        # named "absent" in the result (crash_report_folder), never confused with "not readable"
        CRASH_FOLDER_STATE["state"] = "absent"
        return []
    except OSError:
        CRASH_FOLDER_STATE["state"] = "not readable"
        return None
    CRASH_FOLDER_STATE.setdefault("state", "read")
    out = []
    for n in names:
        if n.startswith("renode-") and n.endswith(".ips"):
            try:                             # the time in the name (local): the file's own date can change later
                m = datetime.datetime.strptime(n[7:24], "%Y-%m-%d-%H%M%S").timestamp()
            except ValueError:
                continue
            if not t0 - 1.0 <= m <= t1 + 5.0:
                continue
            pid = ips_pid(os.path.join(d, n))
            if pid is None:
                out.append(n + " (pid not readable: counted as ours)")
            elif pid in pids:
                out.append(n)
            elif others is not None:
                others.append({"report": n, "pid": pid, "note": "another process's crash, not this run's"})
    return sorted(out)


def wall_factor():
    """G7250_WALL_FACTOR: host seconds allowed per emulated second of a test's timeout_s (default 30; at least 30)."""
    try:
        return max(30.0, float(os.environ.get("G7250_WALL_FACTOR", "") or 30.0))
    except ValueError:
        return 30.0


def run_bench(tbdir, endpoint_path, test, agent, wall_cap):
    """Run one test in the bench; returns (entries, error, emulated_s, wall_s)."""
    t_emu0 = agent.now_us()
    t0 = time.time()
    cmd = [sys.executable, "-m", "testbench", "run", "--endpoint", endpoint_path, "--test", test["id"], "--json"]
    # the test's params (e.g. package_slot_a/b) reach the bench as --param key=value
    for k, v in (test.get("params") or {}).items():
        if isinstance(v, (str, int, float)) and not isinstance(v, bool):
            cmd += ["--param", "%s=%s" % (k, v)]
    p = subprocess.Popen(cmd, cwd=tbdir, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True)
    out = []
    threading.Thread(target=lambda: out.append(p.stdout.read()), daemon=True).start()
    limit_us = int(float(test.get("timeout_s", 30)) * 1e6)
    err = None
    while p.poll() is None:
        time.sleep(0.25)
        now = agent.now_us()
        if t_emu0 is not None and now is not None and now - t_emu0 > limit_us:
            p.kill(); err = "timeout: %.1f s emulated" % (limit_us / 1e6); break
        if time.time() - t0 > wall_cap:
            p.kill(); err = "timeout: %.0f s wall" % wall_cap; break
    p.wait()
    time.sleep(0.1)
    t_emu1 = agent.now_us()
    wall = time.time() - t0
    emu = (t_emu1 - t_emu0) / 1e6 if t_emu0 is not None and t_emu1 is not None else None
    if emu is not None and emu < 0:
        emu = None      # a power cycle during the test restarted emulated time: no single duration
    entries = []
    for ln in "".join(out).splitlines():
        ln = ln.strip()
        if ln.startswith("{"):
            try:
                entries.append(json.loads(ln))
            except ValueError:
                pass
    if err is None and p.returncode != 0:
        tail = (p.stderr.read() or "").strip().splitlines()[-1:] if p.stderr else []
        err = "test bench exit %d%s" % (p.returncode, (": " + tail[0]) if tail else "")
    return entries, err, emu, wall


def need_offered():
    """What the runner's own need check counts as offered: the fixture server's list, and the flag fixed_ports
    (format v1.12) unless this runner offers no fixed ports (G7250_NO_FIXED_PORTS=1, a lane other than the
    fixed-port lane). Until 2026-12-01 the flag was only in the endpoint, so this check skipped T-B3-33 and T-B8-19
    with "fixture:fixed_ports" on the fixed-port lane too (the soft part of fw-622f00c on 1623594). Whether the
    ports were free at the boot is in hosts[0].fixed_ports; the bench skips by name when one is missing."""
    return list(benchnet.FixtureServer.OFFERED) + ([] if benchnet.NO_FIXED else ["fixed_ports"])


def run(pr, elf, tests_path, run_id, scope="v1.0", out_path=None, boot="standin", pwr_cr3=None, no_address=False,
        flash_erase_us=0, flash_preload=(), dhcp_on=False):
    spec = json.load(open(tests_path))
    try:
        ask_s = benchnet.agent_ask_s()     # G7250_AGENT_ASK_S checked before any boot: a bad value stops the run here
    except ValueError as err:
        sys.exit(str(err))
    tbdir = testbench_dir(pr.REPO)
    root = os.path.join(pr.OUT_ROOT, run_id)
    if os.path.isdir(root) and os.listdir(root):
        sys.exit("run folder already used: %s (give another --run-id)" % root)
    os.makedirs(root, exist_ok=True)
    started = datetime.datetime.now(datetime.timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")
    run_t0 = time.time()
    offered = need_offered()
    defaults = spec.get("defaults", {})
    per_list = spec.get("boot") == "per-list"
    results = []
    run_notes = {BUS_FAULT_NOTE, CH394_ARP_NOTE}
    n_slow = 0
    shared = None
    gate_stop = None          # the row load gate's reason once a wait reached its cap

    def skip(t, reason):
        results.append({"id": t["id"], "status": "skip", "reason": reason})

    for t in spec.get("tests", []):
        t = dict(defaults, **t)
        # a host or needs-radio row whose also names the emulator (2026-12-08, tb) runs here when the endpoint
        # offers all its needs (the needs check below); without it, it is skipped for its target as before
        also_emu = "emulator" in (t.get("also") or [])
        if t.get("target") == "host" and not also_emu:
            skip(t, "target:host"); continue
        if t.get("target") == "needs-radio" and not also_emu:
            skip(t, "target:needs-radio"); continue
        if t.get("scope", "v1.0") != scope:
            skip(t, "scope:%s" % t.get("scope")); continue
        missing = [n for n in t.get("needs", []) if n not in offered]
        if missing:
            skip(t, "fixture:%s" % missing[0]); continue
        if not tbdir or not os.path.isdir(tbdir):
            results.append({"id": t["id"], "status": "error", "reason": "runner: no test-bench directory (testbench_dir)"})
            continue
        if gate_stop is None:
            gate_stop = row_load_gate(t["id"])
        if gate_stop is not None:
            results.append({"id": t["id"], "status": "error", "reason": gate_stop})
            continue
        test_t0 = time.time()
        tdir = os.path.join(root, t["id"]) if not per_list else os.path.join(root, "list")
        try:
            # the stub memory for cpu.fault and (2026-12-22) cpu.stall: mapped in a boot when any of its tests needs either
            # (a per-list boot: any test of the list); each fixture is offered, and an arm carried out, only in a test
            # whose own entry needs it, also in a shared boot (2026-12-22: T-EMU-91 after T-EMU-90 in one boot had armed)
            stub_ops = ("cpu.fault", "cpu.stall")
            stub_needs = {n for n in (dict(defaults, **t).get("needs") or []) if n in stub_ops}
            stub = (any(n in stub_ops for x in spec.get("tests", []) for n in (dict(defaults, **x).get("needs") or []))
                    if per_list else bool(stub_needs))
            bt = shared if per_list and shared else Boot(pr, elf, tdir, boot, pwr_cr3, no_address, flash_erase_us, flash_preload,
                                                         dhcp_on, fault_stub=stub)
            bt.stub_needs = bt.fixtures.stub_needs = stub_needs
        except Exception as ex:  # noqa: BLE001
            results.append({"id": t["id"], "status": "error", "reason": "runner: %s" % ex})
            continue
        if per_list:
            shared = bt
        bt.fixtures.row_t0 = test_t0      # time.wait's limit uses this row's own radio-to-wall ratio only
        why = bt.wait_ready()
        if why:
            results.append({"id": t["id"], "status": "error", "reason": why})
            if not per_list:
                bt.close()
            continue
        try:
            ep = bt.bridge.endpoint(bt.fixtures.port, [f for f in offered if f not in ("cpu.fault", "cpu.stall")
                                                       or f in getattr(bt, "stub_needs", ())])
        except Exception as ex:  # noqa: BLE001
            results.append({"id": t["id"], "status": "error", "reason": "runner: %s" % ex})
            if not per_list:
                bt.close()
            continue
        extra = {"minor": FORMAT_MINOR,
                 "usart1_timed": False,            # console.log: USART1 not timed at the baud rate
                 "flash_timing": dict(bt.fixtures.FLASH_TIMING)}   # format v1.8: the erase durations in use and their source
        bt.fixtures.endpoint_extra = extra         # net.endpoint answers the whole endpoint
        ep.update(extra)
        ep_path = os.path.join(tdir, "endpoint.json")
        json.dump(ep, open(ep_path, "w"), indent=2)
        # host seconds per emulated second of the test's limit: 30 (G7250_WALL_FACTOR, 2026-12-24, the coordinator: a
        # higher value only for uncounted diagnostics at a loaded host, so a run reaches its emulated limit)
        wall_cap = wall_factor() * float(t.get("timeout_s", 30)) + 120.0
        bt.fixtures.ecc_spans = {"spans": 0, "instructions": 0, "max_instructions": 0}
        bt.deaths, n_quit = [], len(bt.quit_signals)
        entries, err, emu, wall = run_bench(tbdir, ep_path, t, bt.agent, wall_cap)
        # keep the emulator running a little after the bench ended, so a late answer to its
        # last request is still in the capture and the logs (G7250_GRACE_S, default 5 s wall)
        try:
            time.sleep(float(os.environ.get("G7250_GRACE_S", "5")))
        except ValueError:
            pass
        died = list(bt.process_died())
        try:
            bt.fixtures.ecc_span_pull()
        except Exception:  # noqa: BLE001
            pass
        nm = pr.not_modelled(bt.log) if os.path.isfile(bt.log) else []
        flash_note = None
        try:
            bt.save_netlog()
        except Exception:  # noqa: BLE001
            pass
        try:                                   # the flash layer's log of every boot (flash.log entries)
            open(os.path.join(tdir, "flash-info.txt"), "w").write(str(bt.agent.ask("ft info", timeout=10, internal=True)) + "\n")
            bt.fixtures.flash_pull()
            with open(os.path.join(tdir, "flash-log.jsonl"), "w") as f:
                for e in bt.fixtures.fl_entries:
                    f.write(json.dumps(e) + "\n")
            bt.fixtures.cut_finish()
            with open(os.path.join(tdir, "fixture-log.jsonl"), "w") as f:
                for x in bt.fixtures.fx_records:
                    f.write(json.dumps(x) + "\n")
            div = int(os.environ.get("G7250_ERASE_MIPS_DIV") or 1)
            if div > 1 and any(e.get("op") in ("erase", "bank_erase") for e in bt.fixtures.fl_entries):
                flash_note = ("not modelled: CPU speed during flash work (MIPS/%d): the image's own work during an erase "
                              "(TX path samples, watchdog feeds) ran %d times slower in emulated time; no result timed "
                              "inside an erase counts as evidence" % (div, div))
        except Exception:  # noqa: BLE001
            pass
        if os.environ.get("G7250_DUMP_FLASH_END") == "1":      # diagnostics: the flash as the test left it
            try:
                bt.agent.ask("flashdump " + os.path.join(tdir, "flash-end.bin"), timeout=60, internal=True)
            except Exception:  # noqa: BLE001
                pass
        first_check = None
        try:
            fc = bt.agent.ask("firstcheck", timeout=10, internal=True)
            if fc and fc.startswith("ok ") and fc[3:] != "{}":
                first_check = json.loads(fc[3:])
        except Exception:  # noqa: BLE001
            pass
        # the agent's pace statistics, asked before the emulator closes (the pacer; uncounted studies only)
        pace_r = bt.agent.ask("pace", timeout=10, internal=True) if benchnet.env_time_scale() > 1.0 else None
        if not per_list:
            bt.close()
        got = {e.get("id"): e for e in entries}
        e = got.get(t["id"])
        if e is None:
            e = {"id": t["id"], "status": "error", "reason": err or "test bench reported no result"}
        e.setdefault("reqs", t.get("reqs", []))
        if emu is not None:
            e["duration_s"] = round(emu, 3)
        e["wall_s"] = round(wall, 3)
        # the time-scale pacer (2026-12-02, uncounted studies only): the radio time over the bench's host time for a
        # test without a power cycle, and the agent's pace statistics of the boot the test ended in
        if benchnet.env_time_scale() > 1.0:
            em = e.setdefault("emulator", {})
            if emu is not None and wall > 0:
                em["radio_per_host"] = round(emu / wall, 3)
            if pace_r and pace_r.startswith("ok "):
                em["pace"] = dict(kv.split("=", 1) for kv in pace_r.split()[2:] if "=" in kv)
        rel = os.path.relpath(tdir, root)
        arts = {"console": os.path.join(rel, "console.txt"), "console_timed": os.path.join(rel, "console-timed.txt"),
                "network": os.path.join(rel, "network.pcapng")}
        if os.path.isfile(os.path.join(tdir, "net-log.jsonl")):
            arts["net_log"] = os.path.join(rel, "net-log.jsonl")
        if os.path.isfile(os.path.join(tdir, "eth-log.jsonl")) and os.path.getsize(os.path.join(tdir, "eth-log.jsonl")):
            arts["eth_log"] = os.path.join(rel, "eth-log.jsonl")
        if bt.agent.traces:
            arts["trace"] = [os.path.join(rel, os.path.basename(x)) for x in bt.agent.traces]
        e["artifacts"] = arts
        jb = judged_bursts(e, tdir)
        if jb:
            e.setdefault("emulator", {})["judged_bursts"] = jb
            lim = SHIFT_LIMIT_US.get(t["id"])
            worst = max(b["max_shift_us"] for b in jb.values())
            if lim is not None and worst > lim and e.get("status") in ("pass", "fail"):
                bad = [n for n, b in jb.items() if b["max_shift_us"] > lim]
                e["reason"] = ("not evidence: datagram delivery shifted by up to %d us in emulated time in the judged burst(s) %s "
                               "(> %d us); bench: %s %s" % (worst, ", ".join(bad), lim, e.get("status"), e.get("reason") or ""))
                e["status"] = "error"
        if first_check:
            e.setdefault("emulator", {})["first_tx_port_read"] = first_check
        if t["id"] in HP_LAST_TAKEN:
            hl = hp_last_taken(tdir, HP_LAST_TAKEN[t["id"]])
            if hl is not None:
                e.setdefault("emulator", {})["hp_last_taken"] = hl
        bursts = shift_bursts(tdir)
        if bursts:
            em = e.setdefault("emulator", {})
            em["max_delivery_shift_us"] = max(b["max_shift_us"] for b in bursts)
            em["bursts"] = [b for b in bursts if b["count"] >= 3 or b["max_shift_us"] or b["dropped"]]
            shift_all_verdict(t["id"], e, bursts)
        emu_build_reason(spec, e)
        waited = getattr(bt.bridge, "span_waited_s", 0) or 0
        if waited:       # the lane's port span was busy before this boot (benchnet.SPAN_WAIT_ENV): recorded, not judged
            e.setdefault("emulator", {})["span_waited_s"] = waited
        if flash_note:
            e.setdefault("emulator", {}).setdefault("not_modelled", []).append(flash_note)
            e["reason"] = flash_note + ("; bench: %s" % e["reason"] if e.get("reason") else "")
        slow = bt.fixtures.slow_since(test_t0)
        if slow:
            e.setdefault("emulator", {})["slow_fixture_calls"] = slow
            n_slow += len(slow)
            txt = "fixture call over its limit (10 s; time.advance: the advance plus 60 s, at least 120 s; time.wait: 10 s plus 1.5 times the wait divided by the row's radio-to-wall ratio): " + ", ".join("%s %.1f s%s%s%s" % (
                x["op"], x["wait_s"], " (limit %.1f s, ratio %s)" % (x["limit_s"], x["ratio"]) if "limit_s" in x else "",
                " (not answered)" if x.get("not_answered") else "",
                " (start of the emulator %.1f s, quit %.1f s)" % (x["parts"]["start_s"], x["parts"]["quit_s"]) if x.get("parts") else "") for x in slow)
            e["reason"] = txt + ("; " + e["reason"] if e.get("reason") else "")
        fx = [x for x in bt.fixtures.fx_records if x["t_wall"] >= test_t0]
        agent_timeout_block(e, fx, ask_s)
        # the bench requests of this test: those that waited for a power cycle, and the error answers by carried_out
        calls = [x for x in fx if x["op"] == "call"]
        cw = [x for x in fx if x["op"] == "cycle_wait"]
        e.setdefault("emulator", {})["fixture_requests"] = {
            "calls": len(calls), "cycle_waits": len(cw), "cycle_wait_max_s": max([x["wait_s"] for x in cw] or [0]),
            "errors_not_carried_out": sum(1 for x in calls if not x["ok"] and x.get("carried_out") is False),
            "errors_carried_out_unknown": sum(1 for x in calls if not x["ok"] and x.get("carried_out") == "unknown")}
        ecc = [x for x in fx if x["op"] == "flash.ecc" and x["answer"].get("ok")]
        if ecc:
            no = [x["answer"]["value"]["address"] for x in ecc if not x["answer"]["value"].get("in_force")]
            e.setdefault("emulator", {})["flash_ecc"] = {"calls": len(ecc), "not_in_force": no}
            if no:
                e["reason"] = "flash.ecc not in force when answered: %s%s" % (", ".join(no), "; " + e["reason"] if e.get("reason") else "")
        sup = [{"boot": b, "result": r} for t, b, r in bt.fixtures.supply_boots if t >= test_t0]
        if sup:   # supply.sim: the power-on state in force at each boot of this test
            e.setdefault("emulator", {})["supply_at_power_on"] = sup
        if bt.fixtures.freeze_us:
            e.setdefault("emulator", {})["cut_copy_host_us"] = {"cuts": len(bt.fixtures.freeze_us), "max": max(bt.fixtures.freeze_us)}
        sp = dict(bt.fixtures.ecc_spans)
        if sp["spans"]:
            e.setdefault("emulator", {})["ecc_spans_not_covered"] = sp
        if nm and e.get("status") in ("fail", "error"):
            e["status"] = "error"
            e["reason"] = "not modelled: " + ", ".join(nm)
        elif nm and e.get("status") == "pass":
            e.setdefault("reason", "emulator coverage: not modelled: " + ", ".join(nm))
        if t["id"] in BUS_FAULT_TESTS and e.get("status") in ("pass", "fail"):
            e.setdefault("emulator", {}).setdefault("not_modelled", []).append(BUS_FAULT_NOTE)
            e["reason"] = BUS_FAULT_NOTE + ("; bench: %s" % e["reason"] if e.get("reason") else "")
        other = []
        rep = crash_reports(test_t0, time.time(), others=other)
        if rep:
            e.setdefault("emulator", {})["crash_reports"] = rep
        if other:
            e.setdefault("emulator", {})["other_process_crash_reports"] = other
        if died or rep:
            e["reason"] = ("runner: the emulator process died (%s%s); no verdict on the image; bench: %s %s"
                           % (", ".join("boot %d, exit code %s" % x for x in died) or "no exit seen",
                              "; crash reports " + ", ".join(rep) if rep else "", e.get("status"), e.get("reason") or ""))
            e["status"] = "error"
        results.append(e)
    if shared:
        shared.close()

    summary = {k: 0 for k in ("pass", "fail", "skip", "blocked", "error", "not_run")}
    for r in results:
        summary[r.get("status", "error")] = summary.get(r.get("status", "error"), 0) + 1
    try:
        commit = subprocess.run(["git", "-C", pr.REPO, "rev-parse", "--short", "HEAD"],
                                capture_output=True, text=True).stdout.strip()
        tbcommit = testbench_commit(tbdir, pr.REPO)
    except Exception:  # noqa: BLE001
        commit = tbcommit = ""
    run_other_crash = []          # crash reports in the run's window from processes not ours (another lane)
    result = {
        "format": "g7250-testresult", "version": 1, "minor": FORMAT_MINOR,
        "testlist": {"sha256": _sha256(tests_path)},
        "subject": {"kind": "emulator", "elf_sha256": _sha256(elf)},
        "runner": {"name": "product_run.py", "version": "1.%d" % FORMAT_MINOR, "emulator_commit": commit},
        "testbench": {"commit": tbcommit},
        "environment": dict({"boot": pr.BOOT_MODES[boot][1],
                             "axi_sram_at_power_on": ("pseudo-random, seed 0x%X" % pr.RAM_FILL_SEED)
                             if os.environ.get("G7250_RAM_FILL", "1") != "0" else "zero",
                             "dtcm_at_power_on": ("pseudo-random, seed 0x%X" % pr.DTCM_FILL_SEED)
                             if os.environ.get("G7250_RAM_FILL", "1") != "0" else "zero"},
                            **({"pwr_cr3_at_power_on": "0x%08X locked" % pwr_cr3} if pwr_cr3 is not None else {}),
                            **({"flash_erase_us": flash_erase_us} if flash_erase_us else {}),
                            **({"dhcp_server_at_power_on": True} if dhcp_on else {}),
                            **({"flash_preload": ["0x%08X" % a for a, _ in flash_preload]} if flash_preload else {})),
        "emulator_crash_reports": crash_reports(run_t0, time.time(), others=run_other_crash),
        **({"other_process_crash_reports": run_other_crash} if run_other_crash else {}),
        "crash_report_folder": CRASH_FOLDER_STATE.get("state", "read"),
        "slow_fixture_calls": n_slow,
        "started": started,
        "finished": datetime.datetime.now(datetime.timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ"),
        "results": results, "summary": summary,
        **({"notes": sorted(run_notes)} if run_notes else {}),
        # an emulator test build's evidence run (lane/mklist.py --emu-build, Annex P): never a count; packages absent
        **({"emu_build": spec["emu_build"]} if spec.get("emu_build") else {}),
        # (2026-12-23) a part listed with lane/mklist.py --uncounted (e.g. a measurement build): never joined into a count line
        **({"uncounted": True} if spec.get("uncounted") else {}),
    }
    out_path = out_path or os.path.join(root, "result.json")
    json.dump(result, open(out_path, "w"), indent=2)
    for r in results:
        print("  %-7s %s %s" % (r.get("status", "?").upper(), r["id"], r.get("reason", "")))
    print("fixture calls over 10 s: %d" % n_slow)
    cr = result["emulator_crash_reports"]
    print("emulator crash reports in the run's window: %s" % ("not readable" if cr is None else "%d%s%s" % (
        len(cr), " " + ", ".join(cr) if cr else "",
        " (the crash report folder is absent: no report was ever written for this user)" if result.get("crash_report_folder") == "absent" else "")))
    if run_other_crash:
        print("another process's crash reports in the run's window (not this run's, not counted): %s" % ", ".join(
            "%s (pid %s)" % (x["report"], x["pid"]) for x in run_other_crash))
    print("boot: %s" % pr.BOOT_MODES[boot][1])
    print("PRODUCT RUN %s: %s -> %s" % (run_id, " ".join("%s=%d" % kv for kv in summary.items()),
                                        os.path.relpath(out_path, pr.REPO)))
    if summary["error"]:
        return 2
    return 1 if summary["fail"] else 0
