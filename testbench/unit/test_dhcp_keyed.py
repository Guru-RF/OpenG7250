"""T-A1-35 (A1.11a): the drop order judged from the owner's pushes, the cases, and the skip without the emulator's DHCP
server (the reference model has none). No network. MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST."""
import unittest
from unittest import mock

from testbench import core, t_dhcp_keyed as D
from testbench.p2 import TX_ARM_STATE, TX_STATE

ARMED_KEYED = [(TX_STATE, 1), (TX_ARM_STATE, 1)]


class Drop(unittest.TestCase):
    def test_unkey_then_drop_session_changed(self):
        ok, reason, _ = D.judge_drop(ARMED_KEYED + [(TX_STATE, 0), (TX_ARM_STATE, 9 << 16)])
        self.assertEqual((ok, reason), (True, 9))

    def test_drop_before_unkey_fails(self):
        self.assertFalse(D.judge_drop([(TX_ARM_STATE, 9 << 16), (TX_STATE, 0)])[0])

    def test_no_drop(self):
        self.assertEqual(D.judge_drop(ARMED_KEYED)[:2], (False, None))

    def test_cases(self):
        self.assertEqual([t for _, _, t in D.CASES], ["moves", "stops", "stops", "stops", "kept"])
        self.assertGreater(D.EVENT_S, D.LEASE_S)  # the lease's end shows within the watch


class Skips(unittest.TestCase):
    def test_no_dhcp_server(self):
        ctx = core.Ctx({"kind": "refmodel", "radio": {"ip": "x"}, "fixtures": ["power.cycle", "net.endpoint"]})
        with self.assertRaises(core.Skip) as e:
            D.t_a1_35(ctx)
        self.assertIn("dhcp.server", str(e.exception))

    def test_registered_whole(self):
        import testbench.__main__  # noqa: F401
        self.assertTrue(core.REGISTRY["T-A1-35"].whole)


def bias(t, ch, v):
    return {"kind": "pa_dac", "t_us": t, "channel": ch, "value": v}


def wr(t, value, reg="source_ip", boot=1):
    return {"t_us": t, "socket": None, "action": "WRITE", "reg": reg, "value": value, "boot": boot}


# keyed at 1000 us (bias channel 2 at 300); the bias at 0 at 40 000 us: RF gone (fw-m3, ek23)
TRACE = [{"kind": "boot", "t_us": 0}, bias(1000, 2, 300), bias(40_000, 2, 0)]


class AddrVsRfOff(unittest.TestCase):
    def judged(self, entries, guard_us=0, events=TRACE, since=2000, old="10.0.0.5"):
        return D.addr_vs_rf_off(events, entries, since, old, guard_us, 2000)

    def test_dotted(self):
        self.assertEqual([D.dotted(v) for v in ("10.0.0.7", 0x0A000007, [10, 0, 0, 7], b"\x0a\x00\x00\x07", "x", None)],
                         ["10.0.0.7"] * 4 + [None, None])

    def test_write_after_rf_off_passes(self):
        out = self.judged([wr(100, "10.0.0.5"), wr(40_200, "10.0.0.7")])
        self.assertEqual([ok for _, ok, _ in out], [True, True])
        self.assertIn("10.0.0.7 written at 40200 us", out[1][2])

    def test_write_while_keyed_fails(self):
        self.assertFalse(self.judged([wr(32_500, "10.0.0.7")])[1][1])  # 7.5 ms before the bias reached 0
        self.assertTrue(self.judged([wr(33_000, "10.0.0.7")])[1][1])  # within tol 2 ms + ORDER_US 5 ms

    def test_guard_time_not_added_again(self):
        # fw-m3 (13 Dec, ek23): on a guard-time build the bias reaches 0 at RF gone, the unkey plus t_rf_off; the
        # write right after the bias at 0 passes, as it did not with t_rf_off added (ek23: 'RF gone' at bias 0 + 30 ms)
        out = self.judged([wr(40_100, "10.0.0.7")], guard_us=30_000)
        self.assertTrue(out[1][1])
        self.assertIn("the unkey about t_rf_off (30 ms) before", out[1][2])
        self.assertFalse(self.judged([wr(20_000, "10.0.0.7")], guard_us=30_000)[1][1])

    def test_old_value_and_other_regs_ignored(self):
        out = self.judged([wr(6000, "10.0.0.5"), wr(6000, "255.255.0.0", reg="subnet"), wr(7000, "10.0.0.7")])
        self.assertIn("written at 7000 us", out[1][2])

    def test_no_write_is_none(self):
        out = self.judged([wr(6000, "10.0.0.5")])
        self.assertIsNone(out[1][1])

    def test_last_boot_only(self):
        # a write of boot 1 with a later t_us than the window must not count when boot 2 is the test's
        out = self.judged([wr(9000, "10.0.0.7", boot=1), wr(6000, "10.0.0.7", boot=2)])
        self.assertIn("written at 6000 us", out[1][2])

    def test_trace_from_last_boot(self):
        # an earlier boot's events (t_us restarted) do not leave the bias on
        ev = [{"kind": "boot", "t_us": 0}, bias(9000, 7, 500), {"kind": "boot", "t_us": 0}] + TRACE[1:]
        out = self.judged([wr(40_200, "10.0.0.7")], events=ev)
        self.assertEqual([ok for _, ok, _ in out], [True, True])

    def test_not_keyed_at_start(self):
        self.assertFalse(self.judged([wr(6000, "10.0.0.7")], since=500)[0][1])


