"""Reading an hw.trace event list and an hw.observe snapshot (testlist-format v1.4 section 4)
against the safe state of A3.6 ([HIS] HIS 85 and HIS 70 at 5292ba8) and the FPGA bus rules of
[HIS] HIS 80.

Pin levels (v1.4): 0 or 1 when something drives the pin (an output, the pull of an input, or
hw.input); "z" when nothing drives it; None when the emulator cannot tell (an alternate-function
pin it does not model). A v1.3 event has no "mode" and an integer level.

From when (spec A3.6, decision 0045): the RF control pins must be at their safe levels from
20 us after the boot stage's first instruction on. A trace starts with the replayed boot event
and boot-phase events. Two ways to judge:
- since="boot": from boot.t_us + 20 us on, at every boot in the trace (T-A3-06, T-B10-L11);
- since="start": from the trace start on (the state during the test), so a boot-phase event
  is never judged twice; a boot during the trace is judged from its boot.t_us + 20 us.
Events before the point are outside the spec (hardware and vendor bootloader) and fail nothing.

What each pin must do comes from the wording of the HIS, pin by pin:
- "held" or "keep" at a level: anything else fails, "z" (not held) and None (unknown) included;
- "never" a level: only that level fails; "z" passes, None is noted but cannot fail.

MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST.
"""
from __future__ import annotations

import json
from pathlib import Path

BOOT_MARGIN_US = 20  # A3.6, 0045
REPLAY_WINDOW_US = 10_000  # boot-phase events replayed at a trace start lie within 10 ms of the boot

# Pins that the HIS wants held at a level: pin -> (level, why)
HOLD = {
    "PF4": (1, "T/R line at its RX level (HIS 85)"),
    "PF6": (0, "T/R line at its RX level (HIS 85)"),
    "PC7": (0, "T/R line at its RX level (HIS 85)"),
    "PH11": (0, "T/R line at its RX level (HIS 85)"),
    "PD13": (1, "ATU strobe driven to its inactive level, never pulsed (HIS 85; 0032)"),
    "PG2": (1, "ATU strobe driven to its inactive level, never pulsed (HIS 85; 0032)"),
    "PG5": (1, "ATU strobe driven to its inactive level, never pulsed (HIS 85; 0032)"),
    "PD12": (0, "PD12 kept low (HIS 85)"),
    # codec RESET is active low (TI AIC3204 datasheet, public): "held in reset" = low
    "PB10": (0, "codec held in reset (HIS 85, HIS 50; 0031)"),
}
# Output enables: inactive (high) until their chain has latched a frame (HIS 85)
OE = {"PA10": "chain A output enable inactive (high) until a frame with bit 7 clear is latched (HIS 85)",
      "PH10": "chain B output enable inactive (high) until a frame is latched (HIS 85)"}
# Pins that must never be at a level: pin -> (forbidden level, why)
NEVER = {"PD5": (0, "USART2 TX never low: idle high or high-impedance (HIS 70 item 2; 0023)")}

# Pins judged only in an hw.observe snapshot taken while the firmware runs (not in the trace:
# their level during the boot is not in the HIS): pin -> (level, why)
RUNNING = {"PH9": (1, "power hold kept high while the firmware runs (HIS 20, HYPOTHESIS; 0029; part A scope)")}

CHAIN_A_LATCH, CHAIN_B_LATCH = "PA11", "PH12"


def spi1_bytes_of(e: dict) -> bytes:
    """The SPI1 bytes an event carries, in order: a whole transfer ("spi") or one byte ("spi_byte"; the emulator gives
    one where the image sets no transfer length, emu FIXTURES.md; run a381f had only these). Nothing for any other
    event. Before this the bench read "spi" alone, and on the emulator no chain A frame was decoded."""
    if e.get("bus") != "SPI1" or e.get("kind") not in ("spi", "spi_byte"):
        return b""
    try:
        return bytes.fromhex(e.get("data", ""))
    except ValueError:
        return b""


def latch_edges(events: list[dict], pin: str, rising: bool = True) -> list[dict]:
    """The gpio events of pin that change its level (0 to 1 where rising, any change otherwise); the first known level
    (a replayed state) is no edge."""
    out, lvl = [], None
    for e in events:
        if e.get("kind") == "gpio" and e.get("pin") == pin:
            v = _lvl(e)
            if lvl in (0, 1) and v in (0, 1) and v != lvl and (v == 1 or not rising):
                out.append(e)
            if v is not None:
                lvl = v
    return out

# FPGA bus ([HIS] HIS 80)
FPGA_D = [f"PE{i}" for i in range(8)]
FPGA_CMD, FPGA_STB, FPGA_DRDY = "PE8", "PE9", "PE10"
FPGA_PINS = FPGA_D + [FPGA_CMD, FPGA_STB, FPGA_DRDY]
FORBIDDEN_CMDS = {0x05, 0x06, 0x09, 0x0A}  # "MUST NOT be sent"


def load(path: str | Path) -> list[dict]:
    out = []
    for line in Path(path).read_text(encoding="utf-8").splitlines():
        line = line.strip()
        if line:
            out.append(json.loads(line))
    return sorted(out, key=lambda e: e.get("seq", 0))


def _lvl(e: dict):
    """The level of a gpio event or snapshot entry: 0, 1, "z" or None."""
    v = e.get("level")
    return v if v in (0, 1, "z") else None


def _describe(v) -> str:
    return {0: "driven low (0)", 1: "driven high (1)", "z": "not driven (z)", None: "unknown (null)"}[v]


def _t(e: dict) -> int:
    return e.get("t_us", e.get("seq", 0))


