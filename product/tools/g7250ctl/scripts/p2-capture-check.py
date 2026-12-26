#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
# Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
"""Compatibility list from a capture of scripts/p2-relay.py: every packet a P2 host sent is decoded
against the G7250-P2 spec (Tables B7-1, B7-2, B6-2, B10-1, B8-2; B2.3, B11.6a), and each field
value the host used is listed once with what the spec does with it. Then a summary of what the
target answered (per port, and the STREAM_STATUS reasons seen).

Verdicts: OK (honoured as sent), IGNORED (accepted, no effect), REFUSED (the stream concerned does
not run, with the STREAM_STATUS reason), NOT-HONOURED (a non-default port: the default is kept),
NOT-OPENED (no socket on that port), NOTE (worth knowing, no fault).

Usage: p2-capture-check.py CAPTURE [--name HOST]  (a capture of p2-relay.py)
"""
import argparse, collections, struct

OFFERED = {48, 96, 192, 384}
REASON = {0: "none or running", 1: "not enabled by the host", 2: "not offered", 3: "rate not offered", 4: "size not offered",
          5: "format not offered", 6: "time stamp or VITA-49", 7: "wideband parameters", 8: "link below 100 Mbit/s",
          9: "run bit clear", 10: "update in progress", 11: "VNA mode", 12: "EER", 13: "frequency encoding mismatch",
          14: "TX not calibrated"}
# Read-only registers of Table B8-2 (and the record, 0x0000-0x00EE): writing one reads it (B8.4a).
READ_ONLY = {0x0101, 0x0102, 0x0103, 0x0200, 0x0202, 0x0203, 0x0206, 0x0210, 0x0211, 0x0212, 0x0213, 0x0214, 0x0220,
             0x0221, 0x0300, 0x0301, 0x0302, 0x0303, 0x0304, 0x0305, 0x0306, 0x0307, 0x0401, 0x0500}
REG = {0x0100: "CAP_REQUEST", 0x0201: "TX_ARM", 0x0204: "TX_MODE_CLASS", 0x0205: "KEYED_TIMEOUT", 0x0215: "FAULT_CLEAR",
       0x0230: "LIMIT_TX_TIME", 0x0231: "LIMIT_FWD_POWER", 0x0232: "LIMIT_SWR", 0x0233: "LIMIT_PA_TEMP", 0x0400: "ATU_TUNE"}


class List:
    def __init__(self):
        self.rows = collections.OrderedDict()

    def add(self, port, field, value, verdict, rule):
        key = (port, field, str(value), verdict)
        if key in self.rows:
            self.rows[key][1] += 1
        else:
            self.rows[key] = [rule, 1]

    def print(self):
        for (port, field, value, verdict), (rule, n) in self.rows.items():
            print(f"{port:>5}  {verdict:<12} {field} = {value}  ({rule}; {n}x)")


def u16(d, i):
    return struct.unpack(">H", d[i:i + 2])[0]


def u32(d, i):
    return struct.unpack(">I", d[i:i + 4])[0]


