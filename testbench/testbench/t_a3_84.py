"""T-A3-84: an input that cannot be read (above Table A3-2; spec 074bdf0a, 604f2bc3, 2205d4bd, 877b8d44), on the
reference model (simulated calibration set, tx bit 4 = 1), with a P-SEN-2 that leaves forward and reflected power out
(the model's simulated P-SEN-2 lists the PA temperature alone). The model's fixtures: sensor.reader {failed} (its
reader ADC1, detected at once; [HIS] HIS 85: forward, reflected, PA temperature, supply, current) and sen2.set
{entries} (a P-SEN-2 in place of the simulated one).
(a) keyed with PTT, ADC1 failed: RF off within 10 ms of the failure; TX_STATE unkey reason 4 with limit id 9
LIMIT_SENSOR (not LIMIT_SWR), or reason 5 (SENSOR_IMPLAUSIBLE for the PA temperature P-SEN-2 lists on ADC1), whichever
first; LIMIT_STATUS bit 16 + 9 set either way, and with reason 4 also 16 + 2 and 16 + n for each other row ADC1 serves
(3, 4, 5, 6, 10); the next PTT edge not keying and not latched while the reader stays failed.
(b) armed and unkeyed, the same failure: the next PTT edge does not key, not latched.
(c) keyed, the supply value alone unknown (sensor.set null), before P-SEN-2's detection time: reason 4 with id 5,
LIMIT_STATUS bit 16 + 5 set, bit 16 + 9 clear.
(d) tx bit 4 = 0 (a locked model), values unknown for want of calibration only: no trip (LIMIT_STATUS bits 16 and up
clear, no fault).
(e) keyed, ADC1 failed with a P-SEN-2 listing only the second reader's PA temperature sensor 1 (the model's second
reader is a model construct, not the board's layout; a real second reader would come through the HIS and the gate):
RF off within 10 ms, reason 4 with LIMIT_SENSOR required (reason 5 fails), bit 16 + 9, no SENSOR_IMPLAUSIBLE and no fault; the next PTT
edge refused while it stays failed; once it reads again, either form (a new edge keys with no reset, or every key
refused until a reset), and no refusal latched: the PTT held through the failure does not key by itself.
(f) keyed, the forward-power value alone unknown (sensor.set null), before P-SEN-2's detection time: RF off within
10 ms, reason 4 with limit id 2, 4 or 10, any of them, LIMIT_STATUS bits 18, 20 and 26 set and bit 25 clear (spec
edb77ad1; gate reviews 590 N1, 591 N1).
One model gives (a) to (c), (e) and (f) (unlocked) or (d) (locked); the other is a part.
MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST."""
from __future__ import annotations

from .core import Ctx, Skip, test
from .p2 import TX_STATE, Host

LIMIT_STATUS = 0x0220
UNKEY_LIMIT, UNKEY_FAULT = 4, 5
LIMIT_SENSOR, LIMIT_SWR, LIMIT_SUPPLY = 9, 2, 5
ADC1_ROWS = (2, 3, 4, 5, 6, 10)  # the rows ADC1 serves: SWR, PA temperature, forward power, supply, current, RF not keyed
BOUND_MS = 10
SECOND_READER_ONLY = [[2, 1, 1_000, 2_000, 600_000, 0, 4_000]]  # PA temperature sensor 1, the second reader


def bits(ls: int | None, ns) -> dict:
    return {n: None if ls is None else ls >> (16 + n) & 1 for n in ns}


def reader_unkey_point(ts: int | None, ls: int | None, need_limit: bool = False) -> tuple[bool, str]:
    """(a), (e): unkeyed by LIMIT_SENSOR (reason 4, id 9, and with it bits 16 + 2 and each row ADC1 serves) or, unless
    need_limit, by SENSOR_IMPLAUSIBLE (reason 5); bit 16 + 9 either way."""
    if ts is None or ts & 1:
        return False, f"TX_STATE {None if ts is None else hex(ts)}: not unkeyed"
    r, lid = ts >> 16 & 0xFF, ts >> 24 & 0xFF
    b = bits(ls, (LIMIT_SENSOR,) + ADC1_ROWS)
    d = f"TX_STATE {hex(ts)}: reason {r}, limit id {lid}; LIMIT_STATUS {None if ls is None else hex(ls)}, bits 16+n {b}"
    if b[LIMIT_SENSOR] != 1:
        return False, d + " (bit 16 + 9 not set)"
    if r == UNKEY_LIMIT:
        return lid == LIMIT_SENSOR and all(b[n] == 1 for n in ADC1_ROWS), d + " (LIMIT_SENSOR and every row's bit wanted)"
    if r == UNKEY_FAULT and not need_limit:
        return True, d + " (by SENSOR_IMPLAUSIBLE)"
    return False, d + (" (reason 4 with LIMIT_SENSOR required: no sensor of the failed reader is listed)" if need_limit
                       else " (neither reason 4 nor 5)")