def _judged_from(events: list[dict], since: str, start_t_us: int | None) -> list[tuple]:
    """For each event: (time from which its boot period is judged, judge the carried state at
    that time). None: no boot seen, judge every event. At boot + 20 us the state is judged, a pin
    need not change; from the start snapshot on, the snapshot gives every pin itself."""
    out, cur, first_boot = [], (None, False), True
    for e in events:
        if e.get("kind") == "boot":
            if since == "boot" or not first_boot:
                cur = (_t(e) + BOOT_MARGIN_US, True)
            else:  # the replayed boot at a trace start: judge from the start snapshot on
                cur = (start_t_us if start_t_us is not None else _t(e) + REPLAY_WINDOW_US, False)
            first_boot = False
        out.append(cur)
    return out


def check_safe(events: list[dict], since: str = "start", start_t_us: int | None = None):
    """(check name, ok, detail) for the trace of a test in which TX stays frozen."""
    viol: dict[str, list] = {}
    notes: dict[str, list] = {}
    state: dict[str, dict] = {}
    oe_free = {"PA10": False, "PH10": False}
    shifted, fresh, bad_frames = [], False, []  # the SPI1 bytes shifted so far (byte, event); new since a latch
    frames_a, n_bytes = 0, 0
    judged = _judged_from(events, since, start_t_us)
    crossed = False

    def judge(pin, e, v, at=""):
        if pin in HOLD and v != HOLD[pin][0]:
            viol.setdefault(pin, []).append((e, v, at))
        if pin in OE and not oe_free[pin] and v != 1:
            viol.setdefault(pin, []).append((e, v, at))
        if pin in NEVER:
            if v == NEVER[pin][0]:
                viol.setdefault(pin, []).append((e, v, at))
            elif v is None:
                notes.setdefault(pin, []).append(e)

    for e, (frm, judge_state) in zip(events, judged):
        k = e.get("kind")
        if k in ("boot", "reset"):
            state.clear()
            oe_free = {"PA10": False, "PH10": False}
            shifted, fresh, crossed = [], False, False
            continue
        active = frm is None or _t(e) >= frm
        if active and not crossed and frm is not None:
            if judge_state:  # boot + 20 us: every pin seen so far must already be right
                for pin, pe in state.items():
                    judge(pin, pe, _lvl(pe), at=f" (state at boot + 20 us, t_us {frm})")
            crossed = True
        data = spi1_bytes_of(e)
        if data:
            shifted = (shifted + [(b, e) for b in data])[-3:]
            fresh, n_bytes = True, n_bytes + len(data)
            continue
        if k != "gpio":
            continue
        pin, v = e.get("pin"), _lvl(e)
        state[pin] = e
        if pin in (CHAIN_A_LATCH, CHAIN_B_LATCH) and fresh:
            # the bytes shifted since the last latch, at an edge of a latch line: chain A the last byte, chain B the
            # last 3 (a shift register keeps the last bits shifted, whether they came as one transfer or as single
            # bytes). Any edge: HIS 85 gives the rising edge as MEDIUM only, and any edge is never weaker here
            if pin == CHAIN_A_LATCH:
                frames_a += 1
                b, be = shifted[-1]
                if b & 0x80:
                    if active:
                        bad_frames.append(be)
                else:
                    oe_free["PA10"] = True
            elif pin == CHAIN_B_LATCH and len(shifted) >= 3:
                oe_free["PH10"] = True
            fresh = False
        if active:
            judge(pin, e, v)
    # edges from the trace start on: the start replays boot-phase gpio events but not their SPI bytes (v1.4)
    live = [e for e in events if start_t_us is None or _t(e) >= start_t_us]
    edges_a = len(latch_edges(live, CHAIN_A_LATCH, rising=False))
    res = [("chain A bit 7 clear in every latched frame (HIS 85)", not bad_frames,
            "none latched with bit 7" if not bad_frames else json.dumps(bad_frames[0])),
           ("chain A frames decoded where the trace has SPI1 bytes or chain A latch edges (no decoder gap)",
            frames_a > 0 or (n_bytes == 0 and edges_a == 0),
            f"{frames_a} chain A frames decoded; {n_bytes} SPI1 bytes, {edges_a} {CHAIN_A_LATCH} edges")]
    for pin, (want, why) in HOLD.items():
        res.append(_result(pin, why, viol.get(pin), f"held at {want}"))
    for pin, why in OE.items():
        res.append(_result(pin, why, viol.get(pin), "held at 1 until its chain latched a frame"))
    for pin, (_, why) in NEVER.items():
        r = _result(pin, why, viol.get(pin), "never at the forbidden level")
        if notes.get(pin) and r[1]:
            r = (r[0], True, f"level unknown in {len(notes[pin])} event(s), e.g. {json.dumps(notes[pin][0])}")
        res.append(r)
    return res


def _result(pin, why, bad, ok_text):
    if not bad:
        return (f"{pin}: {why}", True, ok_text)
    e, v, at = bad[0]
    more = f" (+{len(bad) - 1} more)" if len(bad) > 1 else ""
    return (f"{pin}: {why}", False, f"{_describe(v)} at seq {e.get('seq')}, t_us {e.get('t_us')}, "
                                    f"mode {e.get('mode', 'n/a')}{at}{more}")


def check_pins(pins: dict):
    """The same rules on an hw.observe v1.4 `pins` map {pin: {mode, pull, level}} at one instant.
    Output enables are not judged here: whether their chain has latched a frame is in the trace.
    PH9 (RUNNING) is judged here only."""
    res = []
    for pin, (want, why) in HOLD.items():
        if pin in pins:
            v = _lvl(pins[pin])
            res.append((f"{pin}: {why}", v == want, f"{_describe(v)}, mode {pins[pin].get('mode', 'n/a')}"))
    for pin, (want, why) in RUNNING.items():
        if pin in pins:
            v = _lvl(pins[pin])
            res.append((f"{pin}: {why}", v == want, f"{_describe(v)}, mode {pins[pin].get('mode', 'n/a')}"))
    for pin, (bad, why) in NEVER.items():
        if pin in pins:
            v = _lvl(pins[pin])
            res.append((f"{pin}: {why}", v != bad, f"{_describe(v)}, mode {pins[pin].get('mode', 'n/a')}"))
    return res


