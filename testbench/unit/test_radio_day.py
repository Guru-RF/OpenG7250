"""radio_day.py (PLAN 35 item 2): the stages in order, the stop rules of measurement-protocols.md 0.2, and the
guard-stopped tests carried into the keyed stage. Drill and runs faked, no network.
MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST."""
import argparse
import json
import tempfile
import unittest
from pathlib import Path
from unittest import mock

from testbench import radio_day as D

OK = {"loads both": True, "after F1": True, "rx set-up": True, "rx kept": True, "tone": True, "measurement build": True,
      "release build": True, "loads keyed": True, "wattmeter": True, "operator": True, "first key: ON8ST's go": True,
      "P-PWR-5": True, "P-SEN-1 P-PWR-1": True, "supply step": True, "supply V": 13.8, "PA temp": 24.0}
CAT = [dict(id="T-B3-09", target="needs-radio", scope="v1.0", tx_part=False),
       dict(id="T-B11-02", target="needs-radio", scope="v1.0", tx_part=False),
       dict(id="T-B6-11", target="needs-radio", scope="v1.0", tx_part=False),
       dict(id="T-B6-28", target="needs-radio", scope="v1.0", tx_part=True),
       dict(id="T-A3-36", target="needs-radio", scope="v1.0", tx_part=True),
       dict(id="T-B5-01", target="emulator", scope="v1.0", tx_part=False)]


