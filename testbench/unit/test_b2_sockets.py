"""T-B2-L01 and T-B2-L02 (B2.3 socket budget, from emu's sock.log with writes, 6918e639): the judging of one boot's entries and
the two tests against a fake log. No network. MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST."""
import copy
import unittest
from unittest import mock

from testbench import core, mgmt, p2, t_b2_sockets as B, t_mgmt

# socket -> local port of Table B2-1 (sockets 0 to 7)
SOCKETS = dict(enumerate([1024, 1025, 1026, 1027, 1029, 1035, 7250, 7251]))


def boot_entries(boot=2, t0=1000):
    """One clean bring-up: every socket's rxbuf and txbuf written first (B2.3: before any socket opens), then per socket
    mr and port written and OPEN; no later write."""
    out, t = [], t0
    for s, port in SOCKETS.items():
        for reg, val in zip(("rxbuf", "txbuf"), B.BUFFERS[port]):
            out.append({"t_us": t, "socket": s, "action": "WRITE", "reg": reg, "value": val, "boot": boot})
            t += 10
    for s, port in SOCKETS.items():
        rx, tx = B.BUFFERS[port]
        for reg, val in (("mr", 2), ("port", port)):
            out.append({"t_us": t, "socket": s, "action": "WRITE", "reg": reg, "value": val, "boot": boot})
            t += 10
        out.append({"t_us": t, "socket": s, "action": "OPEN", "port": port, "mode": "UDP", "mr": 2, "rxbuf": rx, "txbuf": tx,
                    "boot": boot})
        t += 10
    return out


def real_boot(boot=2, mode=lambda mr: mr):
    """The shape of emu's count (7 Dec): socket 7 first serves the DHCP client on port 68 (2 KB each way) and socket 0 the
    link-local probe in MACRAW (1 KB each way), the sizes written once; the table's ports open later on the same sockets,
    with their mode registers and ports written, not their sizes again."""
    out = []

    def w(t, sk, reg, val):
        out.append({"t_us": t, "socket": sk, "action": "WRITE", "reg": reg, "value": val, "boot": boot})

    def o(t, sk, act, port, mr, rx, tx):
        e = {"t_us": t, "socket": sk, "action": act, "port": port, "mode": mode(mr), "mr": mr, "boot": boot}
        if act == "OPEN":
            e.update(rxbuf=rx, txbuf=tx)
        out.append(e)

    for sk, port in SOCKETS.items():
        rx, tx = B.BUFFERS[port]
        if sk == 0:
            w(100, 0, "rxbuf", 1), w(101, 0, "txbuf", 1), w(102, 0, "mr", 4)
        elif sk == 7:
            w(110, 7, "rxbuf", 2), w(111, 7, "txbuf", 2), w(112, 7, "mr", 2), w(113, 7, "port", 68)
        else:
            w(120 + sk, sk, "rxbuf", rx), w(130 + sk, sk, "txbuf", tx)
    o(804_546, 7, "OPEN", 68, 2, 2, 2)
    o(2_000_000, 7, "CLOSE", 68, 2, 2, 2)
    o(6_152_375, 0, "OPEN", 0, 4, 1, 1)
    o(13_000_000, 0, "CLOSE", 0, 4, 1, 1)
    for i, (sk, port) in enumerate(SOCKETS.items()):
        rx, tx = B.BUFFERS[port]
        w(13_478_000 + 10 * i, sk, "mr", 2), w(13_478_001 + 10 * i, sk, "port", port)
        o(13_478_005 + 10 * i, sk, "OPEN", port, 2, rx, tx)
    return out


def borrow(start, length_us, boot=2):
    """The management socket (7) on port 68 for length_us: CLOSE, port write, OPEN 68, then CLOSE and OPEN 7251 again."""
    return [{"t_us": start, "socket": 7, "action": "CLOSE", "port": 7251, "mode": "UDP", "mr": 2, "boot": boot},
            {"t_us": start + 5, "socket": 7, "action": "WRITE", "reg": "port", "value": 68, "boot": boot},
            {"t_us": start + 10, "socket": 7, "action": "OPEN", "port": 68, "mode": "UDP", "mr": 2, "boot": boot},
            {"t_us": start + length_us, "socket": 7, "action": "CLOSE", "port": 68, "mode": "UDP", "mr": 2, "boot": boot},
            {"t_us": start + length_us + 5, "socket": 7, "action": "WRITE", "reg": "port", "value": 7251, "boot": boot},
            {"t_us": start + length_us + 10, "socket": 7, "action": "OPEN", "port": 7251, "mode": "UDP", "mr": 2, "boot": boot}]