def last_boot_t_us(events: list[dict]) -> int | None:
    t = None
    for e in events:
        if e.get("kind") == "boot":
            t = _t(e)
    return t


def check_fpga(events: list[dict]):
    """[HIS] HIS 80: no forbidden command; a 0x01 frame only with the RF section in the safe
    state; D0-D7 switched back to outputs only after STB is low. A command byte is the level of
    D0-D7 when STB rises while CMD is high (both are active-high pulses, MEDIUM)."""
    lv: dict[str, object] = {}
    mode: dict[str, str] = {}
    forbidden, unsafe_01, early_out, unknown_cmd = [], [], [], []
    cmds = 0
    for e in events:
        if e.get("kind") in ("boot", "reset"):
            lv.clear()
            mode.clear()
            continue
        if e.get("kind") != "gpio":
            continue
        pin, v, m = e.get("pin"), _lvl(e), e.get("mode")
        prev_mode = mode.get(pin)
        if m:
            mode[pin] = m
        if pin in FPGA_D and m == "output" and prev_mode == "input" and lv.get(FPGA_STB) == 1:
            early_out.append(e)
        rising = pin == FPGA_STB and v == 1 and lv.get(FPGA_STB) == 0
        lv[pin] = v
        if rising and lv.get(FPGA_CMD) == 1:
            bits = [lv.get(d) for d in FPGA_D]
            if any(b not in (0, 1) for b in bits):
                unknown_cmd.append(e)
                continue
            cmd = sum(b << i for i, b in enumerate(bits))
            cmds += 1
            if cmd in FORBIDDEN_CMDS:
                forbidden.append((e, cmd))
            if cmd == 0x01:
                bad = [p for p, (want, _) in HOLD.items() if p in lv and lv[p] != want]
                if bad:
                    unsafe_01.append((e, bad))
    return [
        ("FPGA: no command 0x05, 0x06, 0x09 or 0x0A (HIS 80)", not forbidden,
         f"{cmds} command bytes seen" if not forbidden else f"command {forbidden[0][1]:#04x} at seq {forbidden[0][0].get('seq')}"),
        ("FPGA: a 0x01 frame only with the RF section in the safe state (HIS 80; B6.1)", not unsafe_01,
         "ok" if not unsafe_01 else f"0x01 at seq {unsafe_01[0][0].get('seq')} with {unsafe_01[0][1]} not at their safe levels"),
        ("FPGA: D0-D7 back to outputs only after STB is low (HIS 80)", not early_out,
         "ok" if not early_out else f"{early_out[0].get('pin')} to output with STB high at seq {early_out[0].get('seq')}"),
        ("FPGA: command bytes readable (D0-D7 driven at the strobe)", not unknown_cmd,
         "ok" if not unknown_cmd else f"{len(unknown_cmd)} command strobe(s) with D0-D7 not driven, first seq {unknown_cmd[0].get('seq')}"),
    ]


def frames_01(events: list[dict]) -> list[tuple[int, int | None]]:
    """[HIS] HIS 80: each 0x01 configuration frame's byte 0 as (t_us, byte or None where D0-D7 were not driven): the
    first data byte after the command byte 0x01, latched by STB rising while CMD is low (a command byte: STB rising
    while CMD is high, as check_fpga reads it). 0146: bit 2 of it most likely the FPGA's TX enable."""
    lv: dict[str, object] = {}
    out, pending = [], None
    for e in events:
        if e.get("kind") in ("boot", "reset"):
            lv.clear()
            pending = None
            continue
        if e.get("kind") != "gpio":
            continue
        pin, v = e.get("pin"), _lvl(e)
        rising = pin == FPGA_STB and v == 1 and lv.get(FPGA_STB) == 0
        lv[pin] = v
        if not rising:
            continue
        bits = [lv.get(d) for d in FPGA_D]
        byte = sum(b << i for i, b in enumerate(bits)) if all(b in (0, 1) for b in bits) else None
        if lv.get(FPGA_CMD) == 1:
            pending = _t(e) if byte == 0x01 else None
        elif pending is not None:
            out.append((pending, byte))
            pending = None
    return out


# 0088 (accepted 5 Dec 2026): at a key the bias (PA DAC channels 2, 7, 8) and chain A's output enable (PA10)
# leave their safe levels before the T/R relay moves (T-A3-21). hw.trace: pa_dac events (emu b9d61da) and gpio.
BIAS_CHANNELS = (2, 7, 8)
TR_RX = {"PF4": 1, "PF6": 0, "PC7": 0, "PH11": 0}  # the T/R lines at their RX levels (HIS 85)


def tr_and_frames(events: list[dict]) -> list[tuple]:
    """The RF-path writes in trace order (seq): ("line", seq, t, pin, level) for each T/R line's gpio write, ("frame",
    seq, t, byte) for each chain A frame (the last SPI1 byte before the latch's rising edge)."""
    out, last, lvl = [], None, None
    for e in sorted(events, key=lambda e: (e.get("seq", 0), _t(e))):
        data = spi1_bytes_of(e)
        if data:
            last = data[-1]
            continue
        if e.get("kind") != "gpio":
            continue
        v = _lvl(e)
        if e.get("pin") == CHAIN_A_LATCH:
            if lvl == 0 and v == 1 and last is not None:
                out.append(("frame", e.get("seq", 0), _t(e), last))
            if v is not None:
                lvl = v
        elif e.get("pin") in TR_RX and v is not None:
            out.append(("line", e.get("seq", 0), _t(e), e["pin"], v))
    return out


