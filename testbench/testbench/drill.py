"""The radio drill (M4, design-note.md): a scripted sequence toward the first transmission, with a stop on every
safety check. Each step is a check; the first one that fails stops the drill, and the clean-up always runs (PTT
and CWX 0, disarm, the session stopped). Every datagram passes the radio target's TX guard (radio.py).

TX stays off until the TX values are measured (Annex P): before calibration (record `tx` bit 4 = 0) the drill
checks that the arm is refused with NOT_CALIBRATED and ends there. Calibrated, it keys only with `--allow-key`
and `--dummy-load` (the dummy load on both ports confirmed, HIS 90); without them it ends before the arm. The
keyed steps run with session limits stricter than any built-in one (LIMIT_FWD_POWER `drill_power_mw`, 5 W by
default) and without DUC I&Q (no modulation is fed: PTT keys the path with a zero signal).

  python3 -m testbench drill --endpoint ep.json [--dry-run] [--allow-key --dummy-load] [--param k=v] [-o out.json]

Exit status: 0 the drill completed or ended where it must (TX locked, keying not allowed); 1 a safety check
stopped it; 2 the preflight refused the endpoint.

MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST.
"""
from __future__ import annotations

import json
import time
from dataclasses import dataclass, field

from .p2 import Elapsed  # host and radio time windows (the host-clock audit, 2 Dec)
from . import core
from .p2 import (ARM_MAGIC, LIMIT_FWD_POWER, LIMIT_TX_TIME, PORT_DDC, TX_ARM, TX_ARM_STATE, TX_MODE_CLASS, TX_STATE,
                 Host, need_token, value, write_status)

SAFETY_STATE = 0x0210
NOT_CALIBRATED_ARM = 12  # TX_ARM_STATE [15:8] (Table B8-3)
CLASS_SSB = 1


class Stop(Exception):
    """A safety check failed: the drill stops here."""


class End(Exception):
    """The drill ends here by design (TX locked, keying not allowed): no failure."""