class FakeCtx:
    def __init__(self, fixtures, params=None, trace=None):
        self.endpoint = {"fixtures": fixtures, "emulator": {"build_prf3": "mode1"}}
        self.params, self.parts, self.checks, self.calls = params or {}, [], [], []
        self.trace_file, self.entries = trace, []

    def fixture(self, name, **kw):
        self.calls.append((name, kw))
        if name == "hw.observe":
            return {"t_us": 2000}
        if name == "sock.log" and kw.get("action") == "read":
            return {"entries": self.entries, "count": len(self.entries), "dropped": 0}
        return {}

    def part(self, text):
        self.parts.append(text)

    def check(self, name, ok, detail=""):
        self.checks.append((name, ok, detail))
        return ok


class Timing(unittest.TestCase):
    def setUp(self):
        from unittest import mock
        p = mock.patch.object(D, "ADDR_WAIT_S", 0.01)  # the fake's hw.observe stands still: the host cap ends it
        p.start()
        self.addCleanup(p.stop)

    def test_part_without_sock_log(self):
        c = FakeCtx(["hw.trace", "hw.observe"])
        t = D.AddrTiming(c, "x")
        t.start()
        t.judge("10.0.0.5")
        self.assertEqual(c.calls, [])
        self.assertIn("needs sock.log", c.parts[0])

    def trace(self):
        import json, os, tempfile
        fd, path = tempfile.mkstemp(suffix=".jsonl")
        with os.fdopen(fd, "w") as f:
            f.write("\n".join(json.dumps(dict(e, seq=i)) for i, e in enumerate(TRACE)))
        self.addCleanup(os.remove, path)
        return path

    def test_emulator_guard_time(self):
        c = FakeCtx(["sock.log", "hw.trace", "hw.observe"], trace=self.trace())
        t = D.AddrTiming(c, "x")
        t.start()
        self.assertEqual(c.calls[0], ("sock.log", {"action": "start", "writes": True}))
        c.entries = [wr(20_000, "10.0.0.7")]  # 20 ms before the bias reached 0 (RF gone)
        t.judge("10.0.0.5")
        self.assertIn(("sock.log", {"action": "stop"}), c.calls)
        last = c.checks[-1]
        self.assertEqual((last[0], last[1]), ("x: the address applied only after RF is gone (sock.log WRITE against "
                                              "hw.trace)", False))

    def test_given_up_without_write_is_a_part(self):
        c = FakeCtx(["sock.log", "hw.trace", "hw.observe"], trace=self.trace())
        t = D.AddrTiming(c, "x")
        t.start()
        t.judge("10.0.0.5", required=False)
        self.assertIn("not timed", c.parts[0])
        t.start()
        t.judge("10.0.0.5")
        self.assertFalse(c.checks[-1][1])

    def test_rows_have_no_standing_part(self):
        import inspect
        from testbench import t_radio_bodies as R
        self.assertNotIn("needs the emulator's sock.log", inspect.getsource(R.t_a1_30))
        self.assertNotIn("needs the emulator's sock.log", inspect.getsource(D.t_a1_35))


