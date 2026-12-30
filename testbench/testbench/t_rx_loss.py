"""T-B11-18 (0130): GET_STATS's RX loss counters rx_lost and rx_late (Table M-6; B11.7). On the emulator: 0 after a
start; a forced RX overrun raises rx_lost by the packets skipped in the sequence numbers and leaves rx_late; a forced
late read of the sample-ready signal raises rx_late by one per late read and rx_lost by the packets skipped; a DDC0
retune, a rate change and, where the TX path runs, a key and an unkey raise neither; a stop and restart of DDC0 raises
neither and sets no byte 30 bit [0] at the restart (spec 19d16964). The counters judged over windows bracketed by two
GET_STATS answers with T-B6-09's edge rule (edge_judged).

Fixtures (testlist format, emu/bench e272bf8e): `rx.overrun {ms}` (the DDC0 socket's Sn_TX_FS at 0 for ms, so whole
packets are lost) and `rx.late {count, delay_us}` (no DRDY edge for delay_us in each of the next count gaps, each a
loss of unknown length counted by estimate). Both reach the image only on the emu-ddc0 build (0134). Without one, its
case is a part.

MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST.
"""
from __future__ import annotations

from .core import Ctx, test
from .p2 import (PORT_DDC, PORT_DDC0, PORT_HP, Host, ddc_specific, high_priority, need_ddc0, need_record, take_loss_flag,
                 wait_reachable)

LISTEN_S = 0.6


def skipped(seqs: list[int]) -> int:
    """DDC0 packets skipped in a run of sequence numbers (forward gaps only, mod 2^32)."""
    return sum(((b - a) & 0xFFFFFFFF) - 1 for a, b in zip(seqs, seqs[1:]) if 1 < ((b - a) & 0xFFFFFFFF) < 1 << 31)


def counters(ctx) -> dict:
    from .mgmt import Mgmt, stats
    with Mgmt(ctx.net) as c:
        st = stats(c) or {}
    return {k: st.get(k) for k in ("rx_lost", "rx_late")}


def delta(a: dict, b: dict) -> dict:
    return {k: None if a.get(k) is None or b.get(k) is None else b[k] - a[k] for k in ("rx_lost", "rx_late")}


def seqs_of(got) -> list[int]:
    return [int.from_bytes(d[:4], "big") for p, d, _ in got if p == PORT_DDC0 and len(d) >= 4]


def counted_window(ctx, h: Host, body) -> tuple[dict, dict, list]:
    """counted_window_b without the brackets."""
    return counted_window_b(ctx, h, body)[:3]


def counted_window_b(ctx, h: Host, body) -> tuple[dict, dict, list, list]:
    """The counters before and after body(), and every datagram received between the two GET_STATS (the counter
    window): rx_lost counts every loss in it, so the skips are judged over the same window, not a listen after the
    forced event only (emu's 4c3d31ea: the 0.6 s listen missed most of each loss; the background loss at the rate in
    force falls into the window too). What came before the first GET_STATS is dropped. With the brackets (spec
    19d16964, T-B6-09's edge rule): each GET_STATS's (i0, i1) in the window's DDC0 packets, i0 the first received
    after its request, i1 past those received before the drain after its answer and one packet more (within one DDC0
    packet period after the answer)."""
    h.recv(0)
    c0 = counters(ctx)
    got = h.recv(0)
    b0 = (0, n_ddc0(got) + 1)
    got += body()
    i0 = n_ddc0(got)
    c1 = counters(ctx)
    got += h.recv(0)
    return c0, c1, got, [b0, (i0, n_ddc0(got) + 1)]


def n_ddc0(got) -> int:
    return sum(1 for p, d, _ in got if p == PORT_DDC0 and len(d) >= 4)


def skips_marked(got) -> list[tuple[int, int, bool | None]]:
    """Each skip in the DDC0 sequence numbers: (index of the packet after it among the DDC0 packets, packets skipped,
    byte 30 bit [0] in the first status packet received after it: flagged_skips's rule; None where no status packet
    follows it in got: a loss after the session's last status packet is counted without the mark (B11.7, spec
    eab90671), and where got ends before the session does its mark is unseen, so it may count or not)."""
    out, last, k, open_ = [], None, -1, []
    for p, d, _ in got:
        if p == PORT_DDC0 and len(d) >= 4:
            k += 1
            q = int.from_bytes(d[:4], "big")
            if last is not None:
                gap = ((q - last) & 0xFFFFFFFF) - 1
                if 0 < gap < 1 << 31:
                    open_.append([k, gap, False])
            last = q
        elif p == PORT_DDC and len(d) > 30 and open_:
            for o in open_:
                o[2] = bool(d[30] & 1)
            out += [tuple(o) for o in open_]
            open_ = []
    return out + [(k, g, None) for k, g, _ in open_]