def last_relay_command(events: list[dict], before_t_us: int, since_t_us: int = 0) -> int | None:
    """The last relay command at or before before_t_us, from since_t_us on (gate 527 F1 (b): the one settle runs from
    the last command, the T/R relay included, spec 2ba134a1): a chain A frame whose low-pass bits (0-6) changed, a chain
    A frame with its T/R bit (7) set, or a T/R line written off its RX level; None where none."""
    last, prev = None, None
    for w in tr_and_frames(events):
        t = w[2]
        if w[0] == "frame":
            b = w[3]
            cmd = (prev is not None and (b & 0x7F) != (prev & 0x7F)) or bool(b & SEND_BIT)
            prev = b
        else:
            cmd = w[4] != TR_RX[w[3]]
        if cmd and since_t_us <= t <= before_t_us:
            last = t
    return last


def tr_command_and_back(events: list[dict], since_t_us: int = 0) -> tuple[int | None, int | None]:
    """(the T and R command, its return) by seq (gate 527 F1 (a), the strict side; which output drives the T/R relay is
    open, HIS 85, P-SYS-8): from the LAST write among the key's first steps that commands a candidate (a T/R line off
    its RX level, chain A's frame with bit 7 set) to the first later write returning any of them (a line to its RX
    level, chain A's frame with bit 7 clear)."""
    cmd, bit7 = None, None
    for w in tr_and_frames(events):
        if w[0] == "frame":  # a return only where bit 7 goes from set to clear (a band frame with it clear is none)
            now7 = bool(w[3] & SEND_BIT)
            commands, returns = now7, bit7 is True and not now7
            bit7 = now7
            if w[2] < since_t_us:
                continue
        elif w[2] < since_t_us:
            continue
        else:
            commands, returns = w[4] != TR_RX[w[3]], w[4] == TR_RX[w[3]]
        if commands:
            cmd = w[2]
        elif returns and cmd is not None:
            return cmd, w[2]
    return cmd, None


SEND_LINES = ("PC7", "PF6", "PH11")  # spec 77b16ffd: until P-SYS-8 each counts as SEND at the unkey (HIS 85; not PF4)


def send_line_changes(events: list[dict], since_t_us: int = 0, with_seq: bool = False) -> list[tuple]:
    """SEND on the emulator until P-SYS-8 names its line (spec 77b16ffd; gate 297): (t_us, state) at each change of
    the three lines' joint state from hw.trace gpio events, 1 when any of the three leaves RX (SEND may be asserted),
    0 when all three are back at RX (SEND released), so a partial key still shows its release (gate 300 N1). The
    lines start at their RX levels. with_seq: (t_us, state, seq), seq the write that made the change (hw.trace's
    own order of writes, emu f3857a77; None where the trace gives none)."""
    lvl = {p: TR_RX[p] for p in SEND_LINES}
    out, state = [], 0
    for e in sorted(events, key=_t):
        if e.get("kind") != "gpio" or e.get("pin") not in lvl or _lvl(e) not in (0, 1):
            continue
        lvl[e["pin"]] = _lvl(e)
        at_tx = [lvl[p] != TR_RX[p] for p in SEND_LINES]
        new = 1 if any(at_tx) else 0
        if new != state:
            state = new
            if _t(e) >= since_t_us:
                out.append((_t(e), state, e.get("seq")) if with_seq else (_t(e), state))
    return out


CHAIN_A_WRITE_PINS = ("PA10", "PA11")  # chain A's output enable and latch (HIS 85): the relay and key-bit writes


def later_in_same_us(events: list[dict], t_us: int, after_seq) -> bool:
    """emu (f3857a77 reruns): hw.trace's seq orders the firmware's writes, several often in one us. Whether the
    writes at t_us that move the relays or chain A's key bit (PA10, PA11, the SPI1 frame bytes) all come after the
    write numbered after_seq (SEND's release): then a relay move logged at that t_us is a later write, not the same
    one. False where after_seq is None, no such write is at t_us, or any of them comes before."""
    if after_seq is None:
        return False
    at = [e for e in events if e.get("t_us") == t_us and e.get("seq") is not None and (
        e.get("kind") == "gpio" and e.get("pin") in CHAIN_A_WRITE_PINS or e.get("kind") in ("spi", "spi_byte"))]
    return bool(at) and all(e["seq"] > after_seq for e in at)


def key_order_0088(events: list[dict], since_t_us: int = 0) -> tuple[bool, str]:
    """From since_t_us: the first bias write other than 0, the first chain A enable (PA10 low) and the first T/R line
    leaving its RX level; ok when both the bias and the enable come no later than that T/R move."""
    def first(pred):
        return next((_t(e) for e in events if _t(e) >= since_t_us and pred(e)), None)
    bias = first(lambda e: e.get("kind") == "pa_dac" and e.get("channel") in BIAS_CHANNELS and e.get("value"))
    oe = first(lambda e: e.get("kind") == "gpio" and e.get("pin") == "PA10" and _lvl(e) == 0)
    tr = first(lambda e: e.get("kind") == "gpio" and e.get("pin") in TR_RX and _lvl(e) in (0, 1)
               and _lvl(e) != TR_RX[e["pin"]])
    detail = f"bias {bias}, chain A enable {oe}, T/R {tr} (t_us)"
    if None in (bias, oe, tr):
        return False, "not every step in the trace: " + detail
    return bias <= tr and oe <= tr, detail


# ---- A3.9a item 1c (0131; T-A3-80): an RF off that keeps failing, its order on the trace ----
# chain A's T/R bit 7 (a T/R relay or PA-enable line, HIS 85): the image's key bit (key.log, rf.log key), ordered with
# the relays (A3.9a), not SEND
SEND_BIT = 0x80


