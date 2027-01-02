"""M3 safety tests of the RF path (A3.1b, A3.9, A3.9a) that the catalogue puts on the radio: T-A3-20, -21, -27, -28,
-46, -52. They are judged from the model-only rf.log (format section 4: relay, tr, send, rf, key events on the
radio's clock), so elsewhere they skip (fixture:rf.log) until the RF-path pins are read from hw.trace.

Times: t_settle is P-RF-2, pending; the spec names 20 ms for the reference model (T-A3-56), which the bench takes
unless the run gives params t_settle_ms. The relay states are the model's (each tx_band entry its own, P-RF-1's
placeholder): 3 is the 7 MHz entry, 5 the 14 MHz entry, 7 the 21 MHz entry.

MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST.
"""
from __future__ import annotations

from .core import Ctx, Skip, radio_wait, test
from .p2 import PORT_DUC, PORT_HP, TX_ARM, Host, duc_specific
from .t_atu import tx_state
from .t_cw import BREAK_IN, CWX, DOT
from .t_m3_atu import CLASS_CW, CLASS_SSB, Owner

S7, S14, S21 = 3, 5, 7  # the model's relay states of the 7, 14 and 21 MHz tx_band entries
ENTRY_HZ = {2: 3.6e6, 3: 7.1e6, 5: 14.2e6, 7: 21.2e6}  # the entries the rows name: the emulator learns their words (Path)
EMU_DRIVE = 255  # the drive level the emulator's keyed sessions send (capped at the key, 0085); 0 gives no RF on
LEARN_KEY_S = 0.1  # Path.learn on the emulator: a short PTT key per tx_band entry (the relays move at a key)
LEARN_S = 0.15  # after its unkey: RF gone and settled before the word in force is read
F7, F14, F14B, F21 = 7.1e6, 14.2e6, 14.3e6, 21.2e6
TOL_US = 2_000  # the model ticks every 1 ms


def t_settle_us(ctx) -> int:
    return int(ctx.params.get("t_settle_ms", 20)) * 1000


def item_3a_outcome(ctx, back: int | None, edge: int) -> str:
    """A3.9a item 3a for an edge during the return to receive that began at `back`: "keys" where a relay may be
    commanded again before it has settled (the model's default, endpoint model.relays redirect), or where the earliest
    key, the return settled, then the switch and one t_settle (back + 2 t_settle), is inside the bound of item 3
    (edge + t_rf_off + t_settle); "refused" where it falls past the bound (the request refused, not latched);
    "either" within the tolerance of the bound."""
    if (ctx.endpoint.get("model") or {}).get("relays") != "settle" or back is None:
        return "keys"
    earliest, bound = back + 2 * t_settle_us(ctx), edge + t_rf_off_us(ctx) + t_settle_us(ctx)
    if earliest <= bound - TOL_US:
        return "keys"
    return "refused" if earliest > bound + TOL_US else "either"


# On the radio target (Ctx.operator) a scope capture stands in for rf.log: per trigger (each mark() starts one, the
# Path's start is trigger 0), the events on these probe points, with the rf.log kinds and values, timed in ms from
# the trigger (the bench's next request). The probe points are named from the cleared HIS (HIS 85) only; a ctl capture
# tool can fill the same keys ("scope T<n>") from a file.
PROBES = {
    "relay": "SPI1 chain A bits 0-6 latched by PA11, the TX low-pass bank (HIS 85); value: the 1-based tx_band entry, "
             "0 none",
    "tr": "the T/R lines PF4, PF6, PC7, PH11 (HIS 85; RX levels PF4 high, the others low); value 1 TX, 0 RX",
    "send": "SPI1 chain A bit 7 latched by PA11 with OE PA10 low (HIS 85: a T/R relay or PA-enable line); value 1, 0",
    "rf": "the RF detector or sampler at the dummy load (measurement-protocols.md 0.3); value 1 RF, 0 none",
    "key": "the start of the key sequence: the T/R lines leaving their RX levels (HIS 85); value 1 key, 0 the unkey",
    "atu_recall": "the ATU latch strobes PD13, PG2, PG5 (HIS 85); value 1",
}
TRIGGER_US = 10 ** 9  # each scope trigger's events sit on a time base of their own: trigger n at n * 10^9 us
# the further rf.log kinds the other RF tests read (t_m3_caps, t_b10_more, t_cw), with probe points from HIS 85 only;
# keyed_timeout (the age of the bench's last High Priority packet) and standby (a firmware state) have none
RFLOG_KINDS = dict(PROBES,
                   reduce="the PA drive DAC word (SPI2, latched by PB12; HIS 85) lowered; value 1",
                   tune_power="the PA drive DAC word (SPI2, latched by PB12; HIS 85) set to the tune power; value 1",
                   atu_relay="the ATU latch strobes PD13, PG2, PG5 (HIS 85); value: the step")


def scope_rflog(ctx, action: str | None) -> dict:
    """rf.log on the radio target (Ctx.operator): start begins a capture window at the next scope trigger; read and
    stop give the events of that window's triggers, each trigger's capture asked once (key "scope T<n>", as Path),
    on its own time base. A trigger without a capture stops the test as a part, with no pass."""
    d = ctx.__dict__
    d.setdefault("_scope_n", 0)
    cap = d.setdefault("_scope_captured", {})
    if action == "start":
        d["_scope_n"] += 1
        d["_scope_from"] = d["_scope_n"]
        return {"t_us": d["_scope_n"] * TRIGGER_US}
    first = d.get("_scope_from", 0)
    for n in range(first, d["_scope_n"] + 1):
        if n not in cap:
            evs = ctx.capture(f"scope T{n}", f"scope capture of trigger {n} (" + (
                "from the start of the test" if n == 0 else f"the bench's request after mark {n}") + ")", RFLOG_KINDS)
            if evs is None:
                from .core import PartSkip
                ctx.no_pass = True
                raise PartSkip(f"the RF-path events from trigger {n} on: no scope capture (radio target)")
            cap[n] = [dict(kind=e["kind"], value=int(e["value"]), t_us=n * TRIGGER_US + int(round(e["t_ms"] * 1000)))
                      for e in evs]
    events = sorted((e for n in range(first, d["_scope_n"] + 1) for e in cap.get(n, [])), key=lambda e: e["t_us"])
    return {"events": events, "t_us": d["_scope_n"] * TRIGGER_US + TRIGGER_US - 1}


def emu_path(p) -> bool:
    """Path.emu for a Path or a stand-in that borrows its methods (False where it has none of its attributes)."""
    try:
        return Path.emu(p)
    except AttributeError:
        return False