def edge_judged(dl, skips: list[tuple[int, int]], brackets: list, either=()) -> tuple[bool, str]:
    """T-B6-09's edge rule (spec 19d16964 for T-B11-18): a skip whose packet before or after it lies in a GET_STATS
    bracket (received between the request and its answer, or within one DDC0 packet period after it) counts in either
    window, any other in the window it falls in; rx_lost's rise dl judged against the inside skips plus any subset of
    the edge ones. either: skips with no status packet after them (skips_marked None; B11.7, spec eab90671), counted
    or not, as the edge ones. (ok, detail)."""
    (a0, a1), (b0_, b1) = brackets[0], brackets[-1]
    inside = sum(n for k, n in skips if k - 1 >= a1 and k < b0_)
    edge = [n for k, n in skips if not (k - 1 >= a1 and k < b0_)] + [n for _, n in either]
    sums = {0}
    for n in edge:
        sums |= {x + n for x in sums}
    return (dl is not None and dl - inside in sums,
            f"rx_lost +{dl}: {inside} packets skipped inside the window"
            + (f", {sum(edge)} in {len(edge)} skips at a GET_STATS edge (either window)" if edge else "")
            + (f"; {len(either)} of them with no status packet after them (counted without the mark, B11.7)"
               if either else ""))


def flagged_skips(got) -> int:
    """Skips in the DDC0 sequence numbers that byte 30 bit [0] marks as unintended (B11.7): a gap counts where the
    first High Priority status packet received after it carries the bit; a planned pause (a retune, a rate change)
    skips without it (spec 499cbf99) and counts 0."""
    out, last, pending = 0, None, 0
    for p, d, _ in got:
        if p == PORT_DDC0 and len(d) >= 4:
            q = int.from_bytes(d[:4], "big")
            if last is not None:
                gap = ((q - last) & 0xFFFFFFFF) - 1
                if 0 < gap < 1 << 31:
                    pending += gap
            last = q
        elif p == PORT_DDC and len(d) > 30 and pending:
            out += pending if d[30] & 1 else 0
            pending = 0
    return out


DIAG_KINDS = ("drdy_late",)  # hw.trace's late sample-ready services, above emu's DrdyLateLimitUs (31 us by default)
DRDY_FIELDS = ("t_us", "edge_t_us", "delay_us", "edges_missed", "pc_edge", "pc_read")  # emu's fields (27 Dec)
DIAG_SHOWN = 8  # entries shown per case, at most


def case_time(ctx) -> int | None:
    """The radio time now (hw.observe) for a case's window in the trace; None where not offered."""
    if "hw.observe" not in ctx.endpoint.get("fixtures", []):
        return None
    try:
        return (ctx.fixture("hw.observe") or {}).get("t_us")
    except Exception:  # noqa: BLE001 - a diagnostic's clock: never the row's error
        return None


def note_excess(ctx, label: str, t0, t1, d: dict, want: dict) -> None:
    """Where a case's rx_late or rx_lost rose past what it forced (want), its window kept for diag_lines (openg7250, 27
    Dec: an extra count read by cause: a grid single miss, a frame write's planned skip, a long loss)."""
    over = {k: (d.get(k), want.get(k)) for k in ("rx_lost", "rx_late")
            if d.get(k) is not None and want.get(k) is not None and d[k] > want[k]}
    if over:
        ctx.__dict__.setdefault("_b11_18_diag", []).append((label, t0, t1, over))


def _short(e: dict) -> str:
    """A drdy_late entry by emu's fields: the serving read's t_us, the edge's edge_t_us, delay_us, edges_missed and
    the program counters at the edge and the read."""
    return "{" + ", ".join(f"{k} {e[k]}" for k in DRDY_FIELDS if e.get(k) is not None) + "}"


