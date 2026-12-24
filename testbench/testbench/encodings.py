"""Simulated values of Annex P Tables P-2, P-3 and P-4 (0095, 0106; accepted 5 Dec 2026, now Table P-1) that decode, the same as the
reference model's encodings::simulated(): the bench's simulated_set() and the batch 8 tests (t_proposed) use them.
Not a unit's values: they only decode, inside every rule a decoder of the tables applies. MSB first (B2.5).

MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST.
"""
from __future__ import annotations


def u32(x: int) -> bytes:
    return (x & 0xFFFFFFFF).to_bytes(4, "big")


SUPPLY_C = 20_475_000  # Table P-2 supply c in 10^-6 (B4.8 cal_supply_c)
N_DIV = 4095
# forward and reverse c1, c2 in 10^-6 (B4.8 cal_power[0]): W = (x / N x c1)^2 / c2 reads up to 200 W at x = 4095, so
# every coupler value the bench injects has a word (was c1 1.2 and 1.1, c2 50: at most 28.8 mW)
POWER_C = (100_000_000, 50_000_000, 100_000_000, 50_000_000)


def supply_raw(mv: int) -> int:
    """The raw supply word for mv under the simulated P-SEN-1 (V = x / N x c), rounded."""
    return round(mv * N_DIV * 1000 / SUPPLY_C)


def power_raw(mw: int, word: int = 0) -> int:
    """The raw forward (word 0) or reverse (1) power word for mw under the simulated P-SEN-1, set 0
    (W = (x / N x c1)^2 / c2), rounded and held to 12 bits."""
    c1, c2 = POWER_C[2 * word] / 1e6, POWER_C[2 * word + 1] / 1e6
    return max(0, min(N_DIV, round(N_DIV / c1 * (max(mw, 0) / 1000 * c2) ** 0.5)))


def sim_raw(name: str, eng: int) -> int | None:
    """The raw word of a sensor.set engineering value under tb's simulated set, the conversion an emulator image uses
    when its store holds that set (emu_calibrate): supply and power through P-SEN-1, the PA temperature through
    P-SEN-6; None for a sensor the set gives no law for (the PA current: P-SEN-6 lists only the PA temperature), but
    a PA current of 0 is raw 0: the bench's normal sensors (t_m3_faults.NORMAL, current_ma 0, set at every fault test's
    end) send it, and no law is needed for none (without this every such end skipped on the emulator)."""
    if name == "current_ma" and eng == 0:
        return 0
    if name == "supply_mv":
        return supply_raw(eng)
    if name == "pa_temp_mc":
        return pa_temp_raw(eng)
    if name in ("fwd_power_mw", "rev_power_mw"):
        return power_raw(eng, 0 if name == "fwd_power_mw" else 1)
    return None


def pa_temp_raw(mc: int) -> int:
    """The raw PA temperature word for mc under the simulated P-SEN-6 (linear: offset + raw x scale / 10^6)."""
    v = P4["P-SEN-6"]
    off, scale = int.from_bytes(v[4:8], "big", signed=True), int.from_bytes(v[8:12], "big", signed=True)
    return round((mc - off) * 1_000_000 / scale)


def sen2_range(kind: int = 2, index: int = 0) -> tuple[int, int] | None:
    """(low, high) of a sensor's plausible raw words in the simulated P-SEN-2 (0137, 18 bytes per sensor), or None
    where it does not list the sensor."""
    v = P4["P-SEN-2"]
    for i in range(v[0]):
        e = v[1 + 18 * i:19 + 18 * i]
        if e[0] == kind and e[1] == index:
            return int.from_bytes(e[14:16], "big"), int.from_bytes(e[16:18], "big")
    return None


def sen1() -> bytes:
    """Table P-2: PEP without envelope, coupler PA side, forward + reverse + supply filled, N 4095, supply c 20.475
    (V = x / N x c: 5 mV per count, the reference model's own supply conversion; 13.8 V is raw 2760; was 3.3, whose
    highest reading, 3.3 V, left the supply inhibit set on an image that converts with it), one set (forward and
    reverse c1 100, c2 50: up to 200 W, POWER_C; exciter 0)."""
    v = bytes([1, 1, 0b1011]) + (4095).to_bytes(2, "big") + u32(SUPPLY_C) + bytes([1])
    for c in POWER_C + (0, 0):
        v += u32(c)
    return v


def pwr2() -> bytes:
    """Table P-3: S1 2.0, S2 3.0, P_min 1 W; T1-T4 50/60/70/80 degC and the hysteresis 5 degC (in m degC; below
    T2 - T1); supply UNKEY 10.5 V, REDUCE 11.73 V, over-voltage 15.87 V; P_swr = P_temp 50 W; P_ssb_mean 25 W;
    50 MHz 90 W."""
    return b"".join(u32(x) for x in (2000, 3000, 1000, 50_000, 60_000, 70_000, 80_000, 5_000, 10_500, 11_730, 15_870,
                                     50_000, 50_000, 25_000, 90_000))