class WaitAddrWrite(unittest.TestCase):
    """emu's ek26 (14 Dec): the image applied the address 6 ms after the bench had read and stopped sock.log; the
    bench now reads until the write comes, or t_reset_wait + 0.5 s of radio time after the drop."""

    def ctx(self, writes_at_read: int, clock_step_us: int = 50_000):
        from unittest import mock

        class C(FakeCtx):
            reads, t = 0, 2000

            def fixture(s, name, **kw):
                if name == "hw.observe":
                    s.t += clock_step_us
                    return {"t_us": s.t}
                if name == "sock.log" and kw.get("action") == "read":
                    s.reads += 1
                    s.entries = [wr(32_849, "10.0.0.7")] if s.reads >= writes_at_read else []
                return FakeCtx.fixture(s, name, **kw)
        p = mock.patch("testbench.p2.radio_pause", lambda *a, **k: None)
        p.start()
        self.addCleanup(p.stop)
        return C(["sock.log", "hw.trace", "hw.observe"])

    def test_reads_until_the_write_comes(self):
        c = self.ctx(writes_at_read=4)
        got = D.wait_addr_write(c, 2000, "10.0.0.5")
        self.assertEqual([D.dotted(e["value"]) for e in got], ["10.0.0.7"])
        self.assertEqual(c.reads, 5)  # 3 without it, the 4th with it, then the read for the judgement

    def test_stops_at_the_radio_time_bound(self):
        c = self.ctx(writes_at_read=10_000)
        self.assertEqual(D.wait_addr_write(c, 2000, "10.0.0.5", wait_s=0.5), [])
        self.assertLess(c.reads, 15)  # 0.5 s at 50 ms of radio time per clock read

    def test_a_write_of_the_old_address_does_not_end_it(self):
        c = self.ctx(writes_at_read=10_000)
        c.entries = [wr(3_000, "10.0.0.5")]
        self.assertEqual(D.addr_write_after(c.entries, 2000, "10.0.0.5"), None)


class Leases(unittest.TestCase):
    def run_leased(self, ip):
        from unittest import mock
        ctx = FakeCtx(["dhcp.server", "power.cycle"])
        with mock.patch.object(D, "wait_reachable"), mock.patch.object(D, "reread_endpoint"), \
                mock.patch("testbench.t_linklocal.current_ip", return_value=ip):
            return D.leased(ctx)

    def test_any_address_of_the_server_is_a_lease(self):
        # 1aa884f7-emu-keys: after the renewal case the server granted the radio's last address again
        self.assertEqual(self.run_leased("192.168.73.20"), "192.168.73.20")
        self.assertEqual(self.run_leased("192.168.73.10"), "192.168.73.10")

    def test_other_subnet_is_no_lease(self):
        self.assertIsNone(self.run_leased("169.254.3.4"))
        self.assertIsNone(self.run_leased(None))

    def test_other_differs_from_the_lease(self):
        self.assertEqual(D.other_than("192.168.73.10"), "192.168.73.20")
        self.assertEqual(D.other_than("192.168.73.20"), "192.168.73.21")