CONSOLE_BEFORE_US = 1_000  # a console line's output within this before a late service overlaps it (openg7250, 27 Dec)
BAUD_US_PER_CHAR = 86.8  # USART1 at 115200 baud, 10 bits a character


def console_spans(ctx) -> list[tuple[float, float, str]] | None:
    """The image's console lines of the last boot as (first character, last character, kind) on hw.trace's clock:
    t_first_us where given, else t_us less the line's send time ((len + 2) x 86.8 us) where USART1 is timed, else t_us
    alone; kind 'net: load' for the load line, else 'other'. None where console.log is not offered."""
    from .t_emu_measure import LOAD_LINE, console_all
    out = console_all(ctx)
    if out is None:
        return None
    if any("boot" in e for e in out):
        last = max(e.get("boot", 0) for e in out)
        out = [e for e in out if e.get("boot", 0) == last]
    timed = bool(ctx.endpoint.get("usart1_timed") or (ctx.endpoint.get("console") or {}).get("timed"))
    spans = []
    for e in out:
        if e.get("t_us") is None:
            continue
        line = str(e.get("line", ""))
        t1 = float(e["t_us"])
        t0 = float(e["t_first_us"]) if "t_first_us" in e else (t1 - (len(line) + 2) * BAUD_US_PER_CHAR if timed else t1)
        spans.append((t0, t1, "net: load" if LOAD_LINE in line else "other"))
    return spans


def console_overlap(e: dict, spans) -> str:
    """Beside a drdy_late entry: the console line whose output falls within 1 ms before the late edge (edge_t_us, else
    the read's t_us), its kind and how long before; 'none' where no line; '' where console.log is not offered."""
    if spans is None:
        return ""
    ref = e.get("edge_t_us", e.get("t_us"))
    if ref is None:
        return "console: no time"
    hits = [(t0, t1, k) for t0, t1, k in spans if t0 <= ref and t1 >= ref - CONSOLE_BEFORE_US]
    if not hits:
        return "console: none within 1 ms"
    t0, t1, k = max(hits, key=lambda h: h[1])
    return f"console: {k} (output to {round(ref - t1)} us before)" if t1 <= ref else f"console: {k} (being output)"


def late_with_console(late: list[dict], spans) -> str:
    """The drdy_late entries shown (DIAG_SHOWN at most), each with its console overlap, and the count per kind."""
    def one(e):
        c = console_overlap(e, spans)
        return _short(e)[:-1] + (f", {c}" if c else "") + "}"
    shown = ", ".join(one(e) for e in late[:DIAG_SHOWN]) + (" and more" if len(late) > DIAG_SHOWN else "")
    if spans is None:
        return shown + "; no console.log here"
    kinds = {}
    for e in late:
        c = console_overlap(e, spans)
        k = "net: load" if "net: load" in c else "other" if "other" in c else "none"
        kinds[k] = kinds.get(k, 0) + 1
    return shown + f"; with a console line within 1 ms before: {kinds} (of {len(late)})"


def drdy_late_info(ctx, label: str, t0=None, t1=None) -> None:
    """Information at a row's end (T-B10-55; openg7250, 27 Dec): hw.trace's drdy_late entries in t0..t1 (the whole
    trace where None), each with whether a console line's output overlaps it (console::pump's cause across rows)."""
    if not getattr(ctx, "trace_file", None):
        return
    from .trace import load
    try:
        ev = load(ctx.trace_file)
    except OSError:
        return
    late = [e for e in ev if e.get("kind") in DIAG_KINDS
            and (t0 is None or t1 is None or t0 <= (e.get("t_us") or -1) <= t1)]
    if not late:
        ctx.check(f"information (not judged): {label}: no drdy_late in hw.trace", True, "")
        return
    ctx.check(f"information (not judged): {label}: {len(late)} drdy_late in hw.trace (over the emulator's late limit), "
              "each with a console line's overlap", True, late_with_console(late, console_spans(ctx)))


