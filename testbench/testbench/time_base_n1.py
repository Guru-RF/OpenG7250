"""Gate 605 N1 (openg7250, 31 Dec 2026): after a WFI wake the emulator's reads of the image's clocks (CYCCNT, the
timers) lag true time by at most the smaller of the wait and the instructions from the wake to the read over MIPS,
in the short direction, until the next sync. A row judging a span on the image's clocks across a WFI either judges
it on the emulator's virtual time or keeps its bound and names the lag, so that a verdict near the bound is flagged
for gate, not passed or failed on the lag. No bound is widened here (a loosened assert needs gate's word first).

Every row below judges its spans on the emulator's virtual time already: the stamps of rf.log, net.log, hw.trace,
key.log, cw.log, hw.observe's t_us and hw.pcgap, which are the emulator's own clock, not the image's reads of its
timers. The image's timer readings are not the verdict; where the bench reads one, it is a second, reported figure.
On the emulator each such row carries one note saying so (note()); elsewhere nothing changes. A row of N1's kind
that could not read virtual time would keep its bound and carry LAG_NOTE (none of these: kept for the next one).
MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST."""
from __future__ import annotations

GATE = "gate 605 N1"
LAG = ("after a WFI wake the image's own clock reads lag true time by at most the smaller of the wait and the "
       "instructions from the wake to the read over MIPS, short direction, until the next sync")
LAG_NOTE = (f"{GATE}: this span is read on the image's clock across a WFI ({LAG}); the bound is kept, and a verdict "
            "within that lag of it is for gate to weigh, not passed or failed on the lag")

# row: (the spans it judges and where it reads them on the emulator's virtual time, the image's own figure or None)
ROWS: dict[str, tuple[str, str | None]] = {
    "T-A3-82": ("(f) the keyed-timeout point from net.log's send of the last High Priority packet to rf.log's RF off; "
                "(f) the tick gap from hw.pcgap; (a)-(e) PB14 and the reset from hw.trace", "step_tick_limits_us (the "
                "longest whole P2::tick_limits call, of which limits_step is one part; the image's own figure), "
                "information"),
    "T-B10-07": ("the unkey from net.log's last High Priority arrival (else hw.observe after the send) to rf.log's RF "
                 "off", None),
    "T-B10-16": ("the unkey from net.log's last High Priority arrival to rf.log's key 0 less t_rf_off", None),
    "T-B10-50": ("SEND's release from net.log and key.log to hw.trace's SEND lines and rf.log", None),
    "T-A3-81": ("(a) the unkey from net.log's last arrival to rf.log's RF off and hw.trace's FPGA write; (b), (c) from "
                "the injected sample's stamp", None),
    "T-A3-51": ("the hang delay from key.log's last key-off and the keyed timeout's unkey, to rf.log's RF off and "
                "hw.trace's SEND lines", None),
    "T-A3-13": ("the keyed timeout from key.log's last datagram taken into 1027 to rf.log's RF off", None),
    "T-B10-11": ("the underflow's unkey from hw.observe at the FIFO's end to rf.log's key 0", None),
    "T-B10-32": ("the underrun unkey from the key (hw.observe, net.log) to rf.log's RF off", None),
    "T-A3-76": ("t_step and the keyed retune from rf.log and hw.trace (SEND lines, relay writes) and key.log", None),
    "T-A3-52": ("the key after the settle from hw.observe's marks and rf.log", None),
    "T-A3-54": ("the key after the settle and item 3's bound from hw.observe's marks and rf.log", None),
    "T-B9-01": ("the status gaps and their means from net.log's send stamps", None),
    "T-B10-51": ("the first element's mark length from cw.log (else key.log), in radio us", None),
}


# fw-m4's ab14a0d7 (openg7250, 31 Dec) notes N1 on five image fields: hp_gap_max_us, hp_gap_beside_us,
# limits_gap_max_us (TIM6), drdy_gap_max_us, wdg_gap_max_ms (the DWT cycle counter: on the radio a lower bound only, as
# the counter may stop in sleep). None of ROWS reads any of them (T-A3-82 (f)'s second figure, step_tick_limits_us, is
# not one); the bench reports two, in the bus-load rows, never as a verdict
FW_N1_FIELDS = ("hp_gap_max_us", "hp_gap_beside_us", "limits_gap_max_us", "drdy_gap_max_us", "wdg_gap_max_ms")
REPORTED: dict[str, tuple[str, ...]] = {t: ("hp_gap_max_us", "wdg_gap_max_ms")
                                        for t in ("T-EMU-BUSLOAD-48", "T-EMU-BUSLOAD-96", "T-EMU-BUSLOAD-192")}


def text(tid: str) -> str | None:
    """The note for tid, or None for a row N1 does not name."""
    if tid in REPORTED:
        return (f"{GATE}: {', '.join(REPORTED[tid])} are the image's own figures, read on its clock across WFI wakes "
                f"(fw-m4 ab14a0d7; {LAG}; wdg_gap_max_ms on the radio a lower bound only, the cycle counter may stop in "
                "sleep): reported, not judged")
    if tid not in ROWS:
        return None
    spans, image = ROWS[tid]
    return (f"{GATE}: judged on the emulator's virtual time ({spans}), not on the image's clock reads, which may lag "
            f"after a WFI wake (at most the smaller of the wait and the instructions from the wake to the read over "
            f"MIPS, short direction); no bound widened; the image's own figure: "
            f"{image if image else 'none read by the bench'} (none of fw-m4's N1 fields)")


def note(ctx, tid: str) -> None:
    """On the emulator, the row's N1 note (a note, never a check: it changes no verdict)."""
    from .emu_sensors import on_emulator
    t = text(tid)
    if t and on_emulator(ctx):
        ctx.notes.append(t)