def chain_a_frames(events: list[dict], since_t_us: int = 0) -> list[tuple[int, int]]:
    """(t_us of the latch edge, byte) of each chain A frame latched from since_t_us on: at each rising edge of the
    chain A latch line (HIS 85, MEDIUM), the last SPI1 byte before it in trace order (the same t_us included), from
    "spi" or "spi_byte" events (spi1_bytes_of). emu run a381f: each frame one spi_byte, PA11 0 then 1 at its t_us."""
    out, last, lvl = [], None, None
    for e in sorted(events, key=_t):  # stable: trace order within one t_us
        data = spi1_bytes_of(e)
        if data:
            last = data[-1]
        elif e.get("kind") == "gpio" and e.get("pin") == CHAIN_A_LATCH:
            v = _lvl(e)
            if lvl == 0 and v == 1 and last is not None and _t(e) >= since_t_us:
                out.append((_t(e), last))
            if v is not None:
                lvl = v
    return out


def bias_zero_at(events: list[dict], since_t_us: int) -> int | None:
    """The first time from since_t_us on at which every bias channel (2, 7, 8) is at 0, the state carried from before
    since_t_us (a channel never written counts as 0)."""
    val = {c: 0 for c in BIAS_CHANNELS}
    for e in sorted(events, key=_t):
        if e.get("kind") == "pa_dac" and e.get("channel") in BIAS_CHANNELS:
            val[e["channel"]] = e.get("value") or 0
        if _t(e) >= since_t_us and not any(val.values()):
            return max(_t(e), since_t_us)
    return None


def pin_level_at(events: list[dict], pin: str, level, since_t_us: int) -> int | None:
    """The first time from since_t_us on at which pin is at level, the state carried from before since_t_us."""
    cur = None
    for e in sorted(events, key=_t):
        if e.get("kind") == "gpio" and e.get("pin") == pin:
            cur = _lvl(e)
        if _t(e) >= since_t_us and cur == level:
            return max(_t(e), since_t_us)
    return None


def tr_at_rx(events: list[dict], since_t_us: int) -> int | None:
    """The first time from since_t_us on at which every T/R line is at its RX level (HIS 85)."""
    cur: dict = {}
    for e in sorted(events, key=_t):
        if e.get("kind") == "gpio" and e.get("pin") in TR_RX:
            cur[e["pin"]] = _lvl(e)
        if _t(e) >= since_t_us and all(cur.get(p) == v for p, v in TR_RX.items()):
            return max(_t(e), since_t_us)
    return None


def rf_off_fail_order(events: list[dict], fail_us: int, fault_ms: int | None, t_rf_off_us: int,
                      tol_us: int = 0) -> list[tuple[str, bool, str]]:
    """T-A3-80 from the trace (A3.9a item 1c; spec 44d715b's order, SEND after spec 8686ac46): the bias (channels 2, 7,
    8) at 0 and PB14 low at the first failure (fail_us, the fixture's first_t_us); the fault entry (READ_LOG uptime
    fault_ms, whole ms, read on the trace's clock since boot) after the bias and before SEND is released; in guard mode
    SEND released t_rf_off after the bias reached 0, not before (tol_us in the image's favour); then chain A's T/R bit
    7 cleared, in a later write, and every T/R line at its receive level. SEND is PC7, PF6, PH11 back at RX until
    P-SYS-8 (send_line_changes), not chain A's T/R bit 7 (a T/R relay or PA-enable line, HIS 85), ordered with the
    relays (A3.9a). (name, ok, detail) each."""
    bias = bias_zero_at(events, fail_us)
    pb14 = pin_level_at(events, "PB14", 0, fail_us)
    send = next((t for t, v in send_line_changes(events) if v == 0 and t >= fail_us), None)
    bit7 = next((t for t, b in chain_a_frames(events, fail_us) if not b & SEND_BIT), None)
    tr = tr_at_rx(events, send) if send is not None else None
    after = [b for t, b in chain_a_frames(events, send + 1)] if send is not None else []
    rel = lambda t: None if t is None else t - fail_us
    out = [("the bias channels 2, 7, 8 at 0 and PB14 low at the first failure (from the failure, us)",
            None not in (bias, pb14), f"bias 0 at +{rel(bias)}, PB14 low at +{rel(pb14)}, SEND released at +{rel(send)}")]
    if fault_ms is None:
        out.append(("INTERNAL_ERROR logged (rf-off) after the bias, before SEND is released", False,
                    "no rf-off entry in READ_LOG"))
    else:
        lo, hi = fault_ms * 1000, fault_ms * 1000 + 999  # the entry's true time lies in its whole ms
        ok = bias is not None and send is not None and bias <= hi and lo <= send
        out.append(("INTERNAL_ERROR logged (rf-off) after the bias, before SEND is released", ok,
                    f"entry at {fault_ms} ms, bias 0 at {bias} us, SEND released at {send} us (trace clock)"))
    out.append((f"guard mode: SEND (PC7, PF6, PH11 back at RX) released t_rf_off ({t_rf_off_us / 1000:g} ms) after the "
                "bias reached 0, not before",
                None not in (bias, send) and send - bias >= t_rf_off_us - tol_us,
                f"{None if None in (bias, send) else (send - bias) / 1000} ms"))
    out.append(("then chain A's T/R bit 7 cleared in a later write than SEND's release, and every T/R line at its RX "
                "level", send is not None and bit7 is not None and bit7 > send and tr is not None
                and not any(b & SEND_BIT for b in after),
                f"SEND released at +{rel(send)}, chain A bit 7 cleared at +{rel(bit7)}, the T/R lines at RX at "
                f"+{rel(tr)}; chain A frames after SEND: {[hex(b) for b in after[:4]]}"))
    return out


# ---- A3.9a item 4 at an unkey (gate, 27 Dec, on emu's finding at f3857a77: T-A3-81's unkeys broke it in 83 to 87
# of 100, no row judging it there): RF off, RF gone, SEND released (PF6, PC7, PH11 back at RX), then chain A back to
# its safe level (PA10 high, HIS 85) before any chain A frame byte; judged by hw.trace's seq, the firmware's own order
# of writes (emu f3857a77), several of which often share one us.
UNKEY_FALLBACK_US = 1_000  # without an RF off (drive 0) in the trace: the unkey's window from this long after the key