def diag_lines(ctx) -> None:
    """At the row's end: for each case kept by note_excess, the hw.trace drdy_late entries in its window (emu's fields:
    edge_t_us, delay_us, edges_missed, pc_edge, pc_read; logged only above DrdyLateLimitUs, 31 us by default), as
    information only (no verdict change). The EXTI IMR1 writes are not in hw.trace (emu: a separate diagnostics file,
    never in a counted run), so not read here."""
    kept = ctx.__dict__.get("_b11_18_diag") or []
    if not kept:
        return
    if not getattr(ctx, "trace_file", None):
        for label, _, _, over in kept:
            ctx.check(f"information (not judged): {label}: the counts above the forced ones by cause", True,
                      f"{over}; no hw.trace to read the late services from")
        return
    from .trace import load
    try:
        ev = load(ctx.trace_file)
    except OSError:
        return
    spans = console_spans(ctx)
    for label, t0, t1, over in kept:
        inside = [e for e in ev if t0 is None or t1 is None or t0 <= (e.get("t_us") or -1) <= t1]
        late = [e for e in inside if e.get("kind") in DIAG_KINDS]
        missed = sum(int(e.get("edges_missed") or 0) for e in late)
        ctx.check(f"information (not judged): {label}: the counts above the forced ones (got, forced) by cause", True,
                  f"{over}; {len(late)} drdy_late in the window (over the emulator's late limit), {missed} edges missed"
                  + (f": {late_with_console(late, spans)}" if late else "")
                  + ("" if t0 is not None else "; the whole trace (no radio clock for the window)"))


def forced(ctx, h: Host, label: str, fixture: str, args: dict, want) -> None:
    """One forced loss: the counters before and after, against want(skipped) -> {rx_lost, rx_late}, the skips counted
    over the whole counter window (counted_window)."""
    if fixture not in ctx.endpoint.get("fixtures", []):
        ctx.part(f"{label}: needs the fixture {fixture} (emulator, the emu-ddc0 build)")
        return

    def body():
        got = h.recv_alive(0.1)
        ctx.fixture(fixture, **args)
        got += h.recv_alive(LISTEN_S)
        got += take_loss_flag(h, got)  # byte 30 bit [0] taken in this session, not the next test's (fw-m4 F1)
        return got + h.recv_alive(0.1)
    t0 = case_time(ctx)
    c0, c1, got, br = counted_window_b(ctx, h, body)
    t1 = case_time(ctx)
    n = skipped(seqs_of(got))
    d, w = delta(c0, c1), want(n)
    note_excess(ctx, label, t0, t1, d, w)  # information at the row's end (diag_lines)
    ok, detail = edge_judged(d["rx_lost"], [(k, g) for k, g, _ in skips_marked(got)], br)
    ctx.check(f"{label}: rx_lost and rx_late raised as B11.7 counts ({n} packets skipped in the sequence numbers between "
              "the two GET_STATS; T-B6-09's edge rule, spec 19d16964)", ok and d["rx_late"] == w["rx_late"],
              f"{detail}; rx_late +{d['rx_late']} (want +{w['rx_late']})")


def stop_restart(ctx, h: Host, rate: int) -> None:
    """Spec 19d16964 (B11.7): a stop and restart of DDC0 (DDC-specific byte 7 bit [0] cleared, then set) raises
    neither rx_lost nor rx_late and sets no byte 30 bit [0] at the restart (the first read after a start or resume is
    no late read); a loss byte 30 bit [0] marks elsewhere in the window still counts (the edge rule)."""
    marks, across = [], []

    def body():
        got = h.recv_alive(0.1)
        h.send(PORT_DDC, ddc_specific(rate, enable=False))
        got += h.recv_alive(0.2)
        h.send(PORT_DDC, ddc_specific(rate, enable=True))
        after = h.recv_alive(0.4)
        marks.extend(p for p, d, _ in after if p == PORT_DDC and len(d) > 30 and d[30] & 1)
        across.extend([seqs_of(got)[-1:], seqs_of(after)[:1]])
        return got + after + h.recv_alive(0.1)
    c0, c1, got, br = counted_window_b(ctx, h, body)
    d = delta(c0, c1)
    ok, detail = edge_judged(d["rx_lost"], [(k, g) for k, g, f in skips_marked(got) if f], br,
                                  [(k, g) for k, g, f in skips_marked(got) if f is None])
    ctx.check("a stop and restart of DDC0 (byte 7 bit [0] cleared, then set) raises neither rx_lost nor rx_late: the "
              "first read after the restart is no late read, the samples of the stop a planned discard (B11.7; spec "
              "19d16964; a loss byte 30 bit [0] marks counts, T-B6-09's edge rule)", ok and d["rx_late"] == 0,
              f"{detail} (flagged skips only); rx_late +{d['rx_late']}")
    ctx.check("no byte 30 bit [0] at the restart (status packets in the 0.4 s after it)", not marks,
              f"{len(marks)} status packets with the bit")
    last, first = (across + [[], []])[:2]
    ctx.check("no sequence skip across the stop: the first DDC0 packet after the restart numbered one past the last "
              "before it (B11.7, B2.7; gate 367 N1: a skip there without bit [0] would pass the counters)",
              bool(last) and bool(first) and (first[0] - last[0]) & 0xFFFFFFFF == 1,
              f"last before the restart {last[:1]}, first after {first[:1]}")