def general(L, d):
    if len(d) < 60:
        L.add(1024, "General length", len(d), "REFUSED", "B11.3: a short General packet is discarded")
        return
    for lo, hi, what in ((5, 12, "ports 5-12"), (15, 22, "ports 15-22"), (29, 30, "port 29-30")):
        v = d[lo:hi + 1]
        defaults = {5: (1025, 1026, 1027, 1025), 15: (1029, 1035, 1027, 1025)}
        if any(v):
            L.add(1024, f"General {what}", v.hex(), "NOT-HONOURED", "B2.3: zero or the default only; LINK_STATUS bit 17")
    if d[13] or d[14]:
        L.add(1024, "General 13-14 (DDC audio port)", d[13:15].hex(), "IGNORED", "0017")
    if d[23]:
        L.add(1024, "General 23 (wideband enable)", d[23], "REFUSED", "B6.10: not before M2")
    if any(d[24:29]):
        L.add(1024, "General 24-28 (wideband parameters)", d[24:29].hex(), "REFUSED", "B6.10, reason 7")
    if any(d[31:33]):
        L.add(1024, "General 31-32 (host register port)", u16(d, 31), "OK", "B8.1: register packets go there")
    b37 = d[37]
    if b37 & 3:
        L.add(1024, "General 37 bits 0-1 (time stamp, VITA-49)", b37 & 3, "REFUSED", "B6.6, reason 6")
    if b37 & 4:
        L.add(1024, "General 37 bit 2 (VNA)", 1, "REFUSED", "reason 11")
    L.add(1024, "General 37 bit 3 (phase word)", (b37 >> 3) & 1, "OK" if b37 & 8 else "REFUSED", "B3.8: must be 1, else reason 13")
    L.add(1024, "General 38 bit 0 (hardware timer)", d[38] & 1, "OK" if d[38] & 1 else "NOTE", "B5.6: must be 1 to arm")
    fmt_ok = d[39] in (0, 1, 4, 5)
    L.add(1024, "General 39 (endian, format)", d[39], "OK" if fmt_ok else "REFUSED", "B6.3: Big-Endian 3-byte only, else reason 5")
    L.add(1024, "General 58 bit 0 (PA enable)", d[58] & 1, "OK", "B10.10")
    if d[58] & 0xFE:
        L.add(1024, "General 58 bits 1-3 (Apollo, Mercury, clock)", d[58] & 0xFE, "IGNORED", "Table B7-1")
    if d[59]:
        L.add(1024, "General 59 (Alex enable)", d[59], "IGNORED", "Table B7-1: no Alex boards")
    if any(d[40:56]) or any(d[56:58]):
        L.add(1024, "General 40-57 (reserved, Atlas)", "non-zero", "IGNORED", "Table B7-1")


def ddc_specific(L, d):
    if len(d) < 23:
        L.add(1025, "DDC-specific length", len(d), "REFUSED", "too short")
        return
    L.add(1025, "DDC-specific 4 (number of ADCs)", d[4], "OK" if d[4] <= 1 else "IGNORED", "Table B6-2: one ADC is used")
    if d[5] or d[6]:
        L.add(1025, "DDC-specific 5-6 (dither, random)", d[5:7].hex(), "IGNORED", "Table B6-2")
    L.add(1025, "DDC-specific 7 bit 0 (DDC0 enable)", d[7] & 1, "OK", "B6.5")
    if d[7] & 0xFE or any(d[8:17]):
        L.add(1025, "DDC-specific 7-16 (DDC1-79 enables)", "non-zero", "IGNORED", "one DDC (B2.3)")
    if d[17]:
        L.add(1025, "DDC-specific 17 (ADC for DDC0)", d[17], "IGNORED", "ADC0 only")
    rate = u16(d, 18)
    if d[7] & 1:
        L.add(1025, "DDC-specific 18-19 (DDC0 rate, ksps)", rate, "OK" if rate in OFFERED else "REFUSED", "B6.7: offered 48/96/192/384, else reason 3")
    size = d[22]
    if d[7] & 1:
        L.add(1025, "DDC-specific 22 (sample size)", size, "OK" if size in (0, 24) else "REFUSED", "24 or 0, else reason 4")
    if len(d) >= 497 and any(d[23:497]):
        L.add(1025, "DDC-specific 23-496 (DDC1-79 settings)", "non-zero", "IGNORED", "Table B6-2")


def duc_specific(L, d):
    if len(d) < 18:
        L.add(1026, "DUC-specific length", len(d), "REFUSED", "too short")
        return
    if d[5] & 1:
        L.add(1026, "DUC-specific 5 bit 0 (EER)", 1, "REFUSED", "reason 12: TX refused")
    if d[5] & 2:
        L.add(1026, "DUC-specific 5 bit 1 (hardware CW)", 1, "OK", "B10.6")
    rate = u16(d, 14)
    L.add(1026, "DUC-specific 14-15 (DUC0 rate)", rate, "OK" if rate in (0, 192) else "REFUSED", "192 (0 read as 192)")
    L.add(1026, "DUC-specific 16 (DUC0 bits)", d[16], "OK" if d[16] in (0, 24) else "REFUSED", "24 (0 read as 24)")