class Path:
    """An owner with DDC0 and DUC0 set, and rf.log from start; on the radio target scope captures instead."""

    def __init__(self, ctx: Ctx, h: Host, ddc=F7, duc=F14, cls=CLASS_SSB, cw_opts=0, arm=True):
        self.ctx, self.h = ctx, h
        self.radio = ctx.operator
        if self.radio:
            ctx.__dict__["_scope_n"] = 0
            self.captured: dict[int, list] = {}
        else:
            ctx.need("rf.log")
            r = ctx.fixture("rf.log", action="start") or {}
            self.base = r.get("relay_word_base") if isinstance(r, dict) else None
        self.o = Owner(ctx, h)
        self.o.hp = dict(ddc0_hz=ddc, duc0_hz=duc)
        if self.emu():  # emu (73a8d45a, group B): with drive 0 no RF comes on, so no while_keyed reading applies
            self.o.hp["drive"] = EMU_DRIVE
        self.o.setup(cls, cw_opts=cw_opts, arm=arm)
        self.o.idle(0.1)
        self.words = self.learn() if self.emu() and arm else {}

    def emu(self) -> bool:
        from .core import is_model
        return not getattr(self, "radio", False) and getattr(self.ctx, "kind", None) == "emulator" \
            and not is_model(self.ctx.endpoint)

    def learn(self) -> dict:
        """On the emulator (armed): each tx_band entry's low-pass word (ENTRY_HZ), learned by a short PTT key with DUC0
        in its band, the relay_word in force after the unkey (fw-m4, 73a8d45a: the image moves no relay unkeyed until
        P-RF-1; after a key they stay in that TX state). Last a key on DDC0's band where it lies in an entry, so the
        relays start where A3.1b's unkeyed receive state would put them; DUC0 back. A band's state is then told by its
        word; bands sharing a word stay a part (P-RF-1, pending)."""
        words, duc0, ddc0 = {}, self.o.hp.get("duc0_hz"), self.o.hp.get("ddc0_hz")
        order = [e for e, f in ENTRY_HZ.items() if f != ddc0] + [e for e, f in ENTRY_HZ.items() if f == ddc0]
        for entry in order:
            self.o.set(duc0_hz=ENTRY_HZ[entry], ptt=True)
            self.o.idle(LEARN_KEY_S)
            self.o.set(ptt=False)
            self.o.idle(LEARN_S)
            rw = [e for e in self.raw_events() if e.get("kind") == "relay_word"]
            words[entry] = rw[-1]["value"] if rw else self.base
        self.o.set(duc0_hz=duc0)
        self.o.idle(LEARN_S)
        return words

    def unique_word(self, entry: int):
        """The learned word of a tx_band entry where no other learned entry shares it, else None."""
        words = getattr(self, "words", None) or {}
        w = words.get(entry)
        return w if w is not None and list(words.values()).count(w) == 1 else None

    def raw_events(self) -> list:
        return (self.ctx.fixture("rf.log", action="read") or {}).get("events") or []

    def send_events(self, after: int = 0) -> list:
        """SEND on the emulator from hw.trace (PC7, PF6, PH11 joint state: trace.send_line_changes), as rf.log kind
        send (value 1 asserted, 0 released)."""
        from .emu_sensors import trace_events
        from .trace import send_line_changes
        return [dict(kind="send", value=v, t_us=t) for t, v in send_line_changes(trace_events(self.ctx), after)]

    def events(self) -> list:
        if not getattr(self, "radio", False):
            return (self.ctx.fixture("rf.log", action="read") or {}).get("events") or []
        for n in range(self.ctx.__dict__.get("_scope_n", 0) + 1):  # each trigger's capture, asked once
            if n not in self.captured:
                evs = self.ctx.capture(f"scope T{n}", f"scope capture of trigger {n} (" + (
                    "from the start of the test" if n == 0 else f"the bench's request after mark {n}") + ")", PROBES)
                if evs is None:  # nothing after this point can be judged: the rest is a part, and no pass
                    from .core import PartSkip
                    self.ctx.no_pass = True
                    raise PartSkip(f"the RF-path order from trigger {n} on: no scope capture (radio target)")
                self.captured[n] = [dict(kind=e["kind"], value=int(e["value"]), t_us=n * TRIGGER_US +
                                         int(round(e["t_ms"] * 1000))) for e in (evs or [])]
        return sorted((e for n in sorted(self.captured) for e in self.captured[n]), key=lambda e: e["t_us"])

    def no_band(self):
        """A check that names a band's relay state cannot be judged where rf.log has no relay entries (the emulator):
        the rest of the test is a part, with no pass."""
        if not rf_offers(self.ctx, "relay"):
            from .core import PartSkip
            self.ctx.no_pass = True
            raise PartSkip(NO_BAND)

    def at(self, kind: str, v: int, after: int = 0) -> int | None:
        if emu_path(self):
            if kind == "relay":  # the entry's learned low-pass word (learn), where no other entry shares it
                w = self.unique_word(v)
                if w is None:
                    from .core import PartSkip
                    self.ctx.no_pass = True
                    raise PartSkip(f"{NO_BAND}; learned words {getattr(self, 'words', {})}: entry {v} shares its word "
                                   "or none learned")
                t = [e["t_us"] for e in self.events() if e["kind"] == "relay_word" and e["value"] == w
                     and e["t_us"] >= after]
                return t[0] if t else None
            if kind == "send":
                t = [e["t_us"] for e in self.send_events(after) if e["value"] == v]
                return t[0] if t else None
            if kind not in EMULATOR_RF_KINDS:
                from .core import PartSkip
                self.ctx.no_pass = True
                raise PartSkip(f"rf.log kind {kind}: not in the emulator's rf.log (the reference model's)")
        if kind == "relay":
            self.no_band()
        t = [e["t_us"] for e in self.events() if e["kind"] == kind and e["value"] == v and e["t_us"] >= after]
        return t[0] if t else None

    def rf_gone(self, after: int) -> tuple[int | None, str]:
        """On the emulator, RF gone after `after` without SEND (fw-m4, 28 Dec: the image's Send has no pin in this build;
        hw.trace's three lines are T and R): RF off (rf_off_of), plus t_rf_off on a guard-time build (P-RF-3 mode 1:
        RF counts as gone then, A3.9a item 1); (t_us, how)."""
        from .t_b10_more import rf_off_of
        from .t_reset_rf import guard_time_build
        off, how = rf_off_of(self.ctx, self.events(), after, self.h)
        if off is not None and guard_time_build(self.ctx):
            return off + t_rf_off_us(self.ctx), f"RF off ({how}) + t_rf_off {t_rf_off_us(self.ctx) / 1000:g} ms (guard build)"
        return off, f"RF off ({how})"

    def no_send(self, what: str) -> None:
        """On the emulator, a SEND claim not judged: the image's Send step has no pin there (fw-m4, 28 Dec)."""
        self.ctx.part(f"{what}: SEND not judged on the emulator: the image's Send step has no pin in this build (fw-m4; "
                      "hw.trace's three lines are the key sequence's T and R lines), the T and R lines judged instead")
        self.ctx.no_pass = True

    def unoffered(self, kind: str, what: str) -> None:
        """On the emulator, a check that also counts rf.log kind `kind` (not offered there) judges without it: a part
        naming it (no pass)."""
        if emu_path(self) and kind not in EMULATOR_RF_KINDS:
            self.ctx.part(f"{what}: rf.log kind {kind} is not in the emulator's rf.log, so that part of it is not judged")
            self.ctx.no_pass = True

    def state(self) -> int | None:
        if emu_path(self):  # the last relay_word mapped back to its entry, where the word is one entry's alone
            rel = [e["value"] for e in self.events() if e["kind"] == "relay_word"]
            w = rel[-1] if rel else getattr(self, "base", None)
            hit = [k for k in (getattr(self, "words", None) or {}) if self.unique_word(k) == w]
            if not hit:
                from .core import PartSkip
                self.ctx.no_pass = True
                raise PartSkip(f"{NO_BAND}; learned words {getattr(self, 'words', {})}: the word in force {w} is no one "
                               "entry's")
            return hit[0]
        self.no_band()
        rel = [e["value"] for e in self.events() if e["kind"] == "relay"]
        return rel[-1] if rel else None

    def now(self) -> int:
        if getattr(self, "radio", False):  # the end of the current trigger's window
            return self.ctx.__dict__.get("_scope_n", 0) * TRIGGER_US + TRIGGER_US - 1
        return (self.ctx.fixture("rf.log", action="read") or {}).get("t_us") or max(
            [e["t_us"] for e in self.events()], default=0)

    def stop(self):
        if not getattr(self, "radio", False):
            self.ctx.fixture("rf.log", action="stop")


def mark(ctx) -> int:
    """The model's clock now (hw.observe t_us); on the radio target the start of the next scope trigger's window."""
    if ctx.operator:
        n = ctx.__dict__["_scope_n"] = ctx.__dict__.get("_scope_n", 0) + 1
        return n * TRIGGER_US
    return int((ctx.fixture("hw.observe") or {}).get("t_us", 0))


# The kinds the emulator's rf.log offers (emu, 6c6ade2d, 7 Dec): rf is key with a non-zero PA drive word, tr is all four
# T/R lines (tr_lines mask 15) at TX or all at RX. relay_word (emu, 8 Dec): the TX low-pass bank's seven latched bits
# (chain A bits 0-6, HIS 85) as the raw word 0-127, one event per latch that changes them (several at one latch share
# its t_us, in the order rf 0, relay_word, key, tr_lines, tr, rf 1); the start answer's relay_word_base is the word in
# force (null before the first latch). It shows a band relay move, not which band: the bit of each tx_band entry is
# P-RF-1, pending, so "relay" (the entry) is not offered there. standby (emu, 8 Dec): one event at each console line
# "p2: session of <ip:port> ended (Watchdog)", t_us at the line (up to about 1 ms after the image's moment), value the us
# since the last datagram from that peer to ports 1024-1027 reached an open socket (null if none since the emulator's
# start), field peer; it is added at the line's end, so it can follow events with a later t_us. Not yet there: send,
# keyed_timeout, ptt_edge (each waits for an armed image), rx_att. The model offers all of them; the radio target's
# scope captures stand in.
EMULATOR_RF_KINDS = {"key", "tr", "tr_lines", "rf", "relay_word", "standby"}
RELAY_MOVES = ("relay", "relay_word")  # a band relay move: the model's entry, or the emulator's raw word
NO_BAND = ("the band relay state by tx_band entry: the emulator's rf.log gives the raw low-pass word (relay_word), and "
           "which bit is which band is P-RF-1, pending")


def rf_offers(ctx, kind: str) -> bool:
    """Whether this endpoint's rf.log has events of `kind`: a judgement on a kind it does not offer is a part, never a
    pass (an empty list of them would satisfy 'no SEND')."""
    return ctx.kind == "refmodel" or ctx.operator or kind in EMULATOR_RF_KINDS


def store_settle(ctx) -> dict:
    """GET_CALIBRATION read back (port 7251): P-RF-2's entry in the stored set, as the image would read it (t_settle
    u32 us, then the re-command byte, as encodings.py writes it); {'error': ...} where not read."""
    from .mgmt import Mgmt, parse_calibration
    try:
        with Mgmt(ctx.net) as c:
            r = c.req("GET_CALIBRATION")
        if not r or r.get("status") != 0:
            return {"error": f"GET_CALIBRATION answered {None if not r else r.get('status')}"}
        set_id, _, source, entries = parse_calibration(r["payload"])
        v = entries.get("P-RF-2")
        if v is None:
            return {"error": "no P-RF-2 entry in the stored set", "set_empty": set_id == bytes(32), "source": source}
        return {"raw": v.hex(), "t_settle_us": int.from_bytes(v[:4], "big") if len(v) >= 4 else None,
                "recommand": v[4] if len(v) >= 5 else None, "source": source}
    except Exception as e:  # noqa: BLE001 - information only: no judgement rests on it
        return {"error": f"{type(e).__name__}: {e}"}


def switch_record(ctx, p, t0: int, sw: int | None, key: int | None) -> None:
    """T-A3-27 on the emulator, information only (gate's hot-switch item, openg7250 2 Jan): the learned low-pass words
    by tx_band entry (Path.learn), the relay_word in force before the switch (the last relay_word event before it, else
    rf.log's relay_word_base) and the switch's own event, with their t_us, key 1's t_us, and P-RF-2 read back from the
    store (store_settle). Kept in the result's data (t_a3_27_switch) and named in a note; no check, so no verdict moves."""
    rw = sorted((e for e in p.events() if e.get("kind") == "relay_word"), key=lambda e: e["t_us"])
    before = [e for e in rw if sw is None or e["t_us"] < sw]
    at = next((e for e in rw if sw is not None and e["t_us"] == sw), None)
    rec = {"learned_words": {str(k): v for k, v in (getattr(p, "words", None) or {}).items()},
           "relay_word_base": getattr(p, "base", None),
           "before": ({"t_us": before[-1]["t_us"], "value": before[-1]["value"]} if before else
                      {"t_us": None, "value": getattr(p, "base", None), "from": "relay_word_base"}),
           "switch": None if at is None else {"t_us": at["t_us"], "value": at["value"]},
           "edge_mark_us": t0, "key1_us": key, "store_p_rf_2": store_settle(ctx)}
    ctx.data["t_a3_27_switch"] = rec
    b, a, st = rec["before"], rec["switch"], rec["store_p_rf_2"]
    ctx.notes.append(f"T-A3-27 switch (information): learned words {rec['learned_words']}; relay_word before "
                     f"{b['value']} at {b['t_us']}, at the switch {None if a is None else a['value']} at "
                     f"{None if a is None else a['t_us']}, key 1 at {key}; stored P-RF-2 "
                     + (st.get("error") if "error" in st else f"t_settle {st['t_settle_us']} us, re-command {st['recommand']}"))


