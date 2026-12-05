"""Simulated values of Annex P Tables P-2, P-3 and P-4 (0095, 0106; accepted 5 Dec 2026, now Table P-1) that decode, the same as the
reference model's encodings::simulated(): the bench's simulated_set() and the batch 8 tests (t_proposed) use them.
Not a unit's values: they only decode, inside every rule a decoder of the tables applies. MSB first (B2.5).

GPL-3.0-or-later, (c) 2026 ON8ST.
"""
from __future__ import annotations


def u32(x: int) -> bytes:
    return (x & 0xFFFFFFFF).to_bytes(4, "big")


def sen1() -> bytes:
    """Table P-2: PEP without envelope, coupler PA side, forward + reverse + supply filled, N 4095, supply c 3.3, one set
    (forward and reverse c1, c2; exciter 0)."""
    v = bytes([1, 1, 0b1011]) + (4095).to_bytes(2, "big") + u32(3_300_000) + bytes([1])
    for c in (1_200_000, 50_000_000, 1_100_000, 50_000_000, 0, 0):
        v += u32(c)
    return v


def pwr2() -> bytes:
    """Table P-3: S1 2.0, S2 3.0, P_min 1 W; T1-T4 50/60/70/80 degC and the hysteresis 5 degC (in m degC; below
    T2 - T1); supply UNKEY 10.5 V, REDUCE 11.73 V, over-voltage 15.87 V; P_swr = P_temp 50 W; P_ssb_mean 25 W;
    50 MHz 90 W."""
    return b"".join(u32(x) for x in (2000, 3000, 1000, 50_000, 60_000, 70_000, 80_000, 5_000, 10_500, 11_730, 15_870,
                                     50_000, 50_000, 25_000, 90_000))


P4 = {
    "P-RF-2": u32(20_000) + b"\x01",                                  # t_settle 20 ms; re-command allowed
    "P-RF-3": b"\x01" + u32(0) + u32(30_000),                         # guard time t_rf_off 30 ms
    "P-PWR-1": bytes([1, 2, 0]) + u32(0) + bytes([255]) + u32(150_000),  # drive 0 -> 0, 255 -> 150 W
    "P-PWR-3": b"\x00\x32",                                           # 5 % margin
    "P-PWR-4": b"\x00" + u32(0),                                      # flag 0, time 0: always 5 bytes (0106 point 5)
    "P-PWR-5": bytes([0, 1, 0, 2, 0, 3]),                             # bias codes
    "P-SEN-2": bytes([1, 2, 0]) + u32(1_000) + u32(2_000) + u32(5),   # one sensor: 14 bytes per sensor
    "P-SEN-3": u32(500) + u32(10_000) + u32(5_000),                   # 500 mW, t_blank 10 ms, gap 5 ms
    "P-SEN-4": u32(5_000),                                            # 5 s
    "P-SEN-5": bytes([2]) + u32(500_000) + u32(30_000_000) + u32(-1000)  # receive ranges 0.5-30, 50-54 MHz,
               + u32(50_000_000) + u32(54_000_000) + u32(-1000),              # full scale -10 dBm (0106 point 5)
    "P-TIM-1": u32(10),                                               # 10 ns
    "P-TIM-2": u32(9_600) + u32(75_000),                              # FIFO 9600 samples; underrun 75 ms
}


def simulated(pid: str) -> bytes | None:
    """The simulated value of a parameter with a proposed encoding; None for one without (one placeholder byte)."""
    if pid == "P-SEN-1":
        return sen1()
    if pid == "P-PWR-2":
        return pwr2()
    return P4.get(pid)