class HpState:
    """High Priority numbers per host socket, split into sessions (a run 1 after a run 0, or the
    first packet, starts one): B11.6a numbers per session."""

    def __init__(self):
        self.sessions = []  # (host, [numbers])
        self.open = {}  # host -> index of its session, or absent after a stop

    def add(self, host, seq, run):
        i = self.open.get(host)
        if i is None and run:
            self.sessions.append((host, []))
            i = self.open[host] = len(self.sessions) - 1
        if i is not None:
            self.sessions[i][1].append(seq)
        if not run:
            self.open.pop(host, None)


def high_priority(L, d, st, host):
    if len(d) < 1444:
        L.add(1027, "High Priority length", len(d), "NOTE", "[P2] gives 1444 bytes")
    seq = u32(d, 0)
    st.add(host, seq, d[4] & 1)
    L.add(1027, "High Priority 4 bit 0 (run)", d[4] & 1, "OK", "B5.3, B5.4")
    if d[4] & 2:
        L.add(1027, "High Priority 4 bit 1 (PTT)", 1, "NOTE", "a TX request: keys only when armed (B10.1)")
    if d[4] & 0xFC:
        L.add(1027, "High Priority 4 bits 2-7", d[4] & 0xFC, "IGNORED", "never key (B5.9)")
    if d[5]:
        L.add(1027, "High Priority 5 (CWX, dot, dash)", d[5], "NOTE", "B10.5a: a TX request only with bit 0")
    if len(d) >= 13:
        L.add(1027, "High Priority 9-12 (DDC0 phase word)", f"{round(u32(d, 9) * 122880000 / 2**32)} Hz", "OK", "B6.8")
    if len(d) >= 329 and any(d[13:329]):
        L.add(1027, "High Priority 13-328 (DDC1-79 words)", "non-zero", "IGNORED", "one DDC")
    if len(d) >= 346:
        if u32(d, 329):
            L.add(1027, "High Priority 329-332 (DUC0 phase word)", "non-zero", "OK", "outside the TX ranges a request does not key")
        if d[345]:
            L.add(1027, "High Priority 345 (drive)", d[345], "OK", "P-PWR-1 pending")
    if len(d) >= 1444:
        for lo, hi, what in ((1396, 1397, "client control"), (1398, 1399, "CAT port"), (1400, 1400, "transverter, audio"),
                             (1401, 1401, "open-collector"), (1402, 1403, "Metis, Mercury att"), (1404, 1427, "Alex 2-7"),
                             (1428, 1435, "Alex 0-1"), (1436, 1441, "step att 2-7"), (1442, 1442, "step att ADC1"), (1443, 1443, "step att ADC0")):
            v = d[lo:hi + 1]
            if any(v):
                L.add(1027, f"High Priority {lo}-{hi} ({what})", v.hex(), "IGNORED", "Table B7-2")


def numbering(L, st):
    for host, n in st.sessions:
        if not n:
            continue
        if all(x == 0 for x in n):
            L.add(1027, "High Priority numbering (B11.6a), per session", "all 0", "NOTE", "unnumbered mode: the 10 ms edge rule protects PTT")
            continue
        bad = sum(1 for a, b in zip(n, n[1:]) if (b - a) % 2**32 == 0 or (b - a) % 2**32 >= 2**31 or b == 0)
        verdict = "OK" if bad == 0 and n[0] != 0 else "NOTE"
        L.add(1027, "High Priority numbering (B11.6a), per session", f"from {n[0]}, {'all newer' if bad == 0 else f'{bad} not newer'}",
              verdict, "numbered mode needs three newer non-zero numbers in a row")