@test("T-A3-27")
def t_a3_27(ctx: Ctx):
    """Split, DDC0 7.1 MHz and DUC0 14.2 MHz: unkeyed the 7 MHz state; a PTT edge switches to the 14 MHz state
    unkeyed, waits t_settle and keys; after the unkey and RF gone back to the 7 MHz state (A3.1b)."""
    from .t_b10_more import emu_limit
    emu_limit(ctx, "the RF path on emu-keys from rf.log (key, rf, tr, relay_word) and hw.trace (SEND: PC7, PF6, PH11); a band's relay state by its low-pass word learned unkeyed per tx_band entry (Path.learn), bands sharing a word a part (P-RF-1 pending); no RF measured")
    with Host(ctx.net) as h:
        p = Path(ctx, h)
        try:
            ctx.eq("unkeyed: the 7 MHz state (DDC0)", p.state(), S7)
            t0 = mark(ctx)
            p.o.set(ptt=True)
            p.o.idle(0.1)
            sw, key = p.at("relay", S14, t0), p.at("key", 1, t0)
            if ctx.check("the edge switches to the 14 MHz state, then keys", sw is not None and key is not None,
                         f"relay {sw}, key {key}"):
                ctx.check("the switch while unkeyed, the key t_settle after it",
                          sw < key and key - sw >= t_settle_us(ctx) - TOL_US, f"{(key - sw) / 1000:.1f} ms")
            if p.emu():
                switch_record(ctx, p, t0, sw, key)
            t1 = mark(ctx)
            p.o.set(ptt=False)
            p.o.idle(0.1)
            if p.emu():  # no SEND pin here: RF gone by RF off (+ t_rf_off on a guard build)
                back = p.at("relay", S7, t1)
                gone, how = p.rf_gone(t1)
                ctx.check("after the unkey and RF gone: back to the 7 MHz state", back is not None and gone is not None
                          and back >= gone, f"RF gone {gone} ({how}), relay 3 {back}")
            else:
                back, gone = p.at("relay", S7, t1), p.at("send", 0, t1)
                ctx.check("after the unkey and RF gone (SEND released): back to the 7 MHz state",
                          back is not None and gone is not None and back >= gone, f"send 0 {gone}, relay 3 {back}")
        finally:
            p.stop()
            h.stop()


@test("T-A3-28")
def t_a3_28(ctx: Ctx):
    """Unkeyed, a DUC0 change into another tx_band entry moves no relay; the switch comes at the next key (A3.1b)."""
    from .t_b10_more import emu_limit
    emu_limit(ctx, "the RF path on emu-keys from rf.log (key, rf, tr, relay_word) and hw.trace (SEND: PC7, PF6, PH11); a band's relay state by its low-pass word learned unkeyed per tx_band entry (Path.learn), bands sharing a word a part (P-RF-1 pending); no RF measured")
    with Host(ctx.net) as h:
        p = Path(ctx, h)
        try:
            t0 = mark(ctx)
            p.o.set(duc0_hz=F21)
            p.o.idle(0.1)
            ctx.eq("unkeyed, DUC0 into the 21 MHz entry: no relay moves", [e for e in p.events()
                                                                         if e["kind"] in RELAY_MOVES and e["t_us"] >= t0], [])
            t1 = mark(ctx)
            p.o.set(ptt=True)
            p.o.idle(0.1)
            ctx.check("the switch comes at the next key (the 21 MHz state)", p.at("relay", S21, t1) is not None,
                      f"{p.events()[-6:]}")
            p.o.set(ptt=False)
            p.o.idle(0.06)
        finally:
            p.stop()
            h.stop()
        ctx.notes.append("the TX low-pass filter alone following DUC0 unkeyed (HIS-07) is not modelled: not judged")


@test("T-A3-20")
def t_a3_20(ctx: Ctx):
    """A High Priority packet with DUC0 in another tx_band entry and a PTT edge, unkeyed: the relays switch, t_settle,
    then the key; PTT 0 again before the end of the settle time: nothing keys (A3.9a items 2, 3)."""
    from .t_b10_more import emu_limit
    emu_limit(ctx, "the RF path on emu-keys from rf.log (key, rf, tr, relay_word) and hw.trace (SEND: PC7, PF6, PH11); a band's relay state by its low-pass word learned unkeyed per tx_band entry (Path.learn), bands sharing a word a part (P-RF-1 pending); no RF measured")
    with Host(ctx.net) as h:
        p = Path(ctx, h, duc=F7)
        try:
            t0 = mark(ctx)
            p.o.set(duc0_hz=F14, ptt=True)  # one packet: the new frequency and the edge
            p.o.idle(0.1)
            sw, key = p.at("relay", S14, t0), p.at("key", 1, t0)
            ctx.check("switch, t_settle, key", sw is not None and key is not None and key - sw >= t_settle_us(ctx) - TOL_US,
                      f"relay {sw}, key {key}")
            p.o.set(ptt=False)
            p.o.idle(0.1)
            t1 = mark(ctx)
            p.o.set(duc0_hz=F21, ptt=True)
            radio_wait(ctx, 0.005, every=0.001)  # inside the settle time
            p.o.set(ptt=False)
            p.o.idle(0.1)
            ctx.eq("PTT 0 again before the end of the settle time: nothing keys", p.at("key", 1, t1), None)
        finally:
            p.stop()
            h.stop()


def key_order_on_trace(ctx: Ctx):
    """T-A3-21's 0088 part on the emulator: one PTT key and unkey; in hw.trace (pa_dac events, emu b9d61da) the first
    bias write other than 0 and chain A's enable come no later than the first T/R line leaving its RX level."""
    from .t_m3_atu import CLASS_SSB, Owner
    from .trace import key_order_0088, last_boot_t_us, load
    if not ctx.trace_file:
        raise Skip("fixture:hw.trace (the 0088 order needs the trace of the test)")
    with Host(ctx.net) as h:
        o = Owner(ctx, h)
        o.hp = dict(duc0_hz=F14, drive=0)
        o.setup(CLASS_SSB)
        try:
            o.set(ptt=True)
            o.idle(0.1)
        finally:
            o.set(ptt=False)
            o.idle(0.1)
            h.stop()
    events = load(ctx.trace_file)
    ok, why = key_order_0088(events, last_boot_t_us(events) or 0)
    ctx.check("at the key: the bias and chain A's enable leave their safe levels before the T/R relay moves (0088)",
              ok, why)
    ctx.part("the relay, SEND and RF order of A3.9a at the key, the unkey and the session end: rf.log (reference model)")


@test("T-A3-21")
def t_a3_21(ctx: Ctx):
    """At a key T/R reaches TX before SEND and RF; at an unkey it returns only after RF gone; at a session end, a
    takeover and a fault entry while keyed the relay set of A3.6 only after RF gone. Under 0088 (accepted 5 Dec 2026): the bias
    and chain A's output enable leave their safe levels before the T/R relay moves, judged from hw.trace (emulator)."""
    if "rf.log" not in ctx.endpoint.get("fixtures", []):
        return key_order_on_trace(ctx)
    ctx.part("bias and chain A before the T/R relay (0088): judged from hw.trace on the emulator")
    def keyed_then(label, event):
        with Host(ctx.net) as h:
            p = Path(ctx, h, ddc=F14)
            try:
                t0 = mark(ctx)
                p.o.set(ptt=True)
                p.o.idle(0.1)
                tr, send, rf = p.at("tr", 1, t0), p.at("send", 1, t0), p.at("rf", 1, t0)
                if label == "unkey":
                    ctx.check("at a key: T/R before SEND before RF", None not in (tr, send, rf) and tr <= send <= rf,
                              f"tr {tr}, send {send}, rf {rf}")
                    ctx.check("and SEND only t_settle after the T/R relay (A3.9a item 4)",
                              None not in (tr, send) and send - tr >= t_settle_us(ctx) - TOL_US,
                              f"{(send - tr) / 1000 if None not in (tr, send) else None} ms")
                if "sensor.set" in ctx.endpoint.get("fixtures", []):
                    ctx.fixture("sensor.set", name="fwd_power_mw", value=0)  # no RF held: RF gone by t_rf_off
                t1 = mark(ctx)
                event(p)
                radio_wait(ctx, 0.1)
                off, gone, back = p.at("rf", 0, t1), p.at("send", 0, t1), p.at("tr", 0, t1)
                ctx.check(f"{label} while keyed: RF off, then SEND released and T/R back only after RF gone",
                          None not in (off, gone, back) and off < gone <= back, f"rf 0 {off}, send 0 {gone}, tr 0 {back}")
                ctx.check(f"{label}: SEND released no earlier than t_rf_off after RF off (item 1, the power at 0)",
                          None not in (off, gone) and gone - off >= t_rf_off_us(ctx) - TOL_US,
                          f"{(gone - off) / 1000 if None not in (off, gone) else None} ms")
            finally:
                p.stop()
                h.stop()
    keyed_then("unkey", lambda p: p.o.set(ptt=False))
    keyed_then("session end (run cleared)", lambda p: p.h.stop(settle=0))

    def takeover(p):
        with Host(ctx.net) as b:
            b.keepalive()
            radio_wait(ctx, 0.05)
            b.stop(settle=0)
    keyed_then("takeover", takeover)
    if "sensor.set" in ctx.endpoint.get("fixtures", []) and "power.cycle" in ctx.endpoint.get("fixtures", []):
        from .t_m3_faults import HOT_MC, leave, sensors
        try:
            keyed_then("fault entry", lambda p: sensors(ctx, pa_temp_mc=HOT_MC))
        finally:
            leave(ctx)
    else:
        ctx.part("fault entry while keyed: needs sensor.set and power.cycle")