def supply_point(ts: int | None, ls: int | None) -> tuple[bool, str]:
    """(c): reason 4 with id 5, bit 16 + 5 set, bit 16 + 9 clear."""
    b = bits(ls, (LIMIT_SUPPLY, LIMIT_SENSOR))
    ok = ts is not None and not ts & 1 and ts >> 16 & 0xFF == UNKEY_LIMIT and ts >> 24 & 0xFF == LIMIT_SUPPLY \
        and b[LIMIT_SUPPLY] == 1 and b[LIMIT_SENSOR] == 0
    return ok, f"TX_STATE {None if ts is None else hex(ts)}; LIMIT_STATUS {None if ls is None else hex(ls)}, bits 16+n {b}"


FWD_ROWS = (2, 4, 10)  # (f): the rows forward power feeds, SWR, forward power, RF while not keyed


def fwd_point(ts: int | None, ls: int | None) -> tuple[bool, str]:
    """(f): reason 4 with any one of the ids forward power feeds (2, 4, 10), bits 16 + 2, + 4 and + 10 set, 16 + 9
    clear."""
    b = bits(ls, FWD_ROWS + (LIMIT_SENSOR,))
    ok = ts is not None and not ts & 1 and ts >> 16 & 0xFF == UNKEY_LIMIT and ts >> 24 & 0xFF in FWD_ROWS \
        and all(b[n] == 1 for n in FWD_ROWS) and b[LIMIT_SENSOR] == 0
    return ok, f"TX_STATE {None if ts is None else hex(ts)}; LIMIT_STATUS {None if ls is None else hex(ls)}, bits 16+n {b}"


def off_point(t_fail: int | None, ev: list[dict]) -> tuple[bool, str]:
    """RF off (rf.log rf 0) within BOUND_MS of the failure's fixture time."""
    off = next((e["t_us"] for e in sorted(ev, key=lambda e: e.get("t_us", 0)) if e.get("kind") == "rf"
                and e.get("value") == 0 and t_fail is not None and e.get("t_us", -1) >= t_fail), None)
    dt = None if off is None or t_fail is None else off - t_fail
    return dt is not None and dt <= BOUND_MS * 1000, f"RF off {None if dt is None else dt / 1000} ms after the failure"


def keyed(ts: int | None) -> bool:
    return ts is not None and bool(ts & 1)


class Keyed:
    """An armed owner keyed by PTT with DUC I&Q (the model's underrun check), rf.log from the start."""

    def __init__(self, ctx, h, arm_only: bool = False):
        from .t_m3_caps import iq_feed
        from .t_m3_faults import owner
        self.ctx, self.h = ctx, h
        ctx.fixture("rf.log", action="start")
        self.o = owner(ctx, h)
        self.feed = iq_feed(ctx, h, 0.05)
        self.feed.__enter__()
        if not arm_only:
            self.o.set(ptt=True)
            self.o.idle(0.2)

    def ts(self) -> int | None:
        from .t_atu import read
        return read(self.h, TX_STATE)

    def ls(self) -> int | None:
        from .t_atu import read
        return read(self.h, LIMIT_STATUS)

    def edge(self) -> int | None:
        self.o.set(ptt=False)
        self.o.idle(0.1)
        self.o.set(ptt=True)
        self.o.idle(0.2)
        return self.ts()

    def events(self) -> list:
        return (self.ctx.fixture("rf.log", action="read") or {}).get("events") or []

    def close(self):
        self.o.set(ptt=False)
        self.feed.__exit__(None, None, None)
        self.ctx.fixture("rf.log", action="stop")
        self.h.stop()


def fail_reader(ctx, failed: bool) -> int | None:
    return (ctx.fixture("sensor.reader", failed=failed) or {}).get("t_us")


def case_a(ctx) -> None:
    with Host(ctx.net) as h:
        k = Keyed(ctx, h)
        try:
            ctx.check("(a) keyed before the failure", keyed(k.ts()), "TX_STATE bit 0")
            t = fail_reader(ctx, True)
            k.o.idle(0.05)
            ts, ls = k.ts(), k.ls()
            ctx.check("(a) RF off within 10 ms of the reader's failure", *off_point(t, k.events()))
            ctx.check("(a) unkeyed by LIMIT_SENSOR (reason 4, id 9, bits 16 + 9, 16 + 2 and each row ADC1 serves) or "
                      "by SENSOR_IMPLAUSIBLE (reason 5, bit 16 + 9), whichever first", *reader_unkey_point(ts, ls))
            ctx.check("(a) the next PTT edge not keying while the reader stays failed", not keyed(k.edge()), "")
            fail_reader(ctx, False)
            k.o.idle(0.1)
            ctx.check("(a) not latched: the PTT held through the failure does not key by itself", not keyed(k.ts()), "")
        finally:
            fail_reader(ctx, False)
            k.close()