# P-RF-3's second simulated value: threshold mode (mode 0), P_rf_off 1000 mW, t_rf_off 30 ms (the model's RF-gone
# constants, product/refmodel/src/rfpath.rs; tb's threshold-mode rows set the model's build to it, mode0:1000). The
# fourth emulator test build holds it (0150 (a); spec a2001de1, Annex P). P4's P-RF-3 below is mode 1, the guard time
# the emu-keys builds hold.
P_RF_3_MODE0 = b"\x00" + u32(1_000) + u32(30_000)  # 00 000003E8 00007530

P4 = {
    "P-RF-2": u32(20_000) + b"\x01",                                  # t_settle 20 ms; re-command allowed
    "P-RF-3": b"\x01" + u32(0) + u32(30_000),                         # guard time t_rf_off 30 ms
    "P-PWR-1": bytes([1, 2, 0]) + u32(0) + bytes([255]) + u32(150_000),  # drive 0 -> 0, 255 -> 150 W
    "P-PWR-3": b"\x00\x32",                                           # 5 % margin
    "P-PWR-4": b"\x00" + u32(0),                                      # flag 0, time 0: always 5 bytes (0106 point 5)
    "P-PWR-5": bytes([0, 1, 0, 2, 0, 3]),                             # bias codes
    # one sensor, PA temperature 0: read 1 ms, response 2 ms, detection 600 s, raw words 0 to 4000 (0137, 18 bytes
    # per sensor; agreed with fw-m3 12 Dec, the emu-keys build holds these bytes)
    "P-SEN-2": bytes([1, 2, 0]) + u32(1_000) + u32(2_000) + u32(600_000) + (0).to_bytes(2, "big") + (4000).to_bytes(2, "big"),
    "P-SEN-3": u32(500) + u32(10_000) + u32(5_000),                   # 500 mW, t_blank 10 ms, gap 5 ms
    "P-SEN-4": u32(5_000),                                            # 5 s
    "P-SEN-5": bytes([2]) + u32(500_000) + u32(30_000_000) + u32(-1000)  # receive ranges 0.5-30, 50-54 MHz,
               + u32(50_000_000) + u32(54_000_000) + u32(-1000),              # full scale -10 dBm (0106 point 5)
    "P-TIM-1": u32(10),                                               # 10 ns
    "P-TIM-2": u32(9_600) + u32(75_000),                              # FIFO 9600 samples; underrun 75 ms
    # Table P-4 (0102 point 4, spec c8c4387): one sensor, PA temperature 0, linear: offset -50 degC, 50 m degC per count
    # (scale in 10^-6 m degC per count), the reference model's own conversion
    "P-SEN-6": bytes([1, 2, 0, 0]) + u32(-50_000) + u32(50_000_000),
}


def sen6_law(v: bytes, kind: int = 2, index: int = 0):
    """The law P-SEN-6 (Table P-4) gives one sensor, as a function raw word -> m degC or mA; None where the value does
    not decode or gives that sensor none. Linear: offset + raw x scale / 10^6; table: linear between its points, held
    at its ends."""
    def i32(b, k):
        return int.from_bytes(b[k:k + 4], "big", signed=True)
    if not v or v[0] == 0:
        return None
    i, laws = 1, {}
    for _ in range(v[0]):
        if len(v) < i + 3:
            return None
        k, x, law = v[i], v[i + 1], v[i + 2]
        i += 3
        if law == 0 and len(v) >= i + 8 and i32(v, i + 4) != 0:  # spec dcfccb3: a linear scale of 0 gets 48
            off, scale = i32(v, i), i32(v, i + 4)
            laws[(k, x)] = lambda raw, off=off, scale=scale: off + raw * scale // 1_000_000
            i += 8
        elif law == 1 and len(v) > i and 2 <= v[i] <= 32 and len(v) >= i + 1 + 6 * v[i]:
            pts = [(int.from_bytes(v[i + 1 + 6 * p:i + 3 + 6 * p], "big"), i32(v, i + 3 + 6 * p)) for p in range(v[i])]
            i += 1 + 6 * v[i]

            def table(raw, pts=pts):
                if raw <= pts[0][0]:
                    return pts[0][1]
                if raw >= pts[-1][0]:
                    return pts[-1][1]
                for (a, va), (b, vb) in zip(pts, pts[1:]):
                    if a <= raw <= b:
                        return va + (vb - va) * (raw - a) // (b - a)
            laws[(k, x)] = table
        else:
            return None
    return laws.get((kind, index)) if i == len(v) else None


def simulated(pid: str) -> bytes | None:
    """The simulated value of a parameter with an encoding in Annex P; None for one without: such a value does not
    decode, whatever its bytes (spec d65c131), so no set the bench writes holds it."""
    if pid == "P-SEN-1":
        return sen1()
    if pid == "P-PWR-2":
        return pwr2()
    return P4.get(pid)