def verdicts(res):
    return {n: ok for n, ok, _ in res}


class Buffers(unittest.TestCase):
    def test_a_clean_bring_up_passes_every_condition(self):
        res = B.judge_buffers(boot_entries())
        self.assertEqual([n for n, ok, d in res if not ok], [])
        self.assertEqual(len(res), 7)

    def test_a_size_written_after_another_socket_opened_fails_the_bring_up_order(self):
        e = boot_entries()
        late = next(x for x in e if x["socket"] == 6 and x.get("reg") == "rxbuf")
        late["t_us"] = next(x for x in e if x["action"] == "OPEN")["t_us"] + 1  # after socket 0's OPEN, before its own
        e.sort(key=lambda x: x["t_us"])
        v = verdicts(B.judge_buffers(e))
        self.assertFalse(v["Table B2-2's sizes of all eight sockets written before the first OPEN of any socket (bring-up order)"])
        self.assertTrue(v["each socket's receive and transmit sizes are written before its first OPEN"])

    def test_the_first_open_reporting_other_sizes_fails(self):
        e = boot_entries()
        next(x for x in e if x["action"] == "OPEN")["txbuf"] = 2
        self.assertFalse(verdicts(B.judge_buffers(e))["the first OPEN's own sizes are Table B2-2's for its socket"])

    def test_the_table_in_socket_order(self):
        self.assertEqual(B.SOCKET_BUF, [(1, 1), (2, 1), (1, 0), (4, 2), (4, 0), (0, 8), (2, 2), (2, 2)])

    def test_a_missing_transmit_size_before_the_open(self):
        e = [x for x in boot_entries() if not (x["socket"] == 3 and x.get("reg") == "txbuf")]
        bad = [n for n, ok, d in B.judge_buffers(e) if not ok]
        self.assertTrue(any("before its first OPEN" in n for n in bad), bad)

    def test_a_size_that_is_not_the_tables(self):
        e = boot_entries()
        for x in e:
            if x["socket"] == 1 and x.get("reg") == "rxbuf":
                x["value"] = 4
        v = verdicts(B.judge_buffers(e))
        self.assertFalse(v["the sizes per local port are those of Table B2-2"])
        self.assertFalse(v["every size is 0, 1, 2, 4, 8 or 16 KB and each direction sums to 16 KB"])

    def test_a_size_that_is_not_a_power_of_two(self):
        e = boot_entries()
        for x in e:
            if x["socket"] == 0 and x.get("reg") == "rxbuf":
                x["value"] = 3
        self.assertFalse(verdicts(B.judge_buffers(e))["every size is 0, 1, 2, 4, 8 or 16 KB and each direction sums to 16 KB"])

    def test_a_size_written_again_later_even_with_the_same_value(self):
        e = boot_entries() + [{"t_us": 90_000, "socket": 5, "action": "WRITE", "reg": "txbuf", "value": 8, "boot": 2}]
        self.assertFalse(verdicts(B.judge_buffers(e))["no size is written again later in the run"])

    def test_only_the_last_boot_is_judged(self):
        old = boot_entries(boot=1)
        old = [x for x in old if x.get("reg") != "txbuf"]  # a bad first boot
        self.assertEqual([n for n, ok, d in B.judge_buffers(old + boot_entries(boot=2)) if not ok], [])

    def test_an_open_that_reports_other_sizes(self):
        e = boot_entries()
        for x in e:
            if x.get("action") == "OPEN" and x["socket"] == 2:
                x["rxbuf"] = 2
        self.assertFalse(verdicts(B.judge_buffers(e))["each OPEN reports the sizes written"])

    def test_no_log_is_no_pass(self):
        self.assertFalse(all(ok for _, ok, _ in B.judge_buffers([])))