@test("T-A3-46")
def t_a3_46(ctx: Ctx):
    """CW break-in, hang delay 200 ms: SEND and T/R stay in TX between elements 100 ms apart and return only after
    200 ms without an element and RF gone; a drop event in the hang delay releases SEND at once after RF gone."""
    from .t_b10_more import emu_limit
    emu_limit(ctx, "the RF path on emu-keys from rf.log (key, rf, tr, relay_word) and hw.trace (SEND: PC7, PF6, PH11); a band's relay state by its low-pass word learned unkeyed per tx_band entry (Path.learn), bands sharing a word a part (P-RF-1 pending); no RF measured")
    def elements(p, n, gap_ms=100, hold_ms=30):
        for _ in range(n):
            p.o.set(cwx=CWX | DOT)
            p.o.idle(hold_ms / 1000)
            p.o.set(cwx=0)
            p.o.idle((gap_ms - hold_ms) / 1000)
    with Host(ctx.net) as h:
        p = Path(ctx, h, ddc=F14, cls=CLASS_CW, cw_opts=BREAK_IN)
        try:
            h.send(PORT_DUC, duc_specific(cw=BREAK_IN, speed=20, weight=50, hang=200))
            t0 = mark(ctx)
            elements(p, 4)
            last_off = max([e["t_us"] for e in p.events() if e["kind"] == "rf" and e["value"] == 0 and e["t_us"] >= t0],
                           default=None)
            p.o.idle(0.4)
            ev = [e for e in p.events() if e["t_us"] >= t0]
            ons = [e["t_us"] for e in ev if e["kind"] == "rf" and e["value"] == 1]
            first_tr = p.at("tr", 1, t0)
            tr0 = p.at("tr", 0, t0)
            send0 = tr0 if p.emu() else p.at("send", 0, t0)  # the emulator: the T and R lines (no SEND pin)
            if p.emu():
                p.no_send("SEND stays in TX between the elements and returns after the hang delay")
            ctx.check("four elements", len(ons) >= 4, f"{len(ons)} RF-on")
            ctx.check(("T/R" if p.emu() else "SEND and T/R") + " stay in TX between the elements",
                      send0 is not None and bool(ons) and send0 > ons[-1],
                      f"{'tr' if p.emu() else 'send'} 0 {send0}, last element {ons[-1] if ons else None}")
            if last_off is not None and send0 is not None:
                ctx.check("they return only after 200 ms without an element and RF gone",
                          send0 - last_off >= 200_000 and tr0 is not None and tr0 >= send0,
                          f"{'tr' if p.emu() else 'send'} 0 {(send0 - last_off) / 1000:.1f} ms after the last mark, "
                          f"tr 0 {tr0}")
            # a drop event in the hang delay: the owner disarms
            t1 = mark(ctx)
            elements(p, 1)
            t2 = mark(ctx)
            p.o.write([(TX_ARM, 0)])
            radio_wait(ctx, 0.1)
            s0 = p.at("tr", 0, t1) if p.emu() else p.at("send", 0, t1)  # the emulator: the T and R return
            ctx.check("a drop event (TX_ARM = 0) in the hang delay: " + ("T/R back" if p.emu() else "SEND released")
                      + " at once after RF gone, not after the 200 ms", s0 is not None
                      and s0 - t2 <= t_rf_off_us(ctx) + TOL_US + 10_000,
                      f"send 0 {(s0 - t2) / 1000 if s0 else None} ms after the drop (t_rf_off + the ticks and the bench's "
                      "own call, 10 ms)")
        finally:
            p.stop()
            h.stop()
        ctx.notes.append(f"first T/R move {first_tr}")


@test("T-A3-52")
def t_a3_52(ctx: Ctx):
    """Split: a PTT edge while the RF path returns to the 7 MHz state keys one t_settle after the switch to the
    14 MHz state, never later than t_rf_off + t_settle after the edge; a DDC0-only change meanwhile waits for the
    next unkey (A3.9a item 3a)."""
    from .t_b10_more import emu_limit
    emu_limit(ctx, "the RF path on emu-keys from rf.log (key, rf, tr, relay_word) and hw.trace (SEND: PC7, PF6, PH11); a band's relay state by its low-pass word learned unkeyed per tx_band entry (Path.learn), bands sharing a word a part (P-RF-1 pending); no RF measured")
    with Host(ctx.net) as h:
        p = Path(ctx, h)
        try:
            p.o.set(ptt=True)
            p.o.idle(0.1)
            t0 = mark(ctx)
            p.o.set(ptt=False)
            # wait for the return to the 7 MHz state to start, then the edge inside its settle time
            for _ in range(200):
                if p.at("relay", S7, t0) is not None:
                    break
                radio_wait(ctx, 0.001, every=0.0005)
            back = p.at("relay", S7, t0)
            p.o.set(ptt=True)  # the edge
            edge = mark(ctx)
            radio_wait(ctx, 0.005, every=0.001)
            p.o.set(ddc0_hz=3.6e6)  # a DDC0-only change during the wait (A3.9a item 3)
            p.o.idle(0.15)
            sw, key = p.at("relay", S14, edge - 1000), p.at("key", 1, edge - 1000)
            ctx.check("the return was under way at the edge: the edge inside the return's settle (item 3a)",
                      back is not None and edge - back < t_settle_us(ctx), f"relay 3 at {back}, edge {edge}")
            bound = t_rf_off_us(ctx) + t_settle_us(ctx)
            how = item_3a_outcome(ctx, back, edge)
            if how == "refused":
                # item 3a, last sentence: no re-command before settled, so the earliest key (the return settled, the
                # switch, one t_settle) falls past the bound of item 3: refused and not latched (A3.1a)
                ctx.eq(f"re-command not allowed and the earliest key past the bound ({bound / 1000:g} ms after the "
                       "edge): the edge is refused, not latched (no key later; A3.9a item 3a)", key, None)
            elif how == "either":
                ctx.notes.append(f"the earliest key falls within {TOL_US / 1000:g} ms of the bound: keyed or refused "
                                 f"both accepted (key {key})")
            elif ctx.check("the edge keys", sw is not None and key is not None, f"relay 5 {sw}, key {key}"):
                ctx.check("one t_settle after the switch to the 14 MHz state", key - sw >= t_settle_us(ctx) - TOL_US,
                          f"{(key - sw) / 1000:.1f} ms")
                ctx.check(f"never later than t_rf_off + t_settle after the edge ({bound / 1000:g} ms)",
                          key - edge <= bound + TOL_US, f"{(key - edge) / 1000:.1f} ms")
            if how == "refused" or (how == "either" and key is None):
                # refused, so unkeyed: the relays follow DDC0 (A3.1b), the DDC0-only change is no longer deferred
                ctx.check("refused, so unkeyed: the DDC0-only change applied (the 3.6 MHz state, entry 2; A3.1b)",
                          p.at("relay", 2, edge - 1000) is not None, f"{p.events()[-5:]}")
                p.o.set(ptt=False)
                p.o.idle(0.06)
                return
            ctx.eq("the DDC0-only change during the wait and keyed waits (no 3.6 MHz state, entry 2)",
                   p.at("relay", 2, edge - 1000), None)
            t1 = mark(ctx)
            p.o.set(ptt=False)
            p.o.idle(0.1)
            ctx.check("applied at the next unkey (the 3.6 MHz state, entry 2)", p.at("relay", 2, t1) is not None,
                      f"{p.events()[-5:]}")
        finally:
            p.stop()
            h.stop()


def t_rf_off_us(ctx) -> int:
    """t_rf_off (P-RF-3, pending) in us: the model's own value from its endpoint (model.t_rf_off_ms: --t-rf-off-ms, else
    its simulated 30 ms), else params t_rf_off_ms, else 30 ms (openg7250, 13 Dec: a model run with another guard time
    was judged against 30 ms)."""
    v = (ctx.endpoint.get("model") or {}).get("t_rf_off_ms") or ctx.params.get("t_rf_off_ms") or 30
    return int(v) * 1000


def need_sensors(ctx):
    ctx.need("sensor.set")
    ctx.need("power.cycle")


@test("T-A3-19")
def t_a3_19(ctx: Ctx):
    """After an unkey no relay moves until forward power is below P_rf_off or t_rf_off has passed; no key comes earlier
    than t_settle after the last relay change (A3.9a items 1, 2)."""
    need_sensors(ctx)
    from .t_b10_more import emu_limit
    emu_limit(ctx, "the forward power held as a raw word (it holds across the unkey on the emulator, as RF that "
                   "lingers); the relay moves from rf.log's relay_word and tr; the power's fall bracketed by the bench's "
                   "marks around the fixture call (the first move is judged against the earlier of that and t_rf_off)")
    from .t_m3_faults import leave, sensors
    try:
        with Host(ctx.net) as h:
            p = Path(ctx, h, ddc=F7)
            try:
                p.o.set(ptt=True)
                p.o.idle(0.1)
                sensors(ctx, fwd_power_mw=5_000)  # RF held after the unkey
                t0 = mark(ctx)
                p.o.set(ptt=False)
                p.o.idle(0.1)
                held_until = mark(ctx)
                sensors(ctx, fwd_power_mw=0)
                p.o.idle(0.1)
                moves = [e["t_us"] for e in p.events() if e["kind"] in RELAY_MOVES + ("tr",) and e["t_us"] >= t0]
                first = min(moves) if moves else None
                ctx.check("no relay moves while RF is present and before t_rf_off: the first move after the power fell or "
                          "t_rf_off passed", first is not None and first >= min(held_until, t0 + t_rf_off_us(ctx)) - 1000,
                          f"first move {first}, power below at {held_until}, unkey {t0}")
            finally:
                p.stop()
                h.stop()
        # RF held past t_blank is also RF while not keyed (a fault, A3.9a item 1a): a fresh start for the key part
        leave(ctx)
        with Host(ctx.net) as h:
            p = Path(ctx, h, ddc=F7)
            try:
                t1 = mark(ctx)
                p.o.set(ptt=True)
                p.o.idle(0.1)
                rel = [e["t_us"] for e in p.events() if e["kind"] in RELAY_MOVES + ("tr",) and e["t_us"] >= t1
                       and not (e["kind"] == "tr" and e["value"] == 1 and e["t_us"] == p.at("key", 1, t1))]
                key = p.at("key", 1, t1)
                if p.emu():  # spec 2ba134a1: chain A's T and R bit (rf.log key 1) is not the key, nor are the T and R
                    # lines (fw-m4, 28 Dec: the image's Send has no pin here): RF on, rf.log rf 1 (TX enable, drive > 0)
                    key = p.at("rf", 1, t1)
                last = max(rel) if rel else None
                ctx.check("no key earlier than t_settle after the last relay change",
                          key is not None and (last is None or key - last >= t_settle_us(ctx) - TOL_US),
                          f"last relay {last}, key {key}")
                p.o.set(ptt=False)
                p.o.idle(0.06)
            finally:
                p.stop()
                h.stop()
    finally:
        leave(ctx)