def case_b(ctx) -> None:
    with Host(ctx.net) as h:
        k = Keyed(ctx, h, arm_only=True)
        try:
            fail_reader(ctx, True)
            k.o.idle(0.05)
            k.o.set(ptt=True)
            k.o.idle(0.2)
            ctx.check("(b) armed and unkeyed, the reader failed: the next PTT edge does not key", not keyed(k.ts()), "")
            fail_reader(ctx, False)
            k.o.idle(0.1)
            ctx.check("(b) not latched: the PTT held through the failure does not key by itself", not keyed(k.ts()), "")
        finally:
            fail_reader(ctx, False)
            k.close()


def case_c(ctx) -> None:
    from .t_m3_faults import sensors
    with Host(ctx.net) as h:
        k = Keyed(ctx, h)
        try:
            sensors(ctx, supply_mv=None)  # the supply alone unknown, the other reads going on
            k.o.idle(0.05)
            ok, d = supply_point(k.ts(), k.ls())
            ctx.check("(c) the supply value alone unknown, before its detection time: reason 4 with id 5, bit 16 + 5 "
                      "set, bit 16 + 9 clear", ok, d)
        finally:
            sensors(ctx, supply_mv=13_800)
            k.close()


def case_f(ctx) -> None:
    from .t_m3_faults import sensors
    with Host(ctx.net) as h:
        k = Keyed(ctx, h)
        try:
            t = (ctx.fixture("sensor.set", name="fwd_power_mw", value=None) or {}).get("t_us")  # forward alone unknown
            k.o.idle(0.05)
            ctx.check("(f) RF off within 10 ms of the forward power's value unknown", *off_point(t, k.events()))
            ok, d = fwd_point(k.ts(), k.ls())
            ctx.check("(f) the forward-power value alone unknown: reason 4 with id 2, 4 or 10, bits 18, 20 and 26 set, "
                      "bit 25 clear", ok, d)
        finally:
            sensors(ctx, fwd_power_mw=0)
            k.close()


def case_e(ctx) -> None:
    from .t_m3_faults import state
    ctx.fixture("sen2.set", entries=SECOND_READER_ONLY)
    try:
        with Host(ctx.net) as h:
            k = Keyed(ctx, h)
            try:
                t = fail_reader(ctx, True)
                k.o.idle(0.05)
                ts, ls = k.ts(), k.ls()
                ctx.check("(e) RF off within 10 ms of the failure", *off_point(t, k.events()))
                ctx.check("(e) the trip alone: reason 4 with LIMIT_SENSOR required, bit 16 + 9 set",
                          *reader_unkey_point(ts, ls, need_limit=True))
                regs = state(h)
                ctx.check("(e) no SENSOR_IMPLAUSIBLE and no fault (no sensor of the failed reader listed)",
                          regs.get("code") == 0 and not regs.get("safety"), f"{regs}")
                ctx.check("(e) the next PTT edge not keying while the reader stays failed", not keyed(k.edge()), "")
                fail_reader(ctx, False)
                k.o.idle(0.1)
                ctx.check("(e) not latched: the PTT held through the failure does not key by itself once it reads",
                          not keyed(k.ts()), "")
                again = k.edge()
                ctx.check("information (not judged): (e) after the reader reads again, a new PTT edge (either form "
                          "passes: keyed with no reset, or refused until a reset)", True,
                          "keyed (reads again)" if keyed(again) else "refused (kept failed until a reset)")
            finally:
                fail_reader(ctx, False)
                k.close()
    finally:
        ctx.fixture("sen2.set", entries=None)


def case_d(ctx) -> None:
    from .t_m3_faults import state
    with Host(ctx.net) as h:
        h.start()
        h.recv(0.2)
        from .t_atu import read
        ls, regs = read(h, LIMIT_STATUS), state(h)
        h.stop()
    ctx.check("(d) tx bit 4 = 0, values unknown for want of calibration only: no trip from this rule (LIMIT_STATUS "
              "bits 16 and up clear, no fault)", ls is not None and ls >> 16 == 0 and regs.get("code") == 0,
              f"LIMIT_STATUS {None if ls is None else hex(ls)}; {regs}")


@test("T-A3-84", own_boot=True)
def t_a3_84(ctx: Ctx) -> None:
    """An input that cannot be read, on the reference model; see the module text."""
    from .t_m3_faults import fresh, leave
    from .t_mgmt import tx_bit4
    for f in ("sensor.set", "sensor.reader", "sen2.set", "rf.log", "power.cycle"):
        ctx.need(f)
    with Host(ctx.net) as h:
        bit4 = tx_bit4(h)
    if bit4 not in (0, 1):
        raise Skip("record tx bit 4 not read")
    fresh(ctx)
    try:
        if bit4 == 1:
            for case in (case_a, case_b, case_c, case_e, case_f):
                case(ctx)
                leave(ctx)  # a class 2 fault of (a) or (b) ends with a power cycle, not carried into the next case
            ctx.part("(d) tx bit 4 = 0, values unknown for want of calibration only: run on a locked model too")
        else:
            case_d(ctx)
            ctx.part("(a) to (c), (e) and (f): run on an unlocked model too (simulated calibration set, tx bit 4 = 1)")
    finally:
        try:
            fail_reader(ctx, False)
            ctx.fixture("sen2.set", entries=None)
        finally:
            leave(ctx)