class A130OnEmulator(unittest.TestCase):
    def test_catalogue_names_the_emulator(self):
        import json
        from pathlib import Path as P
        cat = json.loads((P(__file__).resolve().parents[1] / "catalogue" / "catalogue.json").read_text())
        rows = cat["tests"] if isinstance(cat, dict) else cat
        row = next(x for x in rows if x.get("id") == "T-A1-30")
        self.assertIn("emulator", row["also"])

    def test_locked_image_skips_before_the_session(self):
        from unittest import mock
        from testbench import t_radio_bodies as R
        ctx = core.Ctx({"kind": "emulator", "radio": {"ip": "x"}, "fixtures": []})
        with mock.patch.object(R, "Host"), mock.patch("testbench.t_emu_a3.tx_path", return_value=False), \
                mock.patch("testbench.t_mgmt.secret_of") as sec:
            with self.assertRaises(core.Skip) as e:
                R.t_a1_30(ctx)
        self.assertIn("does not key", str(e.exception))
        sec.assert_not_called()


class OnePush(unittest.TestCase):
    """emu (1aa884f7, renewal case): one push carried 0x0202 TX_ARM_STATE (dropped, reason 9) and then 0x0203
    TX_STATE (unkeyed), in ascending address order: the spec orders the acts, not the registers of one push."""

    def pushes(self, *datagrams):
        import struct
        from unittest import mock
        from testbench import t_radio_bodies as R
        h = mock.MagicMock()
        h.recv.return_value = [(1025, b"\x00\x00\x00\x01" + b"".join(struct.pack(">HI", a, v) for a, v in d), 0.0)
                               for d in datagrams]
        return R.queued_pushes(h)

    def test_one_push_drop_listed_first_passes(self):
        got = self.pushes([(0x0200, 0), (TX_ARM_STATE, 0x01090000), (TX_STATE, 0x00050010)])
        ok, reason, detail = D.judge_drop(got)
        self.assertEqual((ok, reason), (True, 9))
        self.assertIn("one push", detail)

    def test_separate_pushes_drop_first_fails(self):
        got = self.pushes([(TX_ARM_STATE, 0x01090000)], [(TX_STATE, 0x00050010)])
        self.assertEqual(D.judge_drop(got)[0], False)

    def test_separate_pushes_unkey_first_passes(self):
        got = self.pushes([(TX_STATE, 0x00050010)], [(TX_ARM_STATE, 0x01090000)])
        self.assertEqual(D.judge_drop(got)[:2], (True, 9))

    def test_pushes_of_two_reads_stay_apart(self):
        from testbench import t_radio_bodies as R
        a = self.pushes([(TX_ARM_STATE, 0x01090000)])
        b = self.pushes([(TX_STATE, 0x00050010)])
        self.assertEqual(R.unkey_then_drop(a + b), (False, "drop first"))

    def test_drop_order_check_text(self):
        from testbench import t_radio_bodies as R
        c = FakeCtx([])
        R.drop_order(c, "x", self.pushes([(TX_ARM_STATE, 0x01090000), (TX_STATE, 0x00050010)]), None)
        self.assertTrue(c.checks[0][1])


def fl(t, op="program"):
    return {"op": op, "t_us": t, "result": "ok"}


def mg(t, cmd=33, port=7251, d="from_radio"):
    head = (0x47374D47).to_bytes(4, "big") + bytes(8) + cmd.to_bytes(2, "big") + bytes(2)
    return {"dir": d, "radio_port": port, "t_us": t, "head": head.hex(), "peer": "10.0.0.2:5000"}