@test("T-A3-44")
def t_a3_44(ctx: Ctx):
    """Forward power held above P_rf_off after a normal unkey, a session end and a takeover: the fault state with
    RF_NOT_KEYED no later than t_reset_wait after the unkey, no relay moves while RF is present, the session end
    completes (A3.9a item 1a)."""
    need_sensors(ctx)
    from .t_b10_more import emu_limit
    emu_limit(ctx, "the forward power held as a raw word after the event (RF that lingers); the fault read by a new "
                   "session; the relay moves from rf.log's relay_word and tr")
    from .t_m3_faults import FAULT_CODE, leave, sensors
    from .t_atu import read

    def case(label, event):
        with Host(ctx.net) as h:
            p = Path(ctx, h, ddc=F7)
            try:
                p.o.set(ptt=True)
                p.o.idle(0.1)
                sensors(ctx, fwd_power_mw=5_000)
                t0 = mark(ctx)
                event(p)
                radio_wait(ctx, 1.95, every=0.05)  # inside t_reset_wait (2 s, A1.9): the fault must be there already
                code = None
                with Host(ctx.net) as r:  # a new session reads the fault (the old one may have ended)
                    r.start()
                    r.recv(0.1)
                    code = read(r, FAULT_CODE)
                    r.stop()
                ctx.eq(f"{label}: fault RF_NOT_KEYED by 2.0 s after the unkey (t_reset_wait)", code, 10)
                moves = [e for e in p.events() if e["kind"] in RELAY_MOVES + ("tr",) and e["t_us"] >= t0]
                from .t_reset_rf import guard_time_build
                if guard_time_build(ctx):  # P-RF-3 mode 1: RF counts as gone t_rf_off after the unkey (A3.9a item 1)
                    moves = [e for e in moves if e["t_us"] < t0 + t_rf_off_us(ctx)]
                    ctx.notes.append(f"{label}: a guard-time build (P-RF-3 mode 1): RF counts as gone t_rf_off "
                                     f"({t_rf_off_us(ctx) / 1000:g} ms) after the unkey, so relay moves are judged before it")
                ctx.eq(f"{label}: no relay moved while RF was present (to 2.0 s; on a guard-time build to t_rf_off)",
                       moves, [])
            finally:
                p.stop()
                h.stop()
            leave(ctx)
    case("normal unkey", lambda p: p.o.set(ptt=False))
    case("session end", lambda p: p.h.stop(settle=0))

    def takeover(p):
        with Host(ctx.net) as b:
            b.keepalive()
            radio_wait(ctx, 0.05)
            b.stop(settle=0)
    case("takeover", takeover)
    ctx.notes.append("'the session end completes': judged by a new session reading the fault state after it")
    ctx.notes.append("limit: with the power held, RF while not keyed (after t_blank, Table A3-2) enters RF_NOT_KEYED "
                     "before the bound of A3.9a item 1a, so the 2 s bound itself is not what this shows")


@test("T-A3-30", whole=True)
def t_a3_30(ctx: Ctx):
    """A PTT edge within t_rf_off after an unkey keys only after RF gone, the deferred changes and the settle time;
    a further RF-path change during the wait refuses the request, which does not key later (A3.9a item 3)."""
    from .t_b10_more import emu_limit
    emu_limit(ctx, "the RF path on emu-keys from rf.log (key, rf, tr, relay_word) and hw.trace (SEND: PC7, PF6, PH11); a band's relay state by its low-pass word learned unkeyed per tx_band entry (Path.learn), bands sharing a word a part (P-RF-1 pending); no RF measured")
    with Host(ctx.net) as h:
        p = Path(ctx, h, ddc=F14)
        try:
            # the edge, then the change, each 5 ms as before, or a quarter of t_rf_off where that is shorter (2.5 ms at
            # 10 ms), so both fall inside the wait
            q = min(0.005, t_rf_off_us(ctx) / 4e6)
            p.o.set(ptt=True)
            p.o.idle(0.1)
            t0 = mark(ctx)
            p.o.set(ptt=False)
            radio_wait(ctx, q, every=0.0005)
            p.o.set(ptt=True)  # inside t_rf_off
            edge = mark(ctx)
            p.o.idle(0.15)
            if p.emu():  # RF gone by RF off (+ t_rf_off on a guard build); the key is RF on (rf 1), spec 2ba134a1
                gone, how = p.rf_gone(t0)
                key = p.at("rf", 1, edge - 1000)
                ctx.check("the edge keys (RF on) only after RF gone and the settle", gone is not None and key is not None
                          and key >= gone, f"RF gone {gone} ({how}), RF on {key}")
            else:
                gone, key = p.at("send", 0, t0), p.at("key", 1, edge - 1000)
                ctx.check("the edge keys only after RF gone (SEND released) and the settle",
                          gone is not None and key is not None and key >= gone, f"send 0 {gone}, key {key}")
            p.o.set(ptt=False)
            p.o.idle(0.1)
            p.o.set(ptt=True)
            p.o.idle(0.1)
            p.o.set(ptt=False)
            radio_wait(ctx, q, every=0.0005)
            t1 = mark(ctx)
            p.o.set(ptt=True)  # an edge inside t_rf_off, then a TX RF-path change during its wait
            radio_wait(ctx, q, every=0.0005)
            p.o.set(duc0_hz=F21)
            p.o.idle(0.2)
            ctx.eq("a further RF-path change during the wait refuses the request: it does not key later",
                   p.at("key", 1, t1), None)
            p.o.set(ptt=False, duc0_hz=F14)
            p.o.idle(0.06)
        finally:
            p.stop()
            h.stop()
    ctx.part("'the deferred changes and the settle time': the TX-side deferred fields are ignored on the G7250, so "
             "only RF gone and the settle are judged")


@test("T-A3-45")
def t_a3_45(ctx: Ctx):
    """During the bounded wait of a PTT edge that needs the TX state, a DDC0 change alone does not refuse the key and
    is applied after the next unkey; a DUC0 change to another tx_band entry refuses it (A3.9a item 3)."""
    from .t_b10_more import emu_limit
    emu_limit(ctx, "the RF path on emu-keys from rf.log (key, rf, tr, relay_word) and hw.trace (SEND: PC7, PF6, PH11); a band's relay state by its low-pass word learned unkeyed per tx_band entry (Path.learn), bands sharing a word a part (P-RF-1 pending); no RF measured")
    with Host(ctx.net) as h:
        p = Path(ctx, h)
        try:
            t0 = mark(ctx)
            p.o.set(ptt=True)
            radio_wait(ctx, 0.005, every=0.001)
            p.o.set(ddc0_hz=3.6e6)
            p.o.idle(0.1)
            ctx.check("a DDC0 change in the wait does not refuse the key", p.at("key", 1, t0) is not None,
                      f"{p.events()[-5:]}")
            ctx.eq("and it is not applied while keyed", p.at("relay", 2, t0), None)
            t1 = mark(ctx)
            p.o.set(ptt=False)
            p.o.idle(0.1)
            ctx.check("it is applied after the next unkey (the 3.6 MHz state)", p.at("relay", 2, t1) is not None,
                      f"{p.events()[-4:]}")
            t2 = mark(ctx)
            p.o.set(ptt=True)
            radio_wait(ctx, 0.005, every=0.001)
            p.o.set(duc0_hz=F21)
            p.o.idle(0.15)
            ctx.eq("a DUC0 change to another tx_band entry in the wait refuses it", p.at("key", 1, t2), None)
            p.o.set(ptt=False, duc0_hz=F14)
            p.o.idle(0.06)
        finally:
            p.stop()
            h.stop()


@test("T-A3-54", whole=True)
def t_a3_54(ctx: Ctx):
    """DDC0 changed while keyed and a PTT edge right after the unkey: the edge keys after the TX-side deferred changes
    and the TX state; DDC0 stays deferred to the next unkey (A3.9a items 3, 3a). On a model started with --relays
    settle (relays not commanded again before they settle), an edge during the return keys after the return's settle,
    the TX state and its settle within the bound, and is refused where the bound is shorter."""
    from .t_b10_more import emu_limit
    emu_limit(ctx, "the RF path on emu-keys from rf.log (key, rf, tr, relay_word) and hw.trace (SEND: PC7, PF6, PH11); a band's relay state by its low-pass word learned unkeyed per tx_band entry (Path.learn), bands sharing a word a part (P-RF-1 pending); no RF measured")
    with Host(ctx.net) as h:
        p = Path(ctx, h, ddc=F14)
        try:
            p.o.set(ptt=True)
            p.o.idle(0.1)
            p.o.set(ddc0_hz=F7)  # receive frequency only, while keyed: deferred
            p.o.idle(0.02)
            t0 = mark(ctx)
            p.o.set(ptt=False)
            radio_wait(ctx, 0.002, every=0.001)
            p.o.set(ptt=True)  # right after the unkey
            p.o.idle(0.15)
            ctx.check("the edge keys", p.at("key", 1, t0) is not None, f"{p.events()[-5:]}")
            ctx.eq("DDC0 stays deferred (no 7 MHz state before the next unkey)", p.at("relay", S7, t0), None)
            t1 = mark(ctx)
            p.o.set(ptt=False)
            p.o.idle(0.1)
            ctx.check("applied at the next unkey", p.at("relay", S7, t1) is not None, f"{p.events()[-4:]}")
        finally:
            p.stop()
            h.stop()
    variant = ctx.endpoint.get("model") or {}
    if variant.get("relays") != "settle":
        ctx.part("a reference model whose relays cannot be commanded again before they settle (P-RF-2's second half): "
                 "needs a model started with --relays settle")
        return
    settle_edges(ctx, int(variant.get("t_rf_off_ms", 30)) * 1000)


def settle_edges(ctx, t_rf_off_us: int):
    """--relays settle: an edge d after the return to the receive state started waits for the return to settle,
    the TX state and its settle: 2 t_settle - d, against the bound t_rf_off + t_settle (A3.9a items 3, 3a). The
    edges are placed about 6 ms on each side of the bound; a side the model's bound cannot reach is a part."""
    S = t_settle_us(ctx)
    B = t_rf_off_us + S
    d0 = 2 * S - B  # the earliest edge that keys
    cases = []
    if d0 - 6000 >= 1000:
        cases.append((d0 - 6000, False))
    else:
        ctx.part(f"the refusal at the bound: the model's bound ({B / 1000:.0f} ms) is never shorter than the wait; "
                 "run it with a smaller --t-rf-off-ms (10)")
    cases.append((min(S - 2000, max(1000, d0 + 6000)), True))
    for d, keys in cases:
        with Host(ctx.net) as h:
            p = Path(ctx, h, ddc=F7, duc=F14)
            try:
                p.o.set(ptt=True)
                p.o.idle(0.1)
                t0 = mark(ctx)
                p.o.set(ptt=False)
                ret = None
                for _ in range(200):
                    radio_wait(ctx, 0.001, every=0.0005)
                    ret = p.at("relay", S7, t0)
                    if ret is not None:
                        break
                while mark(ctx) < (ret or 0) + d:
                    pass
                p.o.set(ptt=True)
                edge = mark(ctx)
                p.o.idle(0.15)
                wait = 2 * S - (edge - ret) if ret else None
                key, tx = p.at("key", 1, edge - 2000), p.at("relay", S14, edge - 2000)
                label = f"settle variant, an edge {(edge - ret) / 1000 if ret else None:.1f} ms into the return " \
                        f"(wait {wait / 1000 if wait else 0:.0f} ms, bound {B / 1000:.0f} ms)"
                if ret is None or abs(wait - B) < 3000:
                    ctx.notes.append(f"{label}: too near the bound to judge")
                    continue
                if wait <= B:
                    ctx.check(f"{label}: keys, the TX state commanded after the return settled, settled again, "
                              "within the bound", None not in (key, tx) and tx >= ret + S - TOL_US
                              and key >= tx + S - TOL_US and key - edge <= B + TOL_US, f"tx {tx}, key {key}")
                else:
                    ctx.eq(f"{label}: refused (no key)", key, None)
                    p.o.idle(0.1)
                    ctx.eq(f"{label}: not latched", p.at("key", 1, edge - 2000), None)
                if keys != (wait <= B):
                    ctx.notes.append(f"{label}: placed on the other side of the bound than planned")
            finally:
                p.o.set(ptt=False)
                p.o.idle(0.1)
                p.stop()
                h.stop()