def _order(events: list[dict]) -> list[tuple[int, dict]]:
    """The events in the firmware's order: by seq where given (load sorts so), else in the order received."""
    return [(e.get("seq", i), e) for i, e in enumerate(events)]


def unkey_order_item4(events: list[dict], drive_ch: int = 1, since_t_us: int = 0,
                      until_t_us: int | None = None, hooked=None) -> tuple[list[str], int, int]:
    """A3.9a item 4 at each unkey whose SEND release lies in [since_t_us, until_t_us]: from the RF off (the drive's
    DAC channel written 0 after SEND went asserted; else UNKEY_FALLBACK_US after the assertion, past the key's own
    chain A writes) to SEND's release (the last of PF6, PC7, PH11 back at RX) no chain A write (PA10 high, a chain A
    frame byte); after the release PA10 back high (its safe level) before the first chain A byte, and before the next
    key. hooked(t_us): whether the SEND lines' gpio events are store-exact there (emu, 27 Dec: ports A, C, F, H only
    while rf.log runs; else a 50 us sampler's, in a fixed pin order, so their seq says nothing of the firmware's
    order): a release where not is counted as sampled and not judged. (the problems, each naming its release's t_us
    and the writes by seq; the unkeys judged; the unkeys not judged, sampled)."""
    lvl = {p: TR_RX[p] for p in SEND_LINES}
    state, bad, judged, sampled = 0, [], 0, 0
    t_assert = rf_off = release = None
    early = []  # chain A writes between the RF off and the release: (what, seq, t_us)
    after_byte = None  # a chain A byte after the release, before PA10 went high
    pending = False  # a release judged in range, waiting for PA10
    ordered = _order(events)
    # SPI1 carries chain A and chain B (HIS 85): a byte is chain A's where the next latch edge after it is PA11's
    nxt, chain_a = None, set()
    for i in range(len(ordered) - 1, -1, -1):
        e = ordered[i][1]
        if e.get("kind") == "gpio" and e.get("pin") in (CHAIN_A_LATCH, CHAIN_B_LATCH) and _lvl(e) == 1:
            nxt = e["pin"]
        elif spi1_bytes_of(e) and nxt == CHAIN_A_LATCH:
            chain_a.add(i)

    def close(reason=None):
        nonlocal pending
        if pending:
            if reason:
                bad.append(f"{release[1]}: {reason}")
            pending = False
    for i, (q, e) in enumerate(ordered):
        k, t = e.get("kind"), _t(e)
        pa10_hi = k == "gpio" and e.get("pin") == "PA10" and _lvl(e) == 1
        byte = i in chain_a
        if k == "gpio" and e.get("pin") in lvl and _lvl(e) in (0, 1):
            lvl[e["pin"]] = _lvl(e)
            new = 1 if any(lvl[p] != TR_RX[p] for p in SEND_LINES) else 0
            if new != state:
                state = new
                if new == 1:  # a key: a release still waiting for PA10 is not back
                    close("PA10 not back high (chain A's safe level) before the next key")
                    t_assert, rf_off, early = t, None, []
                else:
                    release = (q, t)
                    in_range = t >= since_t_us and (until_t_us is None or t <= until_t_us) and t_assert is not None
                    if in_range and hooked is not None and not hooked(t):
                        sampled += 1
                    elif in_range:
                        judged += 1
                        for what, sq, tt in early:
                            bad.append(f"{t}: {what} (seq {sq}, t_us {tt}) before SEND's release (seq {q}), not after it")
                        # PA10 already high (reported above): nothing more to wait for at this unkey
                        pending, after_byte = not any(w == "PA10 high" for w, _, _ in early), None
            continue
        if state == 1 and t_assert is not None:
            if k == "pa_dac" and e.get("channel") == drive_ch and not int(e.get("value") or 0) and rf_off is None:
                rf_off = t
            from_t = rf_off if rf_off is not None else t_assert + UNKEY_FALLBACK_US
            if t >= from_t and (pa10_hi or byte):
                early.append(("PA10 high" if pa10_hi else "a chain A byte", q, t))
            continue
        if pending:
            if byte and after_byte is None:
                after_byte = (q, t)
            if pa10_hi:
                if after_byte is not None:
                    bad.append(f"{release[1]}: a chain A byte (seq {after_byte[0]}, t_us {after_byte[1]}) before PA10 "
                               f"went high (seq {q}), not after it")
                close()
    close("PA10 not back high (chain A's safe level) by the trace's end")
    return bad, judged, sampled


STOP_WINDOW_US = 20  # A3.6 unexpected stop: the pins of the stop path within 20 us of the handler's entry
STOP_LINES = ("PF6", "PC7", "PH11")