def loss_free_rates(offered: list[int]) -> list[int]:
    """The offered DDC0 rates without loss (0149 (a1): 48 and 96 ksps at the 64 MHz core), ascending; the lowest
    offered where none is (T-B11-17, T-B11-18 by spec 4c42f38d)."""
    from .t_radio_bodies import LOSS_FREE_MAX
    return sorted(r for r in offered if r <= LOSS_FREE_MAX) or sorted(offered)[:1]


@test("T-B11-18", own_boot=True, whole=True)
def t_b11_18(ctx: Ctx):
    """On the emulator: after a start GET_STATS lists rx_lost and rx_late at 0; a forced RX overrun raises rx_lost by
    the packets skipped and leaves rx_late; a forced late read of the sample-ready signal raises rx_late by one per
    late read and rx_lost by the packets skipped; a DDC0 retune, a rate change and, where the TX path runs, a key and
    an unkey raise neither (B11.7; Table M-6; 0130)."""
    with Host(ctx.net) as h:
        need_ddc0(ctx, h, emu_build=True)  # first: off the emu-ddc0 build nothing of it runs (spec ad7bb34)
    if "power.cycle" in ctx.endpoint.get("fixtures", []):
        ctx.fixture("power.cycle")
        wait_reachable(ctx, "T-B11-18: after a start", 40)
        ctx.eq("after a start: GET_STATS lists rx_lost and rx_late at 0", counters(ctx), {"rx_lost": 0, "rx_late": 0})
    else:
        c = counters(ctx)
        ctx.check("GET_STATS lists rx_lost and rx_late", None not in c.values(), f"{c}")
        ctx.part("rx_lost and rx_late at 0 after a start: needs power.cycle")
    with Host(ctx.net) as h:
        need_ddc0(ctx, h, emu_build=True)
        from .t_b6_ddc import offered_rates
        # spec 4c42f38d: at 96 ksps, a rate without loss (0149 (a1)), so no background loss enters the counter windows
        # (count of dedd9601 at 192: 41 skipped against rx_lost 40); the rate change between the loss-free rates
        rates = loss_free_rates(offered_rates(need_record(ctx, h)))
        h.start(rate=rates[-1])
        h.recv_alive(0.3)
        stop_restart(ctx, h, rates[-1])  # spec 19d16964
        forced(ctx, h, "a forced RX overrun", "rx.overrun", {"ms": 50}, lambda n: {"rx_lost": n, "rx_late": 0})
        forced(ctx, h, "3 forced late reads of the sample-ready signal", "rx.late", {"count": 3, "delay_us": 2000},
               lambda n: {"rx_lost": n, "rx_late": 3})
        def changes():
            got = []
            for f in (7.2e6, 7.1e6):
                h.send(PORT_HP, high_priority(run=True, ddc0_hz=f))
                h.hp_kw = {"ddc0_hz": f}
                got += h.recv_alive(0.2)
            if len(rates) > 1:
                h.send(PORT_DDC, ddc_specific(rates[-2]))
                got += h.recv_alive(0.2)
                h.send(PORT_DDC, ddc_specific(rates[-1]))
                got += h.recv_alive(0.2)
            else:
                ctx.part(f"a rate change: only {rates} offered here")
            return got + h.recv_alive(0.1)
        c0, c1, got, br = counted_window_b(ctx, h, changes)
        n = flagged_skips(got)
        d = delta(c0, c1)
        ok, detail = edge_judged(d["rx_lost"], [(k, g) for k, g, f in skips_marked(got) if f], br,
                                  [(k, g) for k, g, f in skips_marked(got) if f is None])
        ctx.check("a DDC0 retune and a rate change raise neither rx_lost nor rx_late: the planned pauses count 0, a loss "
                  f"byte 30 bit [0] marks in the window counts ({n} such packets skipped; spec 499cbf99; T-B6-09's edge "
                  "rule, spec 19d16964)", ok and d["rx_late"] == 0, f"{detail} (flagged skips only); rx_late "
                  f"+{d['rx_late']}")
        ctx.part("a key and an unkey raise neither: needs the TX path (M4, or the 0129 keying build)")
        h.stop()
    diag_lines(ctx)  # the counts above the forced ones, by cause, from hw.trace (information)