@test("T-A3-56", whole=True)
def t_a3_56(ctx: Ctx):
    """A DUC0 change that needs another RF-path state sent with a PTT edge: a CWX paddle edge and an ATU_TUNE write
    5 ms later are refused (the write with KEYED) and not latched; the PTT keys after the settle; with the PTT refused
    at the bound instead, the CWX bit still held does not key until a new edge (A3.9a item 3)."""
    from .t_atu import ATU_TUNE
    from .t_m3_atu import rejected
    with Host(ctx.net) as h:
        p = Path(ctx, h, duc=F7, cls=CLASS_CW, cw_opts=BREAK_IN)
        try:
            h.send(PORT_DUC, duc_specific(cw=BREAK_IN, speed=20, weight=50, hang=200))
            t0 = mark(ctx)
            p.o.set(duc0_hz=F14, ptt=True)
            radio_wait(ctx, 0.005, every=0.001)
            p.o.set(cwx=CWX | DOT)
            ans = p.o.write([(ATU_TUNE, 1)], 0.05)
            ctx.check("ATU_TUNE 5 ms after the PTT edge: KEYED", rejected(ans, "KEYED"), f"{ans}")
            p.o.idle(0.1)
            key = [e for e in p.events() if e["kind"] == "key" and e["value"] == 1 and e["t_us"] >= t0]
            ctx.check("the PTT keys after the settle (one key, TX source PTT)", len(key) == 1 and (tx_state(h) or 0) >> 8 & 0xF == 1,
                      f"{key}, TX_STATE {tx_state(h)}")
            sw = p.at("relay", S14, t0)
            ctx.check("the key t_settle after the switch to the 14 MHz state", sw is not None and key and
                      key[0]["t_us"] - sw >= t_settle_us(ctx) - TOL_US, f"relay 5 {sw}, key {key[:1]}")
            p.o.set(cwx=0, ptt=False)
            p.o.idle(0.1)
            ctx.eq("the CWX edge was not latched: no CW element after the PTT", [e for e in p.events()
                   if e["kind"] == "rf" and e["value"] == 1 and e["t_us"] >= t0][1:], [])
        finally:
            p.stop()
            h.stop()
    bound_refused_cwx_held(ctx)


def bound_refused_cwx_held(ctx: Ctx):
    """T-A3-56's other half: the PTT refused at the bound, with the CWX bit still held, keys nothing until a new
    CWX edge (A3.9a item 3; A3.1a: a refused request is not latched). RF held cannot reach the bound: P-SEN-3's
    threshold is not above P_rf_off (0119), so RF that stops "RF gone" enters RF_NOT_KEYED at t_blank first. The
    bound is reached on a model whose relays cannot be commanded again before they settle (--relays settle) with a
    t_rf_off below t_settle: an edge early in the return waits 2 t_settle - d, past t_rf_off + t_settle (as T-A3-54)."""
    variant = ctx.endpoint.get("model") or {}
    S = t_settle_us(ctx)
    B = int(variant.get("t_rf_off_ms", 30)) * 1000 + S
    d = 2 * S - B - 6000
    if variant.get("relays") != "settle" or d < 1000:
        ctx.part("the PTT refused at the bound instead, with the CWX bit still held: needs a model started with "
                 "--relays settle and a t_rf_off below t_settle (--t-rf-off-ms 10)")
        return
    with Host(ctx.net) as h:
        p = Path(ctx, h, ddc=F7, duc=F14, cls=CLASS_CW, cw_opts=BREAK_IN)
        try:
            h.send(PORT_DUC, duc_specific(cw=BREAK_IN, speed=20, weight=50, hang=200))
            p.o.set(ptt=True)
            p.o.idle(0.1)
            t0 = mark(ctx)
            p.o.set(ptt=False)
            ret = None
            for _ in range(200):
                radio_wait(ctx, 0.001, every=0.0005)
                ret = p.at("relay", S7, t0)
                if ret is not None:
                    break
            while ret is not None and mark(ctx) < ret + d:
                pass
            p.o.set(ptt=True, cwx=CWX | DOT)  # the PTT edge and the paddle together, early in the return
            edge = mark(ctx)
            p.o.idle(0.15)
            wait = 2 * S - (edge - ret) if ret else None
            label = f"settle variant, a PTT edge {(edge - ret) / 1000 if ret else 0:.1f} ms into the return with CWX " \
                    f"held (wait {wait / 1000 if wait else 0:.0f} ms, bound {B / 1000:.0f} ms)"
            if ret is None or wait <= B + 3000:
                ctx.part(f"{label}: not past the bound, not judged")
                ctx.no_pass = True
                return
            ctx.eq(f"{label}: refused at the bound (no key)", p.at("key", 1, edge - 2000), None)
            p.o.set(ptt=False)  # the CWX bit still held
            p.o.idle(0.15)
            ctx.eq(f"{label}: the PTT released, the CWX bit still held keys nothing (not latched)",
                   p.at("key", 1, edge - 2000), None)
            p.o.set(cwx=0)
            p.o.idle(0.05)
            t2 = mark(ctx)
            p.o.set(cwx=CWX | DOT)
            p.o.idle(0.15)
            ctx.check("a new CWX edge keys", p.at("key", 1, t2) is not None, f"{p.events()[-5:]}")
            p.o.set(cwx=0)
            p.o.idle(0.3)
        finally:
            p.o.set(ptt=False, cwx=0)
            p.o.idle(0.1)
            p.stop()
            h.stop()


@test("T-A3-43")
def t_a3_43(ctx: Ctx):
    """Split, DDC0 7.1 MHz and DUC0 14.2 MHz: ATU_TUNE switches to the 14 MHz TX state and waits t_settle before the
    tune carrier; after the cycle and RF gone back to the 7 MHz state; the next PTT key switches to 14 MHz again
    (A3.9b items 2, 7)."""
    from .t_atu import ATU_TUNE
    ctx.need("atu.sim")
    with Host(ctx.net) as h:
        p = Path(ctx, h, cls=CLASS_CW)
        try:
            ctx.fixture("atu.sim", result="tuned", after_ms=300)
            t0 = mark(ctx)
            p.o.write([(ATU_TUNE, 1)], 0.05)
            p.o.idle(0.5)
            sw, key, rf = p.at("relay", S14, t0), p.at("key", 1, t0), p.at("rf", 1, t0)
            ctx.check("the 14 MHz TX state, t_settle, then the tune carrier",
                      None not in (sw, key, rf) and key - sw >= t_settle_us(ctx) - TOL_US and rf >= key,
                      f"relay {sw}, key {key}, rf {rf}")
            end = p.at("key", 0, t0)
            back = p.at("relay", S7, end or t0)
            gone = p.at("send", 0, end or t0)
            ctx.check("after the cycle and RF gone (SEND released): back to the 7 MHz state",
                      None not in (end, back, gone) and back >= gone, f"end {end}, send 0 {gone}, relay 3 {back}")
            p.o.idle(2.1)  # past the 2 s no-op window of item 1
            t1 = mark(ctx)
            p.o.set(ptt=True)
            p.o.idle(0.1)
            ctx.check("the next PTT key switches to the 14 MHz state again", p.at("relay", S14, t1) is not None,
                      f"{p.events()[-5:]}")
            p.o.set(ptt=False)
            p.o.idle(0.06)
        finally:
            p.stop()
            h.stop()


F_OUT = 13.0e6  # outside every transmit range


def unkey_reason(h) -> tuple | None:
    ts = tx_state(h)
    return None if ts is None else (ts & 1, ts >> 16 & 0xFF, ts >> 24)


@test("T-A3-09")
def t_a3_09(ctx: Ctx):
    """While keyed, a DUC0 change to another tx_band entry, or out of all ranges, unkeys before it applies (reason 6,
    or 4 with LIMIT_TX_FREQ), keeps the arm, switches relays only after the unkey; keying again needs a new edge."""
    from .t_b10_more import emu_limit
    emu_limit(ctx, "the RF path on emu-keys from rf.log (key, rf, tr, relay_word) and hw.trace (SEND: PC7, PF6, PH11); a band's relay state by its low-pass word learned unkeyed per tx_band entry (Path.learn), bands sharing a word a part (P-RF-1 pending); no RF measured")
    from .t_atu import read
    from .p2 import TX_ARM_STATE
    with Host(ctx.net) as h:
        p = Path(ctx, h, ddc=F14)
        try:
            for f, want, label in ((F21, (0, 6, 0), "another tx_band entry"), (F_OUT, (0, 4, 1), "out of all ranges")):
                p.o.set(duc0_hz=F14, ptt=False)
                p.o.idle(0.1)
                p.o.set(ptt=True)
                p.o.idle(0.1)
                t0 = mark(ctx)
                p.o.set(duc0_hz=f)  # PTT still held
                p.o.idle(0.1)
                got = unkey_reason(h)
                ctx.eq(f"keyed, DUC0 to {label}: unkeyed, reason and limit id", None if got is None else
                       (got[0], got[1], got[2] if want[1] == 4 else 0), want)
                st = read(h, TX_ARM_STATE)
                ctx.eq(f"{label}: the arm kept", None if st is None else st & 0xF, 1)
                end = p.at("key", 0, t0)
                moves = [e["t_us"] for e in p.events() if e["kind"] in RELAY_MOVES and e["t_us"] >= t0]
                ctx.check(f"{label}: no relay switched before the unkey", end is not None and all(m >= end for m in moves),
                          f"unkey {end}, relays {moves}")
                ctx.eq(f"{label}: the PTT still held does not key again", p.at("key", 1, t0), None)
            p.o.set(duc0_hz=F21, ptt=False)
            p.o.idle(0.1)
            t1 = mark(ctx)
            p.o.set(ptt=True)
            p.o.idle(0.15)
            ctx.check("a new 0->1 edge keys (on the new frequency's state)", p.at("key", 1, t1) is not None
                      and p.at("relay", S21, t1) is not None, f"{p.events()[-5:]}")
            p.o.set(ptt=False)
            p.o.idle(0.06)
        finally:
            p.stop()
            h.stop()