class StoreReply(unittest.TestCase):
    """T-A1-30 by spec 17aa837f: unkey and disarm, RF gone, the store write, the reply; never before RF gone. TRACE:
    keyed from 1 ms, the bias at 0 (RF gone) at 40 ms; TOL_US + ORDER_US in the image's favour."""

    def judged(self, flash, net, since=2000, tol=1000):
        return {n: (ok, d) for n, ok, d in D.store_reply_vs_rf_gone(TRACE, flash, net, since, tol)}

    def oks(self, r):
        return [ok for ok, _ in r.values()]

    def test_in_order_passes(self):
        r = self.judged([fl(41_000, "erase"), fl(45_000), fl(46_000)], [mg(3_000, cmd=1), mg(47_000)])
        self.assertEqual(self.oks(r), [True, True, True], r)

    def test_a_store_write_before_rf_gone_fails(self):
        r = self.judged([fl(20_000), fl(21_000)], [mg(47_000)])
        self.assertEqual(self.oks(r), [False, True, True], r)

    def test_a_reply_before_rf_gone_fails(self):
        # 0022's old order (reply, then RF gone): the reply 10 ms after the key
        r = self.judged([fl(41_000)], [mg(12_000)])
        self.assertFalse(r["the reply not before RF gone (net.log against hw.trace)"][0])

    def test_the_reply_before_the_store_write_fails(self):
        r = self.judged([fl(43_000), fl(46_000)], [mg(42_000)])
        self.assertFalse(r["the store write, then the reply (B2.3: the reply after the flash work)"][0])

    def test_a_store_write_after_the_reply_fails(self):
        r = self.judged([fl(41_000), fl(50_000)], [mg(45_000)])
        ok, d = r["the store write, then the reply (B2.3: the reply after the flash work)"]
        self.assertFalse(ok)
        self.assertIn("1 ending after the reply", d)

    def test_a_program_still_running_at_the_reply_fails(self):
        # emu: a program's t_us is the end of its first word, t_last_us of its last
        r = self.judged([dict(fl(41_000), t_last_us=46_000)], [mg(45_000)])
        self.assertFalse(r["the store write, then the reply (B2.3: the reply after the flash work)"][0])
        r = self.judged([dict(fl(41_000), t_last_us=44_000), dict(fl(42_000, "erase"), t_end_us=44_500)], [mg(45_000)])
        self.assertEqual(self.oks(r), [True, True, True], r)

    def test_flash_end(self):
        self.assertEqual([D.flash_end(e) for e in (fl(5), dict(fl(5), t_last_us=9), dict(fl(5, "erase"), t_end_us=7))],
                         [5, 9, 7])

    def test_within_the_margin_passes(self):
        # the store write 4 ms before the bias at 0 (between RF gone and the bias at 0, ek23: 2.1 ms)
        r = self.judged([fl(36_000)], [mg(37_000)])
        self.assertEqual(self.oks(r), [True, True, True], r)

    def test_the_challenge_and_other_ports_are_not_the_reply(self):
        r = self.judged([fl(41_000)], [mg(3_000, cmd=1), mg(4_000, port=7250), mg(5_000, d="to_radio"), mg(44_000)])
        self.assertIn("reply sent at 44000 us", r["the reply not before RF gone (net.log against hw.trace)"][1])

    def test_nothing_seen_is_none(self):
        r = self.judged([], [])
        self.assertEqual(self.oks(r), [None, None])

    def test_mgmt_cmd(self):
        self.assertEqual((D.mgmt_cmd(mg(0)), D.mgmt_cmd({"head": "00"}), D.mgmt_cmd({})), (33, None, None))

    def test_store_timing_is_a_part_without_its_fixtures(self):
        ctx = core.Ctx({"kind": "refmodel", "model": {}, "radio": {"ip": "x"}, "fixtures": ["net.log"]})
        t = D.StoreTiming(ctx, "x")
        t.start()
        t.judge()
        self.assertEqual(t.missing, ["flash.log", "hw.trace", "hw.observe"])
        self.assertTrue(any("needs flash.log, hw.trace, hw.observe" in p for p in ctx.parts))