class T(unittest.TestCase):
    def day(self, inputs, results=None, drill_rc=0, allow_key=True, stage=None, unlocked=True, drill_out="completed", tests_fn=None, safety=None):
        tmp = Path(tempfile.mkdtemp())
        (tmp / "r.json").write_text(json.dumps({"radio-day": inputs}))
        (tmp / "ep.json").write_text(json.dumps({"kind": "refmodel", "radio": {"ip": "192.0.2.1"}}))
        ran = []
        results = results or {}

        def tests(a, ids, key, out, zero_iq=False):
            ran.append((key, list(ids), zero_iq))
            return [dict(id=i, status=results.get(i, "pass"),
                         reason="part not run: TX guard refused PTT" if i == "T-B11-02" and not key else "",
                         checks=[dict(name="a check", ok=results.get(i, "pass") == "pass")])
                    for i in ids]
        a = argparse.Namespace(endpoint=str(tmp / "ep.json"), stage=stage, dry_run=True, allow_key=allow_key,
                               dummy_load=allow_key, readings=str(tmp / "r.json"), operator=False, param=[], o=str(tmp))
        def drill(a, key, out):
            if out is not None:
                out.write_text(json.dumps({"outcome": drill_out}))
            return drill_rc
        same = dict(SAFETY_STATE=0, FAULT_CODE=0, TRIP_COUNT=0, LIMIT_INHIBIT=0)
        with mock.patch.object(D, "run_tests", tests_fn or tests), mock.patch.object(D, "run_drill", drill), \
                mock.patch.object(D, "safety_read", safety or (lambda ep: dict(same))), \
                mock.patch.object(D, "tx_unlocked", lambda ep: unlocked), \
                mock.patch("testbench.__main__.load_catalogue", lambda: {"tests": CAT}):
            rc = D.main(a)
        return rc, ran, json.loads((tmp / "radio-day.json").read_text())

    def test_all_stages_in_order_guard_stopped_carried_to_the_keyed_stages(self):
        rc, ran, log = self.day(OK)
        self.assertEqual(rc, 0)
        self.assertEqual([e["outcome"] for e in log], ["done", "done", "done", "done"])
        self.assertEqual(ran[0], (False, ["T-B3-09", "T-B11-02"], False))  # no RF
        self.assertEqual(ran[1], (False, ["T-B6-28"], False))  # receive: T-B6-28 first, alone (point 4)
        self.assertEqual(ran[2], (False, ["T-B6-11"], False))  # then the others
        # stage 3: one keyed test at a time, zero I&Q; stage 4 the same tests, no zero I&Q
        self.assertEqual(ran[3:5], [(True, ["T-A3-36"], True), (True, ["T-B11-02"], True)])
        self.assertEqual(ran[5:7], [(True, ["T-A3-36"], False), (True, ["T-B11-02"], False)])

    def test_unconfirmed_setup_stops(self):
        rc, ran, log = self.day(dict(OK, **{"loads both": False}))
        self.assertEqual(rc, 1)
        self.assertEqual(ran, [])
        self.assertEqual(log[-1]["outcome"], "stopped")

    def test_supply_out_of_range_stops_the_keyed_stage(self):
        rc, ran, log = self.day(dict(OK, **{"supply V": 16.2}))
        self.assertEqual(rc, 1)
        self.assertEqual(len(ran), 3)  # stages 1 and 2 ran; 3 stopped before any keying
        self.assertTrue(any("supply" in w for w in log[-1]["why"]), log[-1])

    def test_a_failure_stops_the_day(self):
        rc, ran, log = self.day(OK, results={"T-B3-09": "fail"})
        self.assertEqual(rc, 1)
        self.assertEqual(len(ran), 1)
        self.assertIn("T-B3-09", log[-1]["why"][0])

    def test_a_drill_stop_stops(self):
        rc, ran, log = self.day(OK, drill_rc=1)
        self.assertEqual(rc, 1)
        self.assertEqual(ran, [])

    def test_no_allow_key_ends_before_stage_3(self):
        rc, ran, log = self.day(OK, allow_key=False)
        self.assertEqual(rc, 0)
        self.assertEqual(len(ran), 3)
        self.assertEqual(log[-1]["outcome"], "ended")

    def test_one_stage(self):
        rc, ran, log = self.day(OK, stage=2)
        self.assertEqual([r[1] for r in ran], [["T-B6-28"], ["T-B6-11"]])

    # --- spec's cross-check of b47f0b8 (1 Dec), one test per point ---
    def test_point1_stage3_not_counted_stage4_needs_tx_bit_4(self):
        rc, ran, log = self.day(OK)
        self.assertFalse(log[2]["counted"])
        self.assertTrue(log[3]["counted"])
        rc, ran, log = self.day(OK, unlocked=False)
        self.assertEqual(log[-1]["stage"], 4)
        self.assertEqual(log[-1]["outcome"], "ended")
        self.assertIn("tx bit 4", log[-1]["why"][0])

    def test_point1_stage3_results_marked(self):
        tmp_res = []
        orig = D.run_stage

        def keep(*a, **k):
            r = orig(*a, **k)
            tmp_res.append(r[0])
            return r
        with mock.patch.object(D, "run_stage", keep):
            self.day(OK, stage=3)
        self.assertTrue(all(x.get("counted") is False and D.NOT_COUNTED in x["reason"] for x in tmp_res[0]))

    def test_point2_first_key_needs_the_0093_go(self):
        rc, ran, log = self.day(dict(OK, **{"first key: ON8ST's go": False}))
        self.assertEqual(rc, 1)
        self.assertEqual(log[-1]["stage"], 3)
        self.assertTrue(all(not r[0] for r in ran))  # nothing keyed

    def test_point3_p_pwr_5_before_the_keyed_tests(self):
        rc, ran, log = self.day(dict(OK, **{"P-PWR-5": False}))
        self.assertEqual(rc, 1)
        self.assertTrue(all(not r[0] for r in ran))
        self.assertIn("P-PWR-5", log[-1]["why"][0])

    def test_point4_t_b6_28_must_pass_and_the_tone_confirmed(self):
        rc, ran, log = self.day(OK, results={"T-B6-28": "skip"})
        self.assertEqual(rc, 1)
        self.assertEqual([r[1] for r in ran][-1], ["T-B6-28"])
        rc, ran, log = self.day(dict(OK, tone=False))
        self.assertEqual(rc, 1)
        self.assertIn("T-B6-11", log[-1]["why"][0])

    def test_point5_pa_temperature_after_each_keyed_test(self):
        rc, ran, log = self.day(OK, stage=3)
        temps = [r for r in log[0]["readings"] if r["key"] == "PA temp"]
        self.assertEqual(len(temps), 2)  # before the stage, and after its one keyed test (--stage 3: no carry-over)
        rc, ran, log = self.day(dict(OK, **{"PA temp": 75.0}), stage=3)
        self.assertEqual(rc, 1)
        self.assertEqual(ran, [])

    def test_point6_tx_limit_in_each_keyed_session(self):
        seen = []
        with mock.patch("testbench.__main__.cmd_radio", lambda ns: seen.append(ns.tx_limit_ms)):
            tmp = Path(tempfile.mkdtemp())
            a = argparse.Namespace(endpoint="ep", param=[], dry_run=True, allow_key=True, dummy_load=True,
                                   readings=None, operator=False)
            D.run_tests(a, ["T-X"], True, tmp / "k.json")
            D.run_tests(a, ["T-X"], False, tmp / "n.json")
        self.assertEqual(seen, [30_000, None])

    def host_with_radio(self, answer=True, status=False):
        """A Host on a fake socket whose radio answers a LIMIT_TX_TIME write (as fw does: the value in force), or not,
        or with a WRITE_STATUS."""
        from testbench import p2
        h = p2.Host.__new__(p2.Host)
        sent, inbox = [], []

        class S:
            def sendto(self, data, dest):
                sent.append((dest, data))
                if dest == p2.PORT_REG and answer:
                    pairs = p2.parse_regs(data)
                    if status:
                        pairs = pairs + [(0x0103, 3)]  # a WRITE_STATUS pair (NOT_OWNER)
                    inbox.append(p2.regs(pairs))
        h.s, h._feeder, h._own_iq = S(), None, False
        h.net = mock.Mock(dest=lambda port, kind="unicast": port, radio_port=lambda src: p2.PORT_REG)

        def recv_host(timeout, from_port=None, until=None):
            got = [(p2.PORT_REG, d, 0.0) for d in inbox]
            inbox.clear()
            return got
        h._recv_host = recv_host
        return h, sent

    def limit_writes(self, sent):
        from testbench import p2
        return [p2.parse_regs(d) for dest, d in sent if dest == p2.PORT_REG and (p2.LIMIT_TX_TIME, 30_000) in
                p2.parse_regs(d)]

    def test_fw1_the_limit_in_every_session_before_its_first_ptt(self):
        """fw's cross-check point 1 (2 Dec): fw resets the session limit at every session end, so the bench confirms it
        in each session (a run clear or a watchdog gap ends one) before that session's first PTT."""
        from testbench import p2, radio
        run, ptt = p2.high_priority(run=True), p2.high_priority(run=True, ptt=True)
        with mock.patch.object(p2.Host, "session_tx_limit_ms", 30_000), mock.patch.object(p2.Host, "feed_iq", False):
            h, sent = self.host_with_radio()
            h.send(p2.PORT_HP, run)
            self.assertEqual(len(self.limit_writes(sent)), 0, "a session that never keys is not delayed")
            h.send(p2.PORT_HP, ptt)  # confirmed first, then PTT goes
            h.send(p2.PORT_HP, ptt)
            self.assertEqual(len(self.limit_writes(sent)), 1)
            self.assertTrue(sent[-1][0] == p2.PORT_HP and sent[-1][1][4] & 0b10)
            h.send(p2.PORT_HP, p2.high_priority(run=False))  # a stop ends the session
            h.send(p2.PORT_HP, run)
            h.send(p2.PORT_HP, ptt)
            self.assertEqual(len(self.limit_writes(sent)), 2, "confirmed again in the new session")
            h._last_run_hp -= 1.0  # a gap the watchdog would end
            h.send(p2.PORT_HP, run)
            h.send(p2.PORT_HP, ptt)
            self.assertEqual(len(self.limit_writes(sent)), 3, "confirmed again after a watchdog gap")
            h2, _ = self.host_with_radio(answer=False)
            h2.send(p2.PORT_HP, run)
            with self.assertRaises(radio.TxRefused):
                h2.send(p2.PORT_HP, ptt)  # no answer: no PTT
            h3, _ = self.host_with_radio(status=True)
            h3.send(p2.PORT_HP, run)
            with self.assertRaises(radio.TxRefused):
                h3.send(p2.PORT_HP, ptt)  # a WRITE_STATUS: not confirmed
            h4, _ = self.host_with_radio()
            with self.assertRaises(radio.TxRefused):
                h4.send(p2.PORT_HP, ptt)  # PTT in the session's first packet

    def test_fw1_what_arrives_while_confirming_is_kept_for_the_test(self):
        from testbench import p2
        with mock.patch.object(p2.Host, "session_tx_limit_ms", 30_000), mock.patch.object(p2.Host, "feed_iq", False):
            h, sent = self.host_with_radio()
            h.send(p2.PORT_HP, p2.high_priority(run=True))
            h.send(p2.PORT_HP, p2.high_priority(run=True, ptt=True))
            self.assertTrue(h.__dict__.get("_limit_ok"))
            self.assertTrue(h.__dict__.get("_pending"), "the answer kept for the test's own reads")

    def test_fw1_pending_datagrams_come_first_in_recv(self):
        from testbench import p2
        h = p2.Host.__new__(p2.Host)
        h._pending = [(p2.PORT_REG, b"kept", 0.0), (p2.PORT_HP, b"other", 0.0)]

        class S:
            pass
        h.s = S()
        with mock.patch.object(p2.select, "select", lambda r, w, x, t: ([], [], [])):
            got = h._recv_host(0.01, p2.PORT_REG)
        self.assertEqual([d for _, d, _ in got], [b"kept"])
        self.assertNotIn("_pending", h.__dict__)

    # --- the coordinator's go on ctl's cross-check (1 Dec): changes 1, 2, 6, 7 ---
    def test_change1_rx_kept_by_ctl_before_any_receive_test(self):
        rc, ran, log = self.day(dict(OK, **{"rx kept": False}))
        self.assertEqual(rc, 1)
        self.assertEqual(log[-1]["stage"], 2)
        self.assertFalse(any("T-B6-28" in r[1] for r in ran))  # T-B6-28 runs only on the kept set
        self.assertIn("protocol 1.2 done by ctl", log[-1]["why"][0])

    def test_change2_p_sen_1_and_p_pwr_1_before_the_keyed_tests(self):
        rc, ran, log = self.day(dict(OK, **{"P-SEN-1 P-PWR-1": False}), stage=3)
        self.assertEqual(rc, 1)
        self.assertEqual(ran, [])  # the drill ran (faked), no keyed test
        self.assertIn("P-SEN-1 and P-PWR-1", log[-1]["why"][0])

    def test_change6_supply_step_before_stage_3(self):
        rc, ran, log = self.day(dict(OK, **{"supply step": False}), stage=3)
        self.assertEqual(rc, 1)
        self.assertEqual(ran, [])  # the stage's gate stops it: no keyed test
        self.assertIn("supply step 2.2", log[-1]["why"][0])

    def test_change7_file_names_only(self):
        rc, ran, log = self.day(OK, stage=1)
        srcs = {r["source"] for r in log[0]["readings"]}
        self.assertEqual(srcs, {"file:r.json"})

    # --- fw's cross-check point 2 (2 Dec): stage 2's gate on T-B6-28 ---
    def test_fw2_t_b6_28_skip_on_its_standing_part_goes_on(self):
        from testbench.t_radio_bodies import B6_28_STANDING
        ok = dict(id="T-B6-28", status="skip", reason=B6_28_STANDING, parts=[B6_28_STANDING],
                  checks=[dict(name="tone", ok=True)])
        self.assertIsNone(D.first_rx_stop(ok))
        self.assertIsNotNone(D.first_rx_stop(dict(ok, parts=[B6_28_STANDING, "other part"])))
        self.assertIsNotNone(D.first_rx_stop(dict(ok, checks=[dict(name="tone", ok=False)])))
        self.assertIn("no check ran", D.first_rx_stop(dict(ok, checks=[])))

    def test_fw2_ddc0_not_offered_names_the_bus_gate(self):
        from testbench.p2 import PENDING_RX
        why = D.first_rx_stop(dict(id="T-B6-28", status="skip", reason=PENDING_RX, checks=[]))
        self.assertIn("FPGA bus gate", why)
        self.assertIn("streams bit 0 = 0", why)

    # --- fw's cross-check point 3 (2 Dec): stage 3 does not end "done" with nothing keyed ---
    def test_fw3_a_drill_that_ended_before_keying_stops_stage_3(self):
        rc, ran, log = self.day(OK, stage=3, drill_out="ended")
        self.assertEqual(rc, 1)
        self.assertEqual(ran, [])
        self.assertIn("TX locked", log[-1]["why"][0])

    def test_fw3_every_keyed_test_blocked_stops(self):
        rc, ran, log = self.day(OK, stage=3, results={"T-A3-36": "blocked"})
        self.assertEqual(rc, 1)
        self.assertIn("every keyed test blocked", log[-1]["why"][0])

    # --- fw's cross-check point 4 (2 Dec): 5 W in every keyed session of stage 3 ---
    def stage3_guard(self):
        from testbench import radio
        pol = radio.Policy(allow_key=True, dummy_load=True, tx_limit_ms=30_000, power_limit_mw=5000, drive_cap=25,
                           quiet_iq_only=True)
        return radio.Guard({"radio": {"ip": "192.0.2.1"}}, pol)

    def test_fw4_writes_that_loosen_the_stage_are_refused(self):
        from testbench import p2, radio
        g = self.stage3_guard()
        for pairs in ([(p2.LIMIT_FWD_POWER, 0)], [(p2.LIMIT_FWD_POWER, 100_000)], [(p2.LIMIT_TX_TIME, 0)],
                      [(p2.LIMIT_TX_TIME, 300_000)]):
            with self.subTest(pairs), self.assertRaises(radio.TxRefused):
                g._check(p2.PORT_REG, p2.regs(pairs))
        g._check(p2.PORT_REG, p2.regs([(p2.LIMIT_FWD_POWER, 3000), (p2.LIMIT_TX_TIME, 10_000)]))  # tighter: sent

    def test_fw4_drive_and_iq_above_the_caps_are_refused(self):
        from testbench import p2, radio
        g = self.stage3_guard()
        with self.assertRaises(radio.TxRefused):
            g._check(p2.PORT_HP, p2.high_priority(run=True, drive=255))
        g._check(p2.PORT_HP, p2.high_priority(run=True, drive=25))
        with self.assertRaises(radio.TxRefused):
            g._check(p2.PORT_DUCIQ, bytes(4) + (0x7FFFFF).to_bytes(3, "big") + bytes(3))
        g._check(p2.PORT_DUCIQ, bytes(4) + p2.QUIET_IQ)  # the quiet feed itself passes

    def test_fw4_host_caps_the_drive_and_writes_the_power_limit(self):
        from testbench import p2
        with mock.patch.object(p2.Host, "session_tx_limit_ms", 30_000), mock.patch.object(p2.Host, "feed_iq", False), \
                mock.patch.object(p2.Host, "session_fwd_power_mw", 5000), mock.patch.object(p2.Host, "drive_cap", 25), \
                mock.patch.object(p2.Host, "drive_capped", 0):
            h, sent = self.host_with_radio()
            h.send(p2.PORT_HP, p2.high_priority(run=True, drive=255))
            h.send(p2.PORT_HP, p2.high_priority(run=True, ptt=True, drive=25))
            hp = [d for dest, d in sent if dest == p2.PORT_HP]
            self.assertEqual(hp[0][345], 25)
            self.assertEqual(p2.Host.drive_capped, 1)
            w = [p2.parse_regs(d) for dest, d in sent if dest == p2.PORT_REG][0]
            self.assertIn((p2.LIMIT_FWD_POWER, 5000), w)
            self.assertTrue(h._limit_ok)

    def test_fw4_only_stage_3_sets_the_caps(self):
        from testbench import radio
        self.assertIsNone(radio.Policy().power_limit_mw)
        self.assertEqual(D.STAGE3_DRIVE_CAP, 25)

    # --- fw's cross-check point 5 (2 Dec): a takeover ends the test and the day ---
    def test_fw5_takeover_notice_or_not_owner_ends_the_test(self):
        from testbench import p2
        h = p2.Host.__new__(p2.Host)
        with mock.patch.object(p2.Host, "open_hosts", 1), mock.patch.object(p2.Host, "takeover", None):
            h._watch(p2.regs([(p2.TX_ARM_STATE, 4 << 16)]))  # no confirmed session: a late notice, not ours
            h._watch(p2.regs([(p2.WRITE_STATUS, 0x0230 << 16 | 3)]))
            self.assertIsNone(p2.Host.takeover)
            h._limit_ok = True
            with self.assertRaises(p2.Takeover):
                h._watch(p2.regs([(p2.TX_ARM_STATE, 4 << 16)]))
            self.assertIn("TAKEOVER", p2.Host.takeover)
            p2.Host.takeover = None
            h._watch(p2.regs([(p2.TX_ARM_STATE, 4 << 16), (p2.TX_ARM_TOKEN, 7)]))  # not a notice alone: a read
            h._watch(p2.regs([(p2.TX_ARM_STATE, 1)]))  # no drop
            with self.assertRaises(p2.Takeover):
                h._watch(p2.regs([(p2.WRITE_STATUS, 0x0230 << 16 | 3)]))

    def test_fw5_a_takeover_by_the_benchs_own_second_host_is_the_tests(self):
        from testbench import p2
        h = p2.Host.__new__(p2.Host)
        h._limit_ok = True
        with mock.patch.object(p2.Host, "open_hosts", 2), mock.patch.object(p2.Host, "takeover", None):
            h._watch(p2.regs([(p2.TX_ARM_STATE, 4 << 16)]))
            self.assertIsNone(p2.Host.takeover)

    def test_fw5_after_a_takeover_nothing_more_runs(self):
        from testbench import p2, radio
        g = self.stage3_guard()
        with mock.patch.object(p2.Host, "takeover", "takeover: x"):
            r = radio.run_one(g, "T-A3-16", mock.Mock(), [])
        self.assertEqual(r["status"], "blocked")
        self.assertEqual(r["takeover"], "takeover: x")

    def test_fw5_the_day_ends_on_a_takeover(self):
        def took(a, ids, key, out, zero_iq=False):
            return [dict(id=i, status="error", reason="takeover", takeover="takeover: x", checks=[]) for i in ids]
        rc, ran, log = self.day(OK, stage=3, tests_fn=took)
        self.assertEqual(rc, 1)
        self.assertIn("the day ends", " ".join(log[-1]["why"]))

    # --- fw's cross-check point 6 (2 Dec): the radio's safety view after each keyed test ---
    def test_fw6_a_change_after_a_keyed_test_stops_the_day(self):
        n = []

        def reads(ep):
            n.append(1)
            return dict(SAFETY_STATE=0, FAULT_CODE=0, TRIP_COUNT=1 if len(n) > 1 else 0, LIMIT_INHIBIT=0)
        rc, ran, log = self.day(OK, stage=3, safety=reads)
        self.assertEqual(rc, 1)
        self.assertEqual(len(ran), 1, "stopped after the first keyed test")
        self.assertIn("TRIP_COUNT 0x0 -> 0x1", log[-1]["why"][0])

    def test_fw6_not_read_stops(self):
        rc, ran, log = self.day(OK, stage=3, safety=lambda ep: None)
        self.assertEqual(rc, 1)
        self.assertEqual(ran, [])
        self.assertIn("safety state not read", log[-1]["why"][0])

    def test_fw6_unchanged_goes_on(self):
        rc, ran, log = self.day(OK, stage=3)
        self.assertEqual(rc, 0)
        self.assertGreater(len(log[-1]["safety"]), 1)

    # --- fw's cross-check points 7 to 11 (2 Dec) ---
    def test_fw7_a_limit_is_read_from_a_second_host(self):
        from testbench import p2, t_atu
        used = []

        class Other:
            def __init__(self, net):
                used.append(net)

            def __enter__(self):
                return self

            def __exit__(self, *a):
                pass

            def write(self, pairs, timeout=0.05, radio=False):
                return [(pairs[0][0], 30_000), (p2.WRITE_STATUS, pairs[0][0] << 16 | 3)]
        owner = mock.Mock(net="net")
        with mock.patch.object(t_atu, "Host", Other):
            self.assertEqual(t_atu.read(owner, p2.LIMIT_TX_TIME), 30_000)
        owner.write.assert_not_called()  # the owner never writes 0 to a limit to read it
        self.assertEqual(used, ["net"])

    def test_fw8_a_disarm_passes_no_arm(self):
        from testbench import p2, radio
        self.assertIsNone(radio.arm_request(p2.PORT_REG, p2.regs([(p2.TX_ARM, 0)])))
        self.assertIsNotNone(radio.arm_request(p2.PORT_REG, p2.regs([(p2.TX_ARM, 0x1234)])))

    def test_fw10_unknown_address_reads_none(self):
        from testbench import p2, t_atu
        ans = [(0x0999, 0), (p2.WRITE_STATUS, 0x0999 << 16 | 1)]
        self.assertIsNone(t_atu.known(ans, 0x0999))
        self.assertEqual(t_atu.known([(0x0203, 5)], 0x0203), 5)

    def test_fw11_arm_reject_names(self):
        from testbench import p2
        self.assertEqual((p2.ARM_REJECT[1], p2.ARM_REJECT[12]), ("NOT_OWNER", "NOT_CALIBRATED"))

    def test_f1_confirmed_in_stage_1(self):
        rc, ran, log = self.day(dict(OK, **{"after F1": False}))
        self.assertEqual(rc, 1)
        self.assertEqual(ran, [])
        self.assertIn("F1", log[-1]["why"][0])


if __name__ == "__main__":
    unittest.main()