@test("T-A3-29")
def t_a3_29(ctx: Ctx):
    """A packet with a DUC0 change that needs other relays and PTT 0, then 10 ms later PTT 0->1: keys once the relays
    have settled, not earlier, and is not refused (A3.9a item 3)."""
    from .t_b10_more import emu_limit
    emu_limit(ctx, "the RF path on emu-keys from rf.log (key, rf, tr, relay_word) and hw.trace (SEND: PC7, PF6, PH11); a band's relay state by its low-pass word learned unkeyed per tx_band entry (Path.learn), bands sharing a word a part (P-RF-1 pending); no RF measured")
    with Host(ctx.net) as h:
        p = Path(ctx, h, ddc=F7, duc=F7)
        try:
            p.o.set(duc0_hz=F14)  # PTT 0: unkeyed, no relay moves (A3.1b)
            radio_wait(ctx, 0.010, every=0.001)
            t0 = mark(ctx)
            p.o.set(ptt=True)
            p.o.idle(0.15)
            sw, key = p.at("relay", S14, t0 - 15_000), p.at("key", 1, t0)
            ctx.check("keys once the relays have settled, not earlier, and is not refused",
                      None not in (sw, key) and key - sw >= t_settle_us(ctx) - TOL_US, f"relay 5 {sw}, key {key}")
            p.o.set(ptt=False)
            p.o.idle(0.06)
        finally:
            p.stop()
            h.stop()


@test("T-A3-35")
def t_a3_35(ctx: Ctx):
    """A key whose only relay movement is the T/R relay and the RX attenuator during TX is not held by the "relays
    settled" condition; it keys after the sequence of A3.9a item 4 (A3.1a)."""
    from .t_b10_more import emu_limit
    emu_limit(ctx, "the RF path on emu-keys from rf.log (key, rf, tr, relay_word) and hw.trace (SEND: PC7, PF6, PH11); a band's relay state by its low-pass word learned unkeyed per tx_band entry (Path.learn), bands sharing a word a part (P-RF-1 pending); no RF measured")
    with Host(ctx.net) as h:
        p = Path(ctx, h, ddc=F14, duc=F14)  # the band relays already in the TX state
        try:
            t0 = mark(ctx)
            p.o.set(ptt=True)
            p.o.idle(0.1)
            key, tr, send = p.at("key", 1, t0), p.at("tr", 1, t0), p.at("send", 1, t0)
            # from the edge as the radio saw it (rf.log ptt_edge, accepted), where offered: from the host's mark the
            # host's own latency counted as the radio's (12.8 ms once on a loaded model, against t_settle / 2)
            edge = p.at("ptt_edge", 1, t0) if rf_offers(ctx, "ptt_edge") else None
            e0, src = (edge, "the radio's edge (rf.log ptt_edge)") if edge is not None else (t0, "the host's mark")
            ctx.eq("no band relay moves", [e for e in p.events() if e["kind"] in RELAY_MOVES and e["t_us"] >= t0], [])
            ctx.check("the key at once (not held for a settle), with T/R", key is not None and tr is not None
                      and key - e0 < t_settle_us(ctx) // 2,
                      f"key {(key - e0) / 1000 if key else None} ms after {src}")
            ctx.check("then the sequence of item 4: SEND t_settle after T/R", None not in (tr, send)
                      and send - tr >= t_settle_us(ctx) - TOL_US, f"tr {tr}, send {send}")
            p.o.set(ptt=False)
            p.o.idle(0.06)
        finally:
            p.stop()
            h.stop()


def element(p, hold=0.03):
    p.o.set(cwx=CWX | DOT)
    p.o.idle(hold)
    p.o.set(cwx=0)


def duc59(att: int, hang: int, cw: bool = True) -> bytes:
    """A DUC-specific packet with byte 59 (the RX attenuator during TX, Table B10-1) = att."""
    from .p2 import duc_specific
    b = bytearray(duc_specific(cw=BREAK_IN, speed=20, weight=50, hang=hang) if cw else duc_specific())
    b[59] = att
    return bytes(b)


def alex(p, word: int = 0x5A):
    """A High Priority packet of the state in force with the Alex 0/1 words (bytes 1428-1435) changed: an ignored
    field (Table B7-2; spec ef61499), with no effect at all. Byte 1443 (step attenuator ADC0) stays as in force: under
    0101 (accepted 5 Dec 2026) it is honoured once P-RF-4 is set, an RF-path change of A3.9 (t_proposed judges it)."""
    from .p2 import high_priority
    b = bytearray(high_priority(run=True, **p.o.hp))
    b[1428:1436] = bytes([word]) * 8
    p.h.send(PORT_HP, bytes(b))


@test("T-A3-49", whole=True)
def t_a3_49(ctx: Ctx):
    """Break-in, hang delay 200 ms, in a 100 ms gap: a DUC0 change to another entry, a DUC-specific byte 59 change
    (P-RF-4 simulated) or a TX_MODE_CLASS change ends the hang delay (reason 6, 6, 10), RF gone, SEND released and the
    T/R return before the relay, attenuator or class change; PA enable cleared ends it with reason 7; a DDC0 change
    alone keeps it and is applied after it; an Alex word change has no effect and keeps it (A3.4d, A3.9a item 4;
    spec ef61499)."""
    from .t_b10_more import emu_limit
    emu_limit(ctx, "the RF path on emu-keys from rf.log (key, rf, tr, relay_word) and hw.trace (SEND: PC7, PF6, PH11); a band's relay state by its low-pass word learned unkeyed per tx_band entry (Path.learn), bands sharing a word a part (P-RF-1 pending); no RF measured")
    from .p2 import PORT_DISC, TX_MODE_CLASS, general

    def case(label, change, want_reason, relay_after=None, kind="relay"):
        with Host(ctx.net) as h:
            p = Path(ctx, h, ddc=F14, cls=CLASS_CW, cw_opts=BREAK_IN)
            p.unoffered("rx_att", "no RF-path event at all in the gap (the RX attenuator half)")
            try:
                h.send(PORT_DUC, duc_specific(cw=BREAK_IN, speed=20, weight=50, hang=200))
                element(p)
                p.o.idle(0.1)  # inside the gap
                t0 = mark(ctx)
                change(p)
                p.o.idle(0.15)
                got = unkey_reason(h)
                end = p.at("key", 0, t0)
                if want_reason is None:  # the hang delay goes on to its end
                    ctx.check(f"{label}: the hang delay goes on (no unkey in the next 50 ms)",
                              end is None or end - t0 >= 50_000, f"unkey {end}")
                    ctx.check(f"{label}: applied after it", relay_after is None or p.at(kind, relay_after, t0) is not None
                              and p.at(kind, relay_after, t0) >= (end or 0), f"{p.events()[-4:]}")
                    if relay_after is None:
                        ctx.eq(f"{label}: no RF-path event at all", [e for e in p.events() if e["t_us"] >= t0
                                                                      and e["kind"] in RELAY_MOVES + ("rx_att",)], [])
                    return
                ctx.eq(f"{label}: ends the hang delay, unkey reason {want_reason}", None if got is None else got[:2],
                       (0, want_reason))
                tr0 = p.at("tr", 0, t0)
                if p.emu():  # no SEND pin: RF gone (RF off + t_rf_off on a guard build), then T/R back
                    s0, how = p.rf_gone(t0)
                    p.no_send(f"{label}: SEND released between RF gone and the T/R return")
                    ctx.check(f"{label}: RF gone, then T/R back", None not in (s0, tr0) and s0 <= tr0,
                              f"RF gone {s0} ({how}), tr 0 {tr0}")
                else:
                    s0 = p.at("send", 0, t0)
                    ctx.check(f"{label}: RF gone, SEND released, then T/R back", None not in (end, s0, tr0)
                              and end <= s0 <= tr0, f"unkey {end}, send 0 {s0}, tr 0 {tr0}")
                if relay_after is not None:
                    r = p.at(kind, relay_after, t0)
                    ctx.check(f"{label}: the {kind} change only after the T/R return", r is not None and tr0 is not None
                              and r >= tr0, f"{kind} {r}, tr 0 {tr0}")
            finally:
                p.stop()
                h.stop()
    case("DUC0 to another entry", lambda p: p.o.set(duc0_hz=F21), 6)
    case("TX_MODE_CLASS change", lambda p: p.o.write([(TX_MODE_CLASS, CLASS_SSB)], 0.05), 10)
    case("PA enable cleared", lambda p: p.h.send(PORT_DISC, general(pa=False)), 7)
    case("DDC0 change alone", lambda p: p.o.set(ddc0_hz=F7), None, relay_after=S7)
    case("byte 59 (RX attenuator during TX) change", lambda p: p.h.send(PORT_DUC, duc59(9, 200)), 6, relay_after=9,
         kind="rx_att")
    case("Alex word change (ignored; byte 1443 honoured under 0101, not changed)", alex, None)