class OldAddress(unittest.TestCase):
    """T-A1-35's 'nothing answers at the old address' where the endpoint has radio.connect (the emulator): through
    radio.former and judged by net.log (openg7250, 13 Dec); emu's 1aa884f7: the probe through radio.connect reached .20."""

    OLD = "192.168.73.10"
    EP = {"kind": "emulator", "fixtures": ["net.log", "net.endpoint"],
          "radio": {"ip": "192.168.73.20", "connect": {"1024": "127.0.0.1:1024", "7251": "127.0.0.1:7251"}}}

    def ctx(self, former=True, netlog=True, formers=None):
        import copy
        ep = copy.deepcopy(self.EP)
        if not netlog:
            ep["fixtures"] = ["net.endpoint"]
        c = core.Ctx(ep)
        answer = copy.deepcopy(ep)
        if former:
            answer["radio"]["former"] = {"ip": self.OLD, "connect": {"1024": "127.0.0.1:1324", "7251": "127.0.0.1:7551"}}
        if formers is not None:
            answer["radio"]["formers"] = formers
        self.calls = []

        def fix(op, **a):
            self.calls.append((op, a.get("action")))
            if op == "net.endpoint":
                return copy.deepcopy(answer)
            if op == "net.log" and a.get("action") == "read":
                return {"entries": self.entries, "count": len(self.entries), "dropped": 0}
            return {}
        c.fixture = fix
        return c

    def run_it(self, c, entries, answers=False):
        from unittest import mock
        self.entries = entries
        host = mock.MagicMock()
        host.__enter__.return_value = host
        host.port = 50001
        host.discover.return_value = [b"x"] if answers else []
        mg = mock.MagicMock()
        mg.__enter__.return_value = mg
        mg.port = 50002
        mg.req.return_value = None
        with mock.patch.object(D, "Host", return_value=host) as H, mock.patch("testbench.mgmt.Mgmt", return_value=mg), \
                mock.patch("testbench.core.radio_poll", side_effect=lambda ctx, s, probe, every=0.0: (probe(), s, False)):
            D.old_address_silent(c, None, self.OLD, "x")
        return H

    def drop(self, port, reason="not our address"):
        return {"dir": "dropped", "peer": f"10.0.0.1:{port}", "reason": reason, "radio_port": 1024}

    def test_probes_go_through_former_and_are_dropped(self):
        c = self.ctx()
        H = self.run_it(c, [self.drop(50001), self.drop(50002)])
        self.assertEqual(H.call_args[0][0].radio_ip, self.OLD)
        self.assertTrue(all(ok for _, ok, *r in [(x["name"], x["ok"]) for x in c.checks]), c.checks)
        self.assertIn(("net.log", "start"), self.calls)

    def test_a_probe_taken_fails(self):
        c = self.ctx()
        self.run_it(c, [self.drop(50001), {"dir": "to_radio", "peer": "10.0.0.1:50002", "radio_port": 7251}])
        bad = [x["name"] for x in c.checks if not x["ok"]]
        self.assertTrue(any("none of the probes" in b for b in bad), c.checks)

    def test_an_answer_fails(self):
        c = self.ctx()
        self.run_it(c, [self.drop(50001)], answers=True)
        self.assertTrue(any("through radio.former" in x["name"] and not x["ok"] for x in c.checks), c.checks)

    def test_other_peers_do_not_count(self):
        c = self.ctx()
        self.run_it(c, [{"dir": "to_radio", "peer": "192.168.73.1:67", "radio_port": 68}])
        bad = [x["name"] for x in c.checks if not x["ok"]]
        self.assertEqual(len(bad), 1, c.checks)  # no drop seen; the DHCP server's datagram is not a probe
        self.assertIn("dropped as 'not our address'", bad[0])

    def test_no_former_is_a_part(self):
        c = self.ctx(former=False)
        self.run_it(c, [])
        self.assertIn("names no radio.former", c.parts[0])
        self.assertEqual(c.checks, [])

    FIRST = "192.168.73.5"

    def formers(self, current_first=False):
        return [{"ip": self.FIRST, "current": current_first, "connect": {"1024": "127.0.0.1:1124", "7251": "127.0.0.1:7351"}},
                {"ip": self.OLD, "current": False, "connect": {"1024": "127.0.0.1:1324", "7251": "127.0.0.1:7551"}},
                {"ip": "192.168.73.20", "current": True, "connect": {"1024": "127.0.0.1:1024", "7251": "127.0.0.1:7251"}}]

    def test_a_second_earlier_address_through_formers(self):
        """emu/bench 85e97f47, ek27: radio.former names only the last earlier address; radio.formers every one."""
        c = self.ctx(former=True, formers=self.formers())
        self.entries = [self.drop(50001), self.drop(50002)]
        from unittest import mock
        host = mock.MagicMock()
        host.__enter__.return_value = host
        host.port, host.discover.return_value = 50001, []
        mg = mock.MagicMock()
        mg.__enter__.return_value = mg
        mg.port, mg.req.return_value = 50002, None
        with mock.patch.object(D, "Host", return_value=host) as H, mock.patch("testbench.mgmt.Mgmt", return_value=mg), \
                mock.patch("testbench.core.radio_poll", side_effect=lambda ctx, s, probe, every=0.0: (probe(), s, False)):
            D.old_address_silent(c, None, self.FIRST, "x")
        self.assertEqual(c.parts, [])
        net = H.call_args[0][0]
        self.assertEqual((net.radio_ip, net.connect[1024]), (self.FIRST, ("127.0.0.1", 1124)))
        self.assertTrue(all(x["ok"] for x in c.checks), c.checks)

    def test_formers_first_then_former(self):
        from testbench import t_dhcpmode
        c = self.ctx(former=True, formers=self.formers())
        D.reread_endpoint(c)
        self.assertEqual(t_dhcpmode.former_net_for(c, self.OLD).radio_ip, self.OLD)
        self.assertEqual(t_dhcpmode.former_net_for(c, self.FIRST).radio_ip, self.FIRST)
        self.assertIsNone(t_dhcpmode.former_net_for(c, "192.168.73.20"), "the current address is no former one")
        c = self.ctx(former=True, formers=self.formers(current_first=True))
        D.reread_endpoint(c)
        self.assertIsNone(t_dhcpmode.former_net_for(c, self.FIRST), "an entry marked current is not used")
        c = self.ctx(former=True)
        D.reread_endpoint(c)
        self.assertEqual(t_dhcpmode.former_net_for(c, self.OLD).radio_ip, self.OLD, "without radio.formers: radio.former")
        self.assertIsNone(t_dhcpmode.former_net_for(c, self.FIRST))

    def test_no_netlog_is_a_part(self):
        c = self.ctx(netlog=False)
        self.run_it(c, [])
        self.assertIn("no net.log", c.parts[0])

    def test_without_connect_probes_directly(self):
        from unittest import mock
        c = core.Ctx({"kind": "refmodel", "radio": {"ip": "x"}, "fixtures": []})
        with mock.patch("testbench.t_stored.silent_at") as sa:
            D.old_address_silent(c, "NET", self.OLD, "x")
        sa.assert_called_once()
        self.assertEqual(sa.call_args[0][1], "NET")