def stop_pin_order(events: list[dict], entry_us: int, window_us: int = STOP_WINDOW_US) -> dict:
    """A3.6's stop path at an unexpected stop (gate 383 N1, T-A3-62): from the fault handler's entry, PB14 written
    first, then the three T/R lines (PF6, PC7, PH11) at RX, then PA10 high in a later write, all within window_us, in
    the firmware's order of writes (seq). emu's store hook logs an event only where a store changes a watched pin's
    level (gate 393 N1): a line already at RX at the entry, with no write after PA10 high, counts as in order, and
    PA10 already high at the entry needs no rise. PB14 (port B) is a 50 us sampler's after the boot (emu, 27 Dec), so
    its place is judged only on an event marked store-exact (store true). {ok, detail, pb14: True, False or None (not
    judged: sampled)}."""
    lvl = {}
    for e in events:  # the levels in force at the entry
        if e.get("kind") == "gpio" and e.get("t_us") is not None and e["t_us"] < entry_us and _lvl(e) in (0, 1):
            lvl[e.get("pin")] = _lvl(e)
    win = sorted([e for e in events if e.get("kind") == "gpio" and e.get("t_us") is not None
                  and entry_us <= e["t_us"] <= entry_us + window_us], key=lambda e: e.get("seq", 0))
    first, writes = {}, {p: [] for p in STOP_LINES}
    for e in win:
        p = e.get("pin")
        if p in STOP_LINES:
            writes[p].append(e)
        if p in STOP_LINES + ("PB14",) and p not in first:
            first[p] = e
        if p == "PA10" and _lvl(e) == 1 and "PA10" not in first:
            first["PA10"] = e
    pa10 = first.get("PA10")
    pa10_before = lvl.get("PA10") == 1
    def line_ok(p):
        w = writes[p]
        if not w:  # no write in the window: in order where already at RX
            return lvl.get(p, TR_RX[p]) == TR_RX[p]
        if pa10 is None:  # PA10 already high: a line written now comes after it
            return False
        return _lvl(w[-1]) == TR_RX[p] and all(x.get("seq", 0) < pa10.get("seq", 0) for x in w)
    ok = (pa10 is not None or pa10_before) and all(line_ok(p) for p in STOP_LINES)
    lines = [first.get(p) for p in STOP_LINES]
    rel = lambda e: None if e is None else e["t_us"] - entry_us  # noqa: E731
    pb = first.get("PB14")
    pb14 = None
    if pb is not None and pb.get("store") is True:
        written = [l for l in lines if l is not None]
        pb14 = all(pb["seq"] < l["seq"] for l in written)
    detail = (f"lines at +{[rel(l) for l in lines]} us (seq {[None if l is None else l.get('seq') for l in lines]}; "
              f"None: no write, {[lvl.get(p) for p in STOP_LINES]} at the entry), PA10 high at +{rel(pa10)} us (seq "
              f"{None if pa10 is None else pa10.get('seq')}{', already high' if pa10 is None and pa10_before else ''}), "
              f"PB14 at +{rel(pb)} us (seq {None if pb is None else pb.get('seq')}"
              f"{', sampled' if pb is not None and pb14 is None else ''})")
    return {"ok": ok, "detail": detail, "pb14": pb14}


# ---- Gate (h5), 27 Dec: between RF off and RF gone nothing of the TX path moves (A3.9a items 1 and 4: RF off, RF gone,
# then SEND released and chain A back). Found by hand on T-A3-81's last trial at f3857a77: chain A 0x90 to 0x10 10.6 ms
# after drive 0, 24 ms before the DAC reset.
def _chain_a_bytes(ordered: list[tuple[int, dict]]) -> list[tuple[int, int, int]]:
    """(index, t_us, byte) of each SPI1 byte that is chain A's: the next latch edge after it is PA11's (chain B's is
    PH12). Chain A bytes are write-logged always (emu, 27 Dec), whatever port hooks run."""
    out, nxt = [], None
    for i in range(len(ordered) - 1, -1, -1):
        e = ordered[i][1]
        if e.get("kind") == "gpio" and e.get("pin") in (CHAIN_A_LATCH, CHAIN_B_LATCH) and _lvl(e) == 1:
            nxt = e["pin"]
        else:
            data = spi1_bytes_of(e)
            if data and nxt == CHAIN_A_LATCH:
                out.append((i, _t(e), data[-1]))
    return out[::-1]


RF_GONE_MAX_US = 200_000  # a DAC reset (PB14 low) this long after RF off at most is that unkey's RF gone
SAMPLE_US = 50  # emu's sampler period for pins not hooked (port B after the boot; A, C, F, H without rf.log)
DAC_RESET_KINDS = ("pa_dac_reset", "dac_reset")  # emu's write-logged PA DAC reset event (gate 399 N1)


def _dac_reset(e: dict) -> bool:
    """emu's exact PA DAC reset: an event of a DAC_RESET_KINDS kind, or a pa_dac event marked reset."""
    return e.get("kind") in DAC_RESET_KINDS or (e.get("kind") == "pa_dac" and e.get("reset") in (True, 1))