def bursts(L, hp_times):
    """B2.3 host note (0054): port 1027 holds two High Priority packets and is read every 2 ms, so a
    third packet within 2 ms may be lost at the CH394, uncounted (a PTT or CWX edge in it with it).
    Times are the relay's receive times, per host socket."""
    for host, t in sorted(hp_times.items()):
        t.sort()
        n = sum(1 for a, b in zip(t, t[2:]) if b - a < 0.002)
        if n:
            L.add(1027, f"High Priority bursts from {host} (B2.3 host note)", f"{n}x three or more within 2 ms", "NOTE",
                  "at most two in 2 ms, else 1 ms apart: more may be lost at the CH394 without a count")
        else:
            L.add(1027, f"High Priority bursts from {host} (B2.3 host note)", "none", "OK", "at most two in 2 ms, else 1 ms apart")


def registers(L, d):
    for i in range(4, len(d) - 5, 6):
        a, v = struct.unpack(">HI", d[i:i + 6])
        if a == 0xFFFF or (a, v) == (0, 0):
            continue
        if a in READ_ONLY or a <= 0x00EE:
            L.add(7250, f"register read 0x{a:04x} (a write to a read-only register)", v, "OK", "B8.4a: answered with the value in force and READ_ONLY")
        elif a in REG:
            L.add(7250, f"register write {REG[a]}", f"0x{v:08x}" if a == 0x0201 else v, "OK", "B8.4, Table B8-2")
        else:
            L.add(7250, f"register write 0x{a:04x}", v, "NOTE", "not in Table B8-2: UNKNOWN_ADDRESS (B8.4)")


def main():
    p = argparse.ArgumentParser()
    p.add_argument("capture")
    p.add_argument("--name", default="the host")
    a = p.parse_args()
    L = List()
    st = HpState()
    back = collections.Counter()
    stream = collections.Counter()
    sent = collections.Counter()
    hp_times = collections.defaultdict(list)
    for line in open(a.capture):
        if line.startswith("#"):
            continue
        t, direction, rp, host, relay, n, hx = line.split()
        rp, d = int(rp), bytes.fromhex(hx)
        if direction == "R>H":
            back[rp] += 1
            if rp == 7250:
                for i in range(4, len(d) - 5, 6):
                    a_, v = struct.unpack(">HI", d[i:i + 6])
                    if a_ == 0x0101:
                        stream[f"DDC0 {'running' if v & 0x80 else 'stopped'} ({REASON.get(v & 0x7F, v & 0x7F)})"] += 1
            continue
        sent[rp] += 1
        if rp == 1024:
            if len(d) >= 5 and d[4] == 2:
                L.add(1024, "discovery request", f"{len(d)} bytes", "OK" if len(d) >= 60 else "NOTE", "B3.2")
            elif len(d) >= 5 and d[4] == 0:
                general(L, d)
            else:
                L.add(1024, "command byte 4", d[4] if len(d) > 4 else "short", "NOTE", "B3.9: other port-1024 commands")
        elif rp == 1025:
            ddc_specific(L, d)
        elif rp == 1026:
            duc_specific(L, d)
        elif rp == 1027:
            high_priority(L, d, st, host)
            hp_times[host].append(float(t))
        elif rp == 1028:
            L.add(1028, "DDC audio", f"{len(d)} bytes", "NOT-OPENED", "0017: no socket on 1028 (B11.9)")
        elif rp == 1029:
            L.add(1029, "DUC I&Q", f"{len(d)} bytes", "NOTE", "B10.7: discarded while tx bit 4 is 0 (duc_not_tx)")
        elif rp == 7250:
            registers(L, d)
        elif rp == 7251:
            L.add(7251, "management", f"{len(d)} bytes", "OK", "part A")
        else:
            L.add(rp, "packet to a port G7250 does not open", f"{len(d)} bytes", "NOT-OPENED", "B2.3")
    numbering(L, st)
    bursts(L, hp_times)
    print(f"# Compatibility list: {a.name} against the G7250-P2 spec (from {a.capture})")
    print(f"# host sent: " + ", ".join(f"{p}: {c}" for p, c in sorted(sent.items())))
    print(f"# target answered: " + ", ".join(f"{p}: {c}" for p, c in sorted(back.items())))
    for s, c in stream.items():
        print(f"# STREAM_STATUS seen: {s} ({c}x)")
    L.print()


if __name__ == "__main__":
    main()