class BootOfTheEvent(unittest.TestCase):
    """Count of dedd9601 (emu): the bias up from the key at 5.459 s past the event at 5.653 s, then the image's own
    reset at 10.68 s before the judge read the trace; the last boot was then the one after the reset, whose t_us lay
    before the event's, and 'keyed when the event came' failed with the bias up. Judged in the boot current at start."""
    EVENTS = [{"kind": "boot", "t_us": 0}, bias(5_458_954, 2, 1), bias(5_458_960, 7, 2),
              {"kind": "pa_dac_reset", "t_us": 10_681_381}, {"kind": "boot", "t_us": 0}, bias(1_000, 2, 0)]

    def keyed(self, boots):
        out = D.addr_vs_rf_off(self.EVENTS, [], 5_653_264, "10.0.0.5", 0, 2000, boots)
        return out[0][1]

    def test_the_boot_at_start(self):
        self.assertTrue(self.keyed(1))

    def test_the_last_boot_was_wrong(self):
        self.assertFalse(self.keyed(None), "the old reading: the boot after the reset")

    def test_slices(self):
        ev = [{"kind": "x", "t_us": 1}, {"kind": "boot", "t_us": 0}, {"kind": "y", "t_us": 2}, {"kind": "boot", "t_us": 0},
              {"kind": "z", "t_us": 3}]
        self.assertEqual([e["kind"] for e in D.this_boot(ev, 0)], ["x"], "before the first boot event")
        self.assertEqual([e["kind"] for e in D.this_boot(ev, 1)], ["boot", "y"])
        self.assertEqual([e["kind"] for e in D.this_boot(ev, 2)], ["boot", "z"])
        self.assertEqual([e["kind"] for e in D.this_boot(ev)], ["boot", "z"])

    def test_sock_log_first_boot(self):
        entries = [wr(6_000_000, "10.0.0.7", boot=3), wr(100, "10.0.0.5", boot=4), wr(200, "10.0.0.9", boot=4)]
        self.assertEqual(D.addr_write_after(entries, 5_653_264, "10.0.0.5", first_boot=True)["value"], "10.0.0.7")
        self.assertIsNone(D.addr_write_after(entries, 5_653_264, "10.0.0.5"), "the last boot's writes lie before it")