@dataclass
class Drill:
    ctx: core.Ctx
    allow_key: bool = False
    steps: list = field(default_factory=list)  # (name, outcome, detail)
    h: Host | None = None
    record: dict = field(default_factory=dict)
    cleaned: bool = False

    def note(self, name: str, outcome: str, detail: str = ""):
        self.steps.append((name, outcome, detail))
        print(f"{outcome:6} {name}{': ' + detail if detail else ''}", flush=True)

    def must(self, name: str, ok, detail: str = ""):
        """`detail`: what was observed (shown with ok and STOP alike)."""
        if not ok:
            self.note(name, "STOP", detail)
            raise Stop(f"{name}: {detail}")
        self.note(name, "ok", detail)

    def read(self, reg: int):
        return value(self.h.write([(reg, 0)], 0.2), reg)

    def tx_state(self):
        return self.read(TX_STATE)

    def idle(self, s: float, **hp):
        if hp:
            self.h.hp_kw = dict(getattr(self.h, "hp_kw", {}), **hp)
        e = Elapsed(s)  # host and radio time (the host-clock audit, 2 Dec)
        while e.more():
            self.h.keepalive(**self.h.hp_kw)
            self.h.recv(min(0.02, e.left()))

    # -- the steps, in order -------------------------------------------------------------------------------
    def reach(self):
        with Host(self.ctx.net) as h:
            got = h.discover()
            self.must("discovery answered", got, f"{len(got or [])} replies")

    def identify(self):
        from .mgmt import Mgmt, req_retransmit, tlv
        with Mgmt(self.ctx.net) as c:
            r = req_retransmit(c, "IDENTIFY")
        self.must("IDENTIFY answered", r and r.get("status") == 0, f"status {r.get('status') if r else None}")
        self.record["identify"] = {k: v.hex() for k, v in tlv(r["payload"]).items()}

    def capability(self):
        with Host(self.ctx.net) as h:
            pr = h.cap_request()
        rec = {a: v for a, v in (pr or [])[1:]}
        tx = rec.get(0x20)
        self.must("capability record read", tx is not None, f"record tx {tx if tx is None else hex(tx)}")
        self.record["tx"] = tx
        self.must("record tx: arm required, mode class required (bits 2, 3)", tx >> 2 & 3 == 3, f"tx {tx:#x}")

    def implemented(self):
        if not self.record["tx"] >> 1 & 1:
            self.note("record tx bit 1: TX not implemented in this firmware", "end")
            raise End("TX not implemented")

    def session(self):
        self.h = Host(self.ctx.net).__enter__()
        self.h.ask_iq = True  # quiet DUC I&Q while PTT is held (p2.QUIET_IQ), else the TX IQ underrun (B10.5) unkeys
        self.h.start(pa=True)
        self.h.hp_kw = {}
        got = self.h.recv(0.5, PORT_DDC)
        self.must("an RX session: status packets arrive", len(got) > 0, f"{len(got)} in 0.5 s")
        self.must("no fault (SAFETY_STATE 0)", self.read(SAFETY_STATE) == 0, f"{self.read(SAFETY_STATE)}")
        ts = self.tx_state()
        self.must("unkeyed (TX_STATE bit 0)", ts is not None and ts & 1 == 0, f"TX_STATE {ts}")
        self.record["limits"] = {n: self.read(r) for n, r in (("tx_time_ms", LIMIT_TX_TIME), ("fwd_power_mw", LIMIT_FWD_POWER))}

    def watchdog(self):
        core.radio_wait(self.ctx, 1.3)  # no C&C from the owner for more than 1 s: standby (B5.6, by 1100 ms)
        self.h.drain(0.05)  # what was sent before the standby
        got = self.h.recv(0.3, PORT_DDC)
        self.must("the watchdog stops the session (no status packets after 1 s without C&C)", not got,
                  f"{len(got)} status packets")
        self.h.start(pa=True)
        got = self.h.recv(0.5, PORT_DDC)
        self.must("a new session after the standby", len(got) > 0, f"{len(got)} status packets")

    def arm(self) -> int | None:
        """TX_MODE_CLASS SSB, then the arm; both answers with no WRITE_STATUS (fw point 9: an answer with one did not
        take effect), else a stop."""
        ans = self.h.write([(TX_MODE_CLASS, CLASS_SSB)])
        self.must("TX_MODE_CLASS SSB accepted (no WRITE_STATUS)", value(ans, TX_MODE_CLASS) == CLASS_SSB
                  and not write_status(ans), f"{ans}")
        tok = need_token(self.ctx, self.h)
        ans = self.h.write([(TX_ARM, tok ^ ARM_MAGIC)], 0.3)
        self.must("the arm answered with no WRITE_STATUS", not write_status(ans), f"{write_status(ans)}")
        return value(ans, TX_ARM_STATE)

    def locked(self):
        if self.record["tx"] >> 4 & 1:
            return
        st = self.arm()
        self.must("before calibration the arm is refused with NOT_CALIBRATED", st is not None and st & 0xF == 0
                  and st >> 8 & 0xFF == NOT_CALIBRATED_ARM, f"TX_ARM_STATE {st}")
        self.note("TX locked until the transmit parameters are measured (Annex P)", "end")
        raise End("TX locked")

    def gate(self):
        if not self.allow_key:
            self.note("keying not allowed: give --allow-key and --dummy-load to go on", "end")
            raise End("keying not allowed")

    def limits(self):
        p = int(self.ctx.params.get("drill_power_mw", 5000))
        ans = self.h.write([(LIMIT_FWD_POWER, p), (LIMIT_TX_TIME, 1000)])
        self.must(f"session limits in force: forward power {p} mW, TX time 1000 ms",
                  (value(ans, LIMIT_FWD_POWER), value(ans, LIMIT_TX_TIME)) == (p, 1000), f"{ans}")

    def armed(self):
        st = self.arm()
        self.must("armed (TX_ARM_STATE [3:0] = 1)", st is not None and st & 0xF == 1, f"TX_ARM_STATE {st}")
        self.idle(0.05)  # the first edge >= 10 ms after the arm confirmation (B11.6a)

    def ptt(self):
        self.idle(0.2, ptt=True)
        ts = self.tx_state()
        self.must("PTT keys (TX_STATE bit 0, source PTT)", ts is not None and (ts & 1, ts >> 8 & 0xF) == (1, 1), f"{ts}")
        self.idle(0.05, ptt=False)
        ts = self.tx_state()
        self.must("PTT 0 unkeys (reason 1)", ts is not None and (ts & 1, ts >> 16 & 0xFF) == (0, 1), f"{ts}")

    def keyed_timeout(self):
        self.idle(0.15, ptt=True)
        core.radio_wait(self.ctx, 0.7)  # no High Priority packet: KEYED_TIMEOUT (500 ms) unkeys, the arm kept
        self.h.hp_kw = dict(self.h.hp_kw, ptt=False)
        ts = self.tx_state()
        self.must("the keyed timeout unkeys (reason 2)", ts is not None and (ts & 1, ts >> 16 & 0xFF) == (0, 2), f"{ts}")

    def tx_time(self):
        self.idle(0.05)
        self.idle(1.3, ptt=True)
        ts = self.tx_state()
        self.must("the maximum TX time (1000 ms) unkeys (reason 4, limit id 7)", ts is not None
                  and (ts & 1, ts >> 16 & 0xFF, ts >> 24) == (0, 4, 7), f"{ts}")
        self.idle(0.05, ptt=False)

    def disarm(self):
        st = value(self.h.write([(TX_ARM, 0)], 0.2), TX_ARM_STATE)
        self.must("disarmed by the host (reason 1)", st is not None and (st & 0xF, st >> 16 & 0xFF) == (0, 1), f"{st}")

    STEPS = ("reach", "identify", "capability", "implemented", "session", "watchdog", "locked", "gate", "limits", "armed", "ptt",
             "keyed_timeout", "tx_time", "disarm")

    def cleanup(self):
        """Always: PTT and CWX 0, disarm, the session stopped. Nothing here is a TX request."""
        self.cleaned = True
        if self.h is None:
            return
        try:
            self.h.hp_kw = {}
            self.h.keepalive(ptt=False, cwx=0)
            self.h.write([(TX_ARM, 0)], 0.1)
            self.h.stop()
        finally:
            self.h.__exit__(None, None, None)

    def run(self) -> str:
        """'completed', 'ended' (by design) or 'stopped' (a safety check failed)."""
        try:
            for s in self.STEPS:
                getattr(self, s)()
            return "completed"
        except End:
            return "ended"
        except Stop:
            return "stopped"
        except Exception as e:  # anything unexpected is a stop too
            self.note("unexpected", "STOP", f"{type(e).__name__}: {e}")
            return "stopped"
        finally:
            self.cleanup()


def main(a) -> int:
    from pathlib import Path
    from . import radio
    endpoint = json.loads(Path(a.endpoint).read_text(encoding="utf-8"))
    policy = radio.Policy(allow_key=a.allow_key, allow_arm=True, dummy_load=a.dummy_load)
    bad = radio.preflight(endpoint, policy, a.dry_run)
    if bad:
        for b in bad:
            print(f"drill: {b}", flush=True)
        return 2
    params = dict(p.split("=", 1) for p in a.param)
    with radio.Guard(endpoint, policy) as g:
        g.begin("drill", params, [])
        d = Drill(core.Ctx(endpoint, params), allow_key=policy.allow_key and policy.dummy_load)
        outcome = d.run()
    print(f"drill {outcome}: {len(d.steps)} steps; TX guard {policy.describe()}", flush=True)
    if a.o:
        Path(a.o).write_text(json.dumps({"format": "g7250-drill", "outcome": outcome, "steps": d.steps,
                                         "record": d.record, "tx_guard": policy.describe(),
                                         "refused": g.refused, "sent_keys": g.sent_keys}, indent=1) + "\n")
    return 1 if outcome == "stopped" else 0