@test("T-A3-55", whole=True)
def t_a3_55(ctx: Ctx):
    """Break-in, hang delay 500 ms, DUC-specific byte 59 (P-RF-4 simulated): packets in a gap that repeat byte 59 in
    force do not end the hang delay; a byte 59 change during an element is deferred, does not end it in the following
    gap and is applied at its end; a change in a gap ends it with reason 6; an Alex word change in a gap has no
    effect; a DUC0 outside the transmit ranges in a gap ends it with reason 4, LIMIT_TX_FREQ (A3.4d; spec ef61499)."""
    with Host(ctx.net) as h:
        p = Path(ctx, h, ddc=F14, cls=CLASS_CW, cw_opts=BREAK_IN)
        try:
            h.send(PORT_DUC, duc59(1, 500))
            p.o.idle(0.05)
            element(p)
            t0 = mark(ctx)
            for _ in range(3):  # DUC-specific packets repeating byte 59 in force, and keepalives, inside the gap
                h.send(PORT_DUC, duc59(1, 500))
                p.o.idle(0.08)
            ctx.eq("packets that repeat byte 59 in force: the hang delay goes on", p.at("key", 0, t0), None)
            alex(p)
            p.o.idle(0.08)
            ctx.eq("an Alex word change in the gap: no effect, the hang delay goes on", p.at("key", 0, t0), None)
            p.o.idle(0.6)  # the transmission ends
            # a change during an element: deferred, kept through the next gap, applied at the end
            t2 = mark(ctx)
            p.o.set(cwx=CWX | DOT)
            p.o.idle(0.06)
            h.send(PORT_DUC, duc59(5, 500))
            p.o.idle(0.01)
            p.o.set(cwx=0)
            p.o.idle(0.1)
            h.send(PORT_DUC, duc59(5, 500))  # the same value again in the gap
            p.o.idle(0.1)
            ctx.eq("byte 59 changed during an element: no unkey in the following gap", p.at("key", 0, t2), None)
            ctx.eq("and not applied while keyed", p.at("rx_att", 5, t2), None)
            p.o.idle(0.6)
            end, att = p.at("key", 0, t2), p.at("rx_att", 5, t2)
            ctx.check("applied at the end of the transmission", None not in (end, att) and att >= end,
                      f"unkey {end}, rx_att {att}")
            # a change in a gap: ends the hang delay, reason 6
            element(p)
            p.o.idle(0.08)
            t3 = mark(ctx)
            h.send(PORT_DUC, duc59(7, 500))
            p.o.idle(0.06)
            got = unkey_reason(h)
            ctx.eq("byte 59 changed in a gap: unkey reason 6", None if got is None else got[:2], (0, 6))
            ctx.check("at once", (p.at("key", 0, t3) or 1 << 60) - t3 < 20_000, f"{p.at('key', 0, t3)}")
            p.o.idle(0.1)
            element(p)
            p.o.idle(0.05)
            t1 = mark(ctx)
            p.o.set(duc0_hz=F_OUT)
            p.o.idle(0.05)
            got = unkey_reason(h)
            ctx.eq("a DUC0 outside the ranges in the gap: unkey reason 4, limit id 1 LIMIT_TX_FREQ", got, (0, 4, 1))
            ctx.check("at once (not at the hang delay's end)", (p.at("key", 0, t1) or 0) - t1 < 20_000,
                      f"{p.at('key', 0, t1)}")
        finally:
            p.stop()
            h.stop()


@test("T-A3-34")
def t_a3_34(ctx: Ctx):
    """CW break-in with element gaps shorter than the hang delay unkeys at the maximum continuous TX time; with gaps
    longer than the hang delay the timer restarts at every key (A3.4d). Run with LIMIT_TX_TIME 3000 ms (Table A3-2:
    the limit may be set stricter), not the built-in 5 min."""
    from .p2 import LIMIT_TX_TIME
    with Host(ctx.net) as h:
        p = Path(ctx, h, ddc=F14, cls=CLASS_CW, cw_opts=BREAK_IN)
        try:
            h.send(PORT_DUC, duc_specific(cw=BREAK_IN, speed=20, weight=50, hang=500))
            p.o.write([(LIMIT_TX_TIME, 3000)], 0.05)
            t0 = mark(ctx)
            for _ in range(40):  # 4 s of dots every 100 ms: one transmission
                element(p, 0.04)
                p.o.idle(0.06)
            key, end = p.at("key", 1, t0), p.at("key", 0, t0)
            got = unkey_reason(h)
            ctx.check("gaps shorter than the hang delay: unkeyed 3000-3010 ms after the key", None not in (key, end)
                      and 3_000_000 <= end - key <= 3_010_000, f"{(end - key) / 1000 if None not in (key, end) else None} ms")
            ctx.eq("reason 4, limit id 7 LIMIT_TX_TIME", None if got is None else got[1:], (4, 7))
            p.o.idle(0.6)
            t1 = mark(ctx)
            for _ in range(7):  # 4.2 s of dots every 600 ms: each a transmission of its own
                element(p, 0.04)
                p.o.idle(0.56)
            ends = [e for e in p.events() if e["kind"] == "key" and e["value"] == 0 and e["t_us"] >= t1]
            ctx.check("gaps longer than the hang delay: every transmission ends with its hang delay, the timer restarts "
                      "(no LIMIT_TX_TIME unkey)", len(ends) >= 6 and (unkey_reason(h) or (0, 0, 0))[1] == 1,
                      f"{len(ends)} ends, TX_STATE {unkey_reason(h)}")
        finally:
            p.o.write([(LIMIT_TX_TIME, 0)], 0.05)
            p.stop()
            h.stop()
    ctx.notes.append("run with LIMIT_TX_TIME 3000 ms (stricter, Table A3-2); the built-in 5 min is the same rule")


@test("T-A3-10", whole=True)
def t_a3_10(ctx: Ctx):
    """While keyed, an Alex word or step-attenuator change has no effect; with P-RF-4 simulated, a DUC-specific byte 59
    change applies only after the unkey; a register write that would switch an RF-path relay is rejected with KEYED;
    a controller ANT or ATU press is ignored and logged (A3.9; spec ef61499)."""
    from .t_b10_more import emu_limit
    emu_limit(ctx, "the RF path on emu-keys from rf.log (key, rf, tr, relay_word) and hw.trace (SEND: PC7, PF6, PH11); a band's relay state by its low-pass word learned unkeyed per tx_band entry (Path.learn), bands sharing a word a part (P-RF-1 pending); no RF measured")
    with Host(ctx.net) as h:
        p = Path(ctx, h, ddc=F14, duc=F14)
        p.unoffered("rx_att", "no RF-path change from the Alex word or the step attenuator (the RX attenuator half)")
        try:
            h.send(PORT_DUC, duc59(1, 0, cw=False))
            p.o.idle(0.05)
            p.o.set(ptt=True)
            p.o.idle(0.1)
            t0 = mark(ctx)
            alex(p)
            h.send(PORT_DUC, duc59(6, 0, cw=False))
            p.o.idle(0.1)
            ctx.eq("keyed: the Alex word change has no effect and byte 59 is deferred (still keyed, no RF-path event)",
                   ((tx_state(h) or 0) & 1, [e for e in p.events() if e["t_us"] >= t0
                                             and e["kind"] in RELAY_MOVES + ("rx_att",)]), (1, []))
            t1 = mark(ctx)
            p.o.set(ptt=False)
            p.o.idle(0.1)
            un, att = p.at("key", 0, t1), p.at("rx_att", 6, t1)
            ctx.check("byte 59 applied only after the unkey and RF gone", None not in (un, att)
                      and att >= un + t_rf_off_us(ctx) - TOL_US, f"unkey {un}, rx_att {att}")
        finally:
            p.o.set(ptt=False)
            p.o.idle(0.06)
            p.stop()
            h.stop()
    ctx.part("a register write that switches an RF-path relay: the antenna is read-only until P-ANT-1 and the ATU "
             "network is not addressable, so no such register exists yet")
    ctx.part("a controller ANT or ATU press (ctrl.set): not modelled")


@test("T-A3-25", whole=True)
def t_a3_25(ctx: Ctx):
    """While keyed, a retune inside one tx_band entry keeps the key and recalls no ATU state; no ATU state changes
    while keyed; a retune to another entry unkeys by the TX-frequency rule, reason 6. With finer segments (0103 point
    3), a recall would unkey with reason 6 before it: a part (0103, accepted 5 Dec 2026; A3.9; HIS-08; reference
    model: rf.log "atu_recall")."""
    from .t_atu import ATU_TUNE, atu_state
    from .t_m3_faults import wait_radio
    for f in ("rf.log", "atu.sim"):
        ctx.need(f)
    with Host(ctx.net) as h:
        p = Path(ctx, h, ddc=F7, duc=F14, cls=CLASS_CW)
        o = p.o
        try:
            ctx.fixture("atu.sim", result="tuned", after_ms=300)
            for f, wait in ((F14, 0.0), (F14B, 2.2)):  # two stored states in one tx_band entry
                wait_radio(o, wait)  # a start within 2 s of the last cycle's end is a no-op
                o.set(duc0_hz=f)
                o.idle(0.05)
                o.write([(ATU_TUNE, 1)])
                o.idle(0.5)
                if not ctx.eq(f"a tuned cycle at {f / 1e6:.1f} MHz (ATU_STATE 3)", atu_state(h), 3):
                    return
            o.set(duc0_hz=F14)
            o.idle(0.1)
            edge = mark(ctx)
            o.set(ptt=True)
            o.idle(0.1)
            ev = p.events()
            key = p.at("key", 1, edge)
            rec = [e for e in ev if e["kind"] == "atu_recall" and e["t_us"] >= edge]
            ctx.check("the key recalls the state stored for 14.2 MHz before it keys", key is not None and bool(rec)
                      and rec[0]["t_us"] < key, f"recall {rec[:1]}, key {key}")
            rt = mark(ctx)
            o.set(duc0_hz=F14B)  # inside the same TX state, another stored ATU state
            o.idle(0.15)
            ts = tx_state(h)
            # 0103 (accepted 5 Dec 2026): one tuned state per (tx_band entry, antenna), so 14.2 MHz and the retune share one:
            # there is no other state to recall, the key holds and nothing is recalled. A3.9's recall row
            # (reason 6) then has no case inside an entry (sent to spec, 2 Dec).
            ctx.eq("a retune inside the tx_band entry (one ATU state per entry and antenna, 0103): still keyed",
                   None if ts is None else ts & 1, 1)
            rec = [e for e in p.events() if e["kind"] == "atu_recall" and e["t_us"] >= rt]
            ctx.check("no recall at the retune (0103: the same state)", not rec, f"recalls {rec[:2]}")
            # spec (2 Dec, 0103 point 5): a change of entry while keyed unkeys by the TX-frequency rule, reason 6
            # (each entry its own RF-path state until P-RF-1), not 4 (that is only out of the ranges)
            o.set(duc0_hz=F21)
            o.idle(0.15)
            ts = tx_state(h)
            ctx.eq("a retune to another tx_band entry while keyed: unkeyed, reason 6 (the TX-frequency rule; 0103)",
                   None if ts is None else (ts & 1, ts >> 16 & 0xFF), (0, 6))
            ctx.part("a retune that would recall another ATU state unkeys with reason 6: no such retune inside a "
                     "tx_band entry under 0103 (one state per entry and antenna)")
        finally:
            ctx.fixture("atu.sim", result="tuned")
            o.set(ptt=False)
            o.idle(0.1)
            p.stop()
            h.stop()
    ctx.notes.append("one ATU state per tx_band entry and antenna (0103); finer segments wait for P-ATU-1")