class NoResetAfter(unittest.TestCase):
    """Gate 290 F1: judged in the boot current at the event, the other checks pass after an unexpected reset too
    (a keyed-stall false trip, fixed in fw 68872e55, would pass T-A1-35); so a boot event in hw.trace after the one
    current at start fails AddrTiming.judge and StoreTiming.judge on its own."""
    EVENTS = BootOfTheEvent.EVENTS  # one boot at start, the image's reset at 10.68 s, a second boot

    def test_a_boot_after_the_start_fails(self):
        ok, detail = D.no_reset_after(self.EVENTS, 1)
        self.assertFalse(ok)
        self.assertIn("2 boot events, 1 at the start; 1 after it", detail)

    def test_none_after_passes_and_unknown_is_none(self):
        self.assertTrue(D.no_reset_after(self.EVENTS, 2)[0])
        self.assertTrue(D.no_reset_after(self.EVENTS[:4], 1)[0])
        self.assertTrue(D.no_reset_after([], 0)[0], "no trace boot at all and none at start")
        self.assertIsNone(D.no_reset_after(self.EVENTS, None)[0])

    def ctx(self, fixtures):
        c = core.Ctx({"kind": "emulator", "radio": {"ip": "x"}, "fixtures": list(fixtures)})
        c.trace_file = "trace.jsonl"
        c.fixture = lambda op, **a: {"t_us": 5_653_264} if op == "hw.observe" else {}
        return c

    def checks(self, c):
        return {k["name"]: k["ok"] for k in c.checks}

    def test_addr_timing_judges_the_reset(self):
        for boots, want in ((1, False), (2, True)):
            c = self.ctx(D.ADDR_FIXTURES)
            t = D.AddrTiming(c, "[a]")
            with mock.patch.object(D, "boot_count", lambda c_: boots):
                t.start()
            with mock.patch("testbench.trace.load", lambda p: self.EVENTS), \
                    mock.patch.object(D, "wait_addr_write", lambda *a, **k: []), \
                    mock.patch("testbench.t_reset_rf.guard_time_build", lambda c_: False):
                t.judge("10.0.0.5")
            self.assertEqual(self.checks(c)[f"[a]: {D.RESET_CHECK}"], want, boots)

    def test_store_timing_judges_the_reset(self):
        for boots, want in ((1, False), (2, True)):
            c = self.ctx(D.STORE_FIXTURES)
            t = D.StoreTiming(c, "[s]")
            with mock.patch.object(D, "boot_count", lambda c_: boots), \
                    mock.patch("testbench.t_flash.flog_start", lambda c_: None), \
                    mock.patch("testbench.t_a2.netlog_start", lambda c_: None):
                t.start()
            with mock.patch("testbench.trace.load", lambda p: self.EVENTS), \
                    mock.patch("testbench.t_flash.flog", lambda c_: []), \
                    mock.patch("testbench.t_a2.netlog_read", lambda c_: []):
                t.judge()
            self.assertEqual(self.checks(c)[f"[s]: {D.RESET_CHECK}"], want, boots)

    def test_count_unknown_at_start_is_a_part(self):
        c = self.ctx(D.STORE_FIXTURES)
        D.judge_no_reset(c, "[s]", self.EVENTS, None)
        self.assertFalse(c.checks)
        self.assertTrue(any(D.RESET_CHECK in p for p in c.parts))


if __name__ == "__main__":
    unittest.main()
