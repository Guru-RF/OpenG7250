"""The 0142 measurement rows (T-EMU-BUSLOAD-192, -96, -48): the tally, the counter differences and the order of the
fixture calls, against fakes. No network. GPL-3.0-or-later, (c) 2026 ON8ST."""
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


class Run(unittest.TestCase):
    def test_the_calls_and_the_report(self):
        calls, now = [], {"t": 0}
        ctx = core.Ctx({"kind": "emulator", "radio": {"ip": "x"}, "fixtures": ["duc.feed", "bus.load", "hw.observe"]})

        def fix(op, **a):
            calls.append((op, a))
            if op == "hw.observe":
                now["t"] += 7_000_000
                return {"t_us": now["t"]}
            if op == "bus.load":
                return {"t_us": now["t"], "window_us": 60_000_000, "net_bus_busy_us": 1234, "share": 0.4}
            return {"count": 48000} if a.get("stop") else {}
        ctx.fixture = fix
        H = mock.MagicMock()
        H.return_value.__enter__.return_value = H.return_value
        H.return_value.port = 50400
        H.return_value.recv.return_value = []
        st = iter([{"rx_lost": 1, "gap_1029": 0}, {"rx_lost": 4, "gap_1029": 0}])
        with mock.patch.object(E, "Host", H), mock.patch("testbench.mgmt.Mgmt"), \
                mock.patch("testbench.mgmt.stats", lambda c: next(st)):
            E.t_emu_busload_96(ctx)
        ops = [(op, a.get("action") or ("stop" if a.get("stop") else a.get("rate_ksps"))) for op, a in calls
               if op != "hw.observe"]
        self.assertEqual(ops, [("duc.feed", 192), ("bus.load", "start"), ("bus.load", "read"), ("duc.feed", "stop")])
        H.return_value.start.assert_called_once_with(rate=96)
        self.assertTrue(all(c["ok"] for c in ctx.checks))
        text = " ".join(c["detail"] for c in ctx.checks)
        self.assertIn("rx_lost +3", text)
        self.assertIn("share 0.4, net_bus_busy_us 1234", text)


if __name__ == "__main__":
    unittest.main()