class RealShape(unittest.TestCase):
    """emu's count of 7 Dec 2026 (tb af4e182): L01 failed at sockets 0 and 7, L02 on 'other openings'."""

    def test_the_early_uses_of_sockets_0_and_7_are_not_judged_against_the_table(self):
        res = B.judge_buffers(real_boot())
        self.assertEqual([n for n, ok, d in res if not ok], [])
        self.assertIn("the first OPEN's own sizes are Table B2-2's for its socket", verdicts(res))  # socket 7 at 2, 2

    def test_a_table_port_that_never_opens_fails(self):
        e = [x for x in real_boot() if not (x["socket"] == 3 and x["action"] == "OPEN")]
        self.assertFalse(verdicts(B.judge_buffers(e))["the sizes per local port are those of Table B2-2"])

    def test_a_wrong_size_on_a_table_port_still_fails(self):
        e = real_boot()
        for x in e:
            if x["socket"] == 3 and x.get("reg") == "rxbuf":
                x["value"] = 2
        self.assertFalse(verdicts(B.judge_buffers(e))["the sizes per local port are those of Table B2-2"])

    def test_the_budget_with_the_dhcp_and_macraw_uses(self):
        res = B.judge_budget(real_boot())
        self.assertEqual([n for n, ok, d in res if not ok], [])

    def test_the_protocol_is_read_from_the_raw_mr_byte_whatever_mode_holds(self):
        for mode in (lambda mr: mr, lambda mr: "", lambda mr: None, lambda mr: "udp" if mr == 2 else "raw"):
            self.assertEqual([n for n, ok, d in B.judge_budget(real_boot(mode=mode)) if not ok], [], mode(2))
            self.assertEqual([n for n, ok, d in B.judge_buffers(real_boot(mode=mode)) if not ok], [], mode(2))

    def test_a_third_early_opening_fails(self):
        e = real_boot() + [{"t_us": 9_000_000, "socket": 5, "action": "OPEN", "port": 4000, "mode": 2, "mr": 2, "boot": 2}]
        self.assertFalse(verdicts(B.judge_budget(e))["only two other openings: the management socket on port 68 and socket 0 in MACRAW"])


class Budget(unittest.TestCase):
    def test_eight_sockets_and_a_borrow_of_1_8_s(self):
        res = B.judge_budget(boot_entries() + borrow(50_000, 1_800_000))
        self.assertEqual([n for n, ok, d in res if not ok], [])

    def test_a_borrow_of_2_5_s_fails(self):
        v = verdicts(B.judge_budget(boot_entries() + borrow(50_000, 2_500_000)))
        self.assertFalse(v["a borrow of the management socket lasts at most 2 s"])

    def test_a_ninth_socket_on_port_1028(self):
        e = boot_entries() + [{"t_us": 60_000, "socket": 3, "action": "CLOSE", "port": 1027, "mode": "UDP", "mr": 2, "boot": 2},
                              {"t_us": 60_010, "socket": 3, "action": "OPEN", "port": 1028, "mode": "UDP", "mr": 2, "boot": 2}]
        v = verdicts(B.judge_budget(e))
        self.assertFalse(v["with P2 up exactly 8 sockets are open, in UDP mode, one per local port of Table B2-1 (none on 1028 or 1036 and up)"])
        self.assertFalse(v["only two other openings: the management socket on port 68 and socket 0 in MACRAW"])

    def test_a_second_socket_on_a_port(self):
        e = boot_entries() + [{"t_us": 60_000, "socket": 3, "action": "OPEN", "port": 7250, "mode": "UDP", "mr": 2, "boot": 2}]
        self.assertFalse(verdicts(B.judge_budget(e))["no ninth socket and no second socket on any port"])

    def test_socket_0_in_macraw_is_allowed_and_is_no_udp_socket(self):
        e = boot_entries()
        e = [x for x in e if not (x["socket"] == 0 and x.get("action") == "OPEN")]
        macraw = [{"t_us": 10, "socket": 0, "action": "OPEN", "port": 0, "mode": "MACRAW", "mr": 4, "boot": 2},
                  {"t_us": 20, "socket": 0, "action": "CLOSE", "port": 0, "mode": "MACRAW", "mr": 4, "boot": 2}]
        udp0 = [{"t_us": 900, "socket": 0, "action": "OPEN", "port": 1024, "mode": "UDP", "mr": 2, "boot": 2}]
        v = verdicts(B.judge_budget(macraw + e + udp0))
        self.assertTrue(v["only two other openings: the management socket on port 68 and socket 0 in MACRAW"])

    def test_the_mode_from_the_raw_byte_where_no_name_is_given(self):
        self.assertTrue(B.is_udp({"mr": 2}))
        self.assertTrue(B.is_macraw({"mr": 0x44}))
        self.assertFalse(B.is_udp({"mr": 1}))

    def test_a_port_moved_by_a_general_packet(self):
        e = boot_entries() + borrow(50_000, 1_800_000)
        self.assertEqual(B.moved_after(e, 40_000), [])  # a borrow writes 68 and 7251: no move
        e += [{"t_us": 70_000, "socket": 4, "action": "WRITE", "reg": "port", "value": 2004, "boot": 2}]
        self.assertEqual([x["value"] for x in B.moved_after(e, 40_000)], [2004])
        self.assertEqual(B.moved_after(e, 80_000), [])


