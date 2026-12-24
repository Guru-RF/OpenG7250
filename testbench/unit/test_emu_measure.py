"""The 0142 measurement rows (T-EMU-BUSLOAD-192, -96, -48): the tally, the counter differences and the order of the
fixture calls, against fakes. No network. MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST."""
import unittest
from unittest import mock

from testbench import core, t_emu_measure as E
from testbench.p2 import PORT_DDC, PORT_DDC0


class TallyDiff(unittest.TestCase):
    def test_tally(self):
        t = E.Tally()
        st = bytearray(60)
        st[30] = 1
        t.add([(PORT_DDC0, (s).to_bytes(4, "big") + b"x", 0) for s in (1, 2, 3, 6, 7)]
              + [(PORT_DDC, bytes(st), 0), (PORT_DDC, bytes(60), 0)])
        self.assertEqual((t.ddc0, t.gaps, t.missing, t.status, t.flag0), (5, 1, 2, 2, 1))

    def test_diff(self):
        s = E.diff({"rx_lost": 3, "busy_pass_max_us": 40, "gap_1029": 0}, {"rx_lost": 7, "busy_pass_max_us": 55, "gap_1029": 2})
        self.assertIn("rx_lost +4", s)
        self.assertIn("busy_pass_max_us 40 -> 55", s)
        self.assertIn("gap_1029 +2", s)
        self.assertIn("duc_not_tx None -> None", s)


    def test_fields(self):
        s = E.fields({"hp_gap_max_us": 900, "net_send_dropped": 0}, {"hp_gap_max_us": 120000, "net_send_dropped": 2})
        self.assertIn("hp_gap_max_us 900 -> 120000", s)
        self.assertIn("net_send_dropped 0 -> 2", s)
        self.assertIn("wdg_gap_max_ms absent -> absent", s)
        self.assertIn("hp_gap_max_us no answer -> 5", E.fields(None, {"hp_gap_max_us": 5}))

    def test_load_line(self):
        entries = [{"t_us": 1, "line": "net: load step_tick_us=10 step_duc_iq_us=20 step_events_us=3 step_send_us=4"},
                   {"t_us": 2, "line": "G7250 something else"},
                   {"t_us": 3, "line": "net: load step_tick_us=11 step_duc_iq_us=700 step_events_us=5 step_send_us=6"},
                   {"t_us": 4, "line": "dhcp: bound"}]
        a, b = E.load_line(entries[:2]), E.load_line(entries)
        self.assertEqual(b["step_duc_iq_us"], 700)
        s = E.load_fields(a, b)
        self.assertIn("step_tick_us 10 -> 11", s)
        self.assertIn("step_duc_iq_us 20 -> 700", s)
        self.assertIn("step_send_us 4 -> 6", s)
        self.assertIn("lines at t_us 1 and 3", s)
        self.assertIsNone(E.load_line([{"line": "x"}]))
        self.assertIn("step_tick_us no load line -> 11", E.load_fields(None, b))


class Run(unittest.TestCase):
    """ek42 (the bus timed): the session ends about 1 s after its start, the MCU resets about 1 s later."""

    def test_reads_until_the_session_ends_then_stats_reset_and_log(self):
        calls, now = [], {"t": 0}
        ctx = core.Ctx({"kind": "emulator", "radio": {"ip": "x"}, "fixtures": ["duc.feed", "bus.load", "hw.observe"]})

        def fix(op, **a):
            calls.append((op, a))
            if op == "hw.observe":
                now["t"] += 25_000  # 25 ms of radio time per read
                return {"t_us": now["t"]}
            if op == "bus.load":
                return {"t_us": now["t"], "window_us": 100_000, "net_bus_busy_us": 40_000, "share": 0.4}
            return {"count": 800} if a.get("stop") else {}
        ctx.fixture = fix
        H = mock.MagicMock()
        H.return_value.__enter__.return_value = H.return_value
        H.return_value.port = 50400
        H.return_value.recv.side_effect = lambda s: ([(PORT_DDC0, b"\0\0\0\1x", 0)] if now["t"] < 1_000_000 else [])
        answers = {"stats": iter([{"rx_lost": 1}, {"rx_lost": 9}]), "uptime": iter([50.0] + [3.0] * 1000)}

        def mgmt_try(ctx_, what):
            name = getattr(what, "__name__", "")
            if name in answers:
                return next(answers[name])
            return [(7, 1, "start after a watchdog reset")]
        with mock.patch.object(E, "Host", H), mock.patch.object(E, "mgmt_try", mgmt_try), \
                mock.patch.object(E.time, "sleep", lambda s: None):
            E.t_emu_busload_96(ctx)
        reads = [a for op, a in calls if op == "bus.load" and a.get("action") == "read"]
        self.assertTrue(8 <= len(reads) <= 25, len(reads))  # every 100 ms until the session's end (about 2.1 s)
        H.return_value.start.assert_called_once_with(rate=96)
        self.assertTrue(all(c["ok"] for c in ctx.checks))
        text = " | ".join(c["detail"] for c in ctx.checks)
        self.assertIn("the radio ended the session", text)
        self.assertIn("rx_lost +8", text)
        self.assertIn("hp_gap_max_us absent -> absent", text)
        self.assertIn("no console.log", text)
        self.assertIn("first lower reading 3.0 s", text)
        self.assertIn("start after a watchdog reset", text)
        self.assertIn("40000, 0.4", text)


if __name__ == "__main__":
    unittest.main()