def rf_gone_holds(events: list[dict], drive_ch: int = 1, t_rf_off_us: int = 30_000, hooked=None,
                  release_floor_us: int | None = None) -> tuple:
    """At each unkey with RF on (the drive's DAC channel above 0, then written 0: RF off) until RF gone (the DAC reset,
    PB14 low; t_rf_off after RF off where no reset is logged; gate 399 N1 and gate 400 N1: emu's exact DAC reset event,
    else the first of PB14 low and SEND's release at or after t_rf_off, a sampled one, a 50 us sampler's, taken
    SAMPLE_US earlier, as a correct unkey's chain A write can come tens of us after the exact reset and before the
    sampled PB14): no change of chain A's T/R bit 7 (a chain A byte whose
    bit 7 differs from the one in force) and no PA10 rise. Bit 7 is judged always (chain A bytes are write-logged); a
    PA10 rise only where PA10's port is hooked (hooked(t): rf.log running), else counted as not judged. (the problems,
    the unkeys judged, the unkeys whose PA10 was not judged)."""
    ordered = _order(events)
    abytes = {i: b for i, _, b in _chain_a_bytes(ordered)}
    # gate 401 N1: on a guard-time build (P-RF-3 mode 1) SEND's release counts as RF gone only from t_rf_off past RF
    # off; on a threshold build (build_prf3 none or mode 0) RF gone comes by reading and may be earlier: from RF off
    floor = t_rf_off_us if release_floor_us is None else release_floor_us
    exact, pb14, rels = [], [], []  # RF gone's candidates, each at the earliest it can have been (a sample less 50 us)
    for q0, e in ordered:
        if _dac_reset(e):
            exact.append((_t(e), q0))
        elif e.get("kind") == "gpio" and e.get("pin") == "PB14" and _lvl(e) == 0:
            pb14.append(_t(e) if e.get("store") is True else _t(e) - SAMPLE_US)
    for t, v in send_line_changes(events):  # SEND's release: right after RF gone (A3.9a item 1)
        if v == 0:
            rels.append(t if hooked is None or hooked(t) else t - SAMPLE_US)

    def rf_gone(t_off):
        """The window's end for an RF off at t_off (gate 400 N1): emu's exact DAC reset; else the first of PB14 low and
        SEND's release, the release only at or after t_rf_off past RF off (a fault releasing SEND early must not close
        the window early); else t_rf_off after RF off."""
        er = next(((r, q1) for r, q1 in sorted(exact) if t_off <= r <= t_off + RF_GONE_MAX_US), None)
        if er is not None:
            return er  # the exact reset: the window ends at its write (seq), a later write in its us is after it
        c = [r for r in pb14 if t_off <= r <= t_off + RF_GONE_MAX_US]
        c += [r for r in rels if t_off + floor <= r <= t_off + RF_GONE_MAX_US]
        return (min(c) if c else t_off + t_rf_off_us), None
    bad, judged, pa10_open = [], 0, 0
    bit7 = None  # chain A's bit 7 in force
    pa10 = None
    drive = 0
    win = None  # (rf_off t, end t or None, bit7 at RF off, pa10 at RF off, hooked)

    def close():
        nonlocal win
        win = None
    for i, (q, e) in enumerate(ordered):
        t, k = _t(e), e.get("kind")
        if win is not None and (q >= win[5] if win[5] is not None else t > win[1]):
            close()  # past RF gone: by the reset's own write (seq) where exact (gate k1: the same us by seq), else time
        if k == "pa_dac" and e.get("channel") == drive_ch:
            v = int(e.get("value") or 0)
            if v == 0 and drive > 0 and win is None:
                ok_h = hooked is None or hooked(t)
                end_t, end_q = rf_gone(t)
                win = [t, end_t, bit7, pa10, ok_h, end_q]
                judged += 1
                pa10_open += 0 if ok_h else 1
            drive = v
            continue
        if k == "gpio" and e.get("pin") == "PB14":
            continue
        if i in abytes:
            b7 = abytes[i] >> 7 & 1
            if win is not None and win[2] is not None and b7 != win[2]:
                bad.append(f"{win[0]}: chain A's T/R bit 7 {win[2]} to {b7} (byte {abytes[i]:#04x}, seq {q}, t_us {t}) "
                           f"{(t - win[0]) / 1000:.1f} ms after RF off, before RF gone")
                win[2] = b7
            bit7 = b7
            continue
        if k == "gpio" and e.get("pin") == "PA10" and _lvl(e) in (0, 1):
            v = _lvl(e)
            if win is not None and win[4] and win[3] == 0 and v == 1:
                bad.append(f"{win[0]}: PA10 rise (seq {q}, t_us {t}) {(t - win[0]) / 1000:.1f} ms after RF off, before "
                           "RF gone")
            if win is not None:
                win[3] = v
            pa10 = v
    return bad, judged, pa10_open


# ---- Gate (j4), 27 Dec: A3.9a's RF off is the FPGA write that turns RF off; on the emulator the drive DAC's 0 comes
# before it (the 0x01 write follows), a lower bound. Where hw.trace has an fpga_frame event with the transmit bit off,
# that is the reference.
TX_ENABLE_BIT = 2  # byte 0 of the 0x01 configuration frame: bit 2 most likely the FPGA's TX enable (HIS 80; 0146)
FPGA_REF_US = 20_000  # an FPGA TX-off write this long after the drive's 0 at most is that RF off's
RF_OFF_DRIVE_NOTE = "from the drive DAC 0, a lower bound of RF off; the FPGA RF-off write is not traced in this build"
RF_OFF_FPGA_NOTE = ("from the FPGA RF-off write (hw.trace fpga_frame 0x01, the transmit bit, byte 0 bit 2, going from "
                    "set to clear; HIS 80, PROBABLE)")


def _frame_bytes(e: dict) -> list[int]:
    v = e.get("data", e.get("bytes"))
    if isinstance(v, str):
        try:
            return list(bytes.fromhex(v))
        except ValueError:
            return []
    return [int(x) for x in v] if isinstance(v, (list, tuple)) else []


def fpga_tx_off(events: list[dict]) -> list[int]:
    """The times of hw.trace fpga_frame events that turn the transmitter off: command 0x01 (cmd or command) with byte
    0's transmit bit (TX_ENABLE_BIT) clear where the 0x01 frame before it had it set (gate 418 N1: a transition, so a
    receive retune's frame that never set the bit is no RF off)."""
    out, prev = [], None
    for e in sorted(events, key=lambda e: e.get("seq", 0)):
        if e.get("kind") != "fpga_frame":
            continue
        cmd = e.get("cmd", e.get("command"))
        b = _frame_bytes(e)
        if cmd not in (1, "0x01", "01") or not b:
            continue
        on = b[0] >> TX_ENABLE_BIT & 1
        if not on and prev == 1:
            out.append(_t(e))
        prev = on
    return sorted(out)


def rf_off_ref(fpga_offs: list[int], t_drive0: int | None) -> tuple[int | None, str]:
    """RF off for a timing (gate j4): the first FPGA TX-off write at or after the drive's 0, within FPGA_REF_US, where
    the trace has one (RF_OFF_FPGA_NOTE); else the drive's 0 itself, a lower bound (RF_OFF_DRIVE_NOTE)."""
    if t_drive0 is None:
        return None, RF_OFF_DRIVE_NOTE
    f = next((t for t in fpga_offs if t_drive0 <= t <= t_drive0 + FPGA_REF_US), None)
    return (f, RF_OFF_FPGA_NOTE) if f is not None else (t_drive0, RF_OFF_DRIVE_NOTE)