class Tests(unittest.TestCase):
    def run_test(self, fn, entries, fixtures=("sock.log", "power.cycle", "hw.observe")):
        ctx = core.Ctx({"radio": {"ip": "127.0.0.1"}, "fixtures": list(fixtures)})
        calls = []

        def fx(op, **a):
            calls.append((op, a))
            return {"t_us": 30_000} if op == "hw.observe" else {}

        ctx.fixture = fx
        host = mock.MagicMock()
        host.__enter__.return_value = host
        with mock.patch.object(p2, "Host", return_value=host), mock.patch.object(p2, "wait_reachable", lambda *a, **k: 0.1), \
                mock.patch.object(mgmt, "Mgmt", mock.MagicMock()), mock.patch.object(mgmt, "stats", lambda c: {"x": 1}), \
                mock.patch.object(t_mgmt, "sock_log_read", lambda c, judge=True: copy.deepcopy(entries)), \
                mock.patch.object(core.Ctx, "net", mock.Mock()):
            fn(ctx)
        return ctx, calls

    def test_l01_starts_the_log_with_writes_before_the_power_cycle_and_stops_it(self):
        ctx, calls = self.run_test(B.t_b2_l01, boot_entries())
        ops = [(o, a.get("action")) for o, a in calls]
        self.assertEqual(ops[:2], [("sock.log", "start"), ("power.cycle", None)])
        self.assertEqual(calls[0][1].get("writes"), True)
        self.assertEqual(ops[-1], ("sock.log", "stop"))
        self.assertEqual([c["name"] for c in ctx.checks if not c["ok"]], [])
        self.assertEqual(len(ctx.parts), 1)

    def test_l01_fails_on_a_size_written_twice(self):
        e = boot_entries() + [{"t_us": 90_000, "socket": 5, "action": "WRITE", "reg": "txbuf", "value": 8, "boot": 2}]
        ctx, _ = self.run_test(B.t_b2_l01, e)
        self.assertEqual([c["name"] for c in ctx.checks if not c["ok"]], ["no size is written again later in the run"])

    def test_l01_without_writes_in_the_log_is_no_pass(self):
        ctx, _ = self.run_test(B.t_b2_l01, [x for x in boot_entries() if x["action"] != "WRITE"])
        self.assertIn("sock.log holds WRITE entries of the last boot", [c["name"] for c in ctx.checks if not c["ok"]])

    def test_l02_passes_on_a_clean_log(self):
        ctx, _ = self.run_test(B.t_b2_l02, boot_entries() + borrow(10_000, 1_800_000))
        self.assertEqual([c["name"] for c in ctx.checks if not c["ok"]], [])

    def test_l02_fails_when_a_general_packet_moved_a_port(self):
        e = boot_entries() + [{"t_us": 50_000, "socket": 2, "action": "WRITE", "reg": "port", "value": 2002, "boot": 2}]
        ctx, _ = self.run_test(B.t_b2_l02, e)
        self.assertEqual(len([c for c in ctx.checks if not c["ok"]]), 1)

    def test_l02_without_a_clock_names_a_part(self):
        ctx, _ = self.run_test(B.t_b2_l02, boot_entries(), fixtures=("sock.log", "power.cycle"))
        self.assertTrue(any("not judged, no hw.observe clock" in p for p in ctx.parts), ctx.parts)

    def test_without_sock_log_or_power_cycle_a_skip(self):
        for missing in ("sock.log", "power.cycle"):
            ctx = core.Ctx({"radio": {"ip": "127.0.0.1"}, "fixtures": [f for f in ("sock.log", "power.cycle") if f != missing]})
            with self.assertRaises(core.Skip):
                B.need_log(ctx)


if __name__ == "__main__":
    unittest.main()