# ---- two states told apart from an ordinary loss (openg7250, 30 Dec): T-B6-09, T-B10-56, T-B10-57 ---------------
CYCCNT_STOPPED = "dl1: cycle counter stopped"  # fw-m4's CYCCNT builds: information, per boot
WINDOW_FAILS = ("boot: reset cause watchdog", "FAULT code 17")  # inside a row's window: a fail, with its time


def never_delivered(ctx, label: str, n_ddc0: int, s0: dict | None, s1: dict | None) -> bool:
    """A sub-run with no DDC0 packet received while the stream was asked for, named as its own state: 'stream never
    delivered', with rx_lost and rx_late as read (the firmware can lose edges uncounted in that state, so the counters
    do not bound the loss there). Information beside the sub-run's verdict; True where it is that state."""
    if n_ddc0:
        return False
    from .t_radio_bodies import stats_delta
    ctx.check(f"information (not judged): {label}: stream never delivered (0 DDC0 packets while the stream was asked "
              "for), not an ordinary loss", True,
              f"{stats_delta(s0, s1)} as read; the firmware can lose edges uncounted in that state")
    return True


def console_window_states(entries: list) -> tuple[list[str], list[str]]:
    """The console lines of a row's window: (each boot's 'dl1: cycle counter stopped' lines, quoted with the first
    time and the count; every 'boot: reset cause watchdog' or 'FAULT code 17' line, with its time)."""
    stopped: dict = {}
    fails = []
    for e in entries:
        line, t, boot = str(e.get("line", "")), e.get("t_us"), e.get("boot", 0)
        if CYCCNT_STOPPED in line:
            b = stopped.setdefault(boot, [t, 0, line.strip()])
            b[1] += 1
        if any(w in line for w in WINDOW_FAILS):
            fails.append(f"'{line.strip()}' at {t} us (boot {boot})")
    return ([f"boot {b}: '{q}' first at {t} us, {n} time(s)" for b, (t, n, q) in sorted(stopped.items())], fails)


class ConsoleWindow:
    """A row's window on the console (console.log entries from its start, every boot): at the end the CYCCNT line as
    information and a watchdog reset cause or FAULT code 17 inside it as a fail. Not offered: nothing named."""

    def __init__(self, ctx, label: str):
        self.ctx, self.label = ctx, label

    def __enter__(self):
        from .t_emu_measure import console_all
        pre = console_all(self.ctx)
        self.n0 = None if pre is None else len(pre)
        self.c0 = len(getattr(self.ctx, "checks", None) or [])
        return self

    def __exit__(self, et, ev, tb):
        """Read and record the window on a normal end and on an exception too (gate 552 N1: a mid-row watchdog reset
        is the likeliest raise), then let it propagate; not on a Skip or Blocked raised before anything started."""
        if self.n0 is None:
            return False
        if et is not None:
            from .core import Blocked, Skip
            if issubclass(et, (Skip, Blocked)) and len(getattr(self.ctx, "checks", None) or []) == self.c0:
                return False
            try:
                self.record()
            except Exception as e:  # the console unreadable after the raise: named, the row's own raise kept
                self.ctx.notes.append(f"{self.label}: the console window not read after the row raised: {e}")
            return False
        self.record()
        return False

    def record(self) -> None:
        from .t_emu_measure import console_all
        win = (console_all(self.ctx) or [])[self.n0:]
        stopped, fails = console_window_states(win)
        self.ctx.check(f"information (not judged): {self.label}: '{CYCCNT_STOPPED}' on the console in the row's window "
                       "(fw-m4's CYCCNT builds)", True, "; ".join(stopped) or "none")
        self.ctx.check(f"{self.label}: no '{WINDOW_FAILS[0]}' or '{WINDOW_FAILS[1]}' line on the console in the row's "
                       "window", not fails, "; ".join(fails) or f"none in {len(win)} lines")
