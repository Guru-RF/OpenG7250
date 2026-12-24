"""Spec 7c8cb34's relabels (the coordinator, 6 Dec): T-A1-25's 57 and T-A1-24's trial half run on a locked radio; the
armed halves are parts there. Fakes, no network. MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST."""
import unittest
from contextlib import contextmanager
from unittest import mock

from testbench import core, t_radio_bodies as rb
from testbench.core import Ctx


class H:
    def __init__(self, *a, **k):
        pass

    def __enter__(self):
        return self

    def __exit__(self, *a):
        return False

    sends = 0

    def keepalive(self, **k):
        pass

    def send(self, port, data):
        H.sends += 1

    def stop(self, *a, **k):
        pass


def run(fn, status=57, tx_bit4=0, req_s=0.0, seen=None):
    ctx = Ctx({"radio": {"ip": "192.0.2.1"}})

    class U:
        def req(self, cmd, payload=b""):
            import time
            n0 = H.sends
            time.sleep(req_s)
            if seen is not None:
                seen.append(H.sends - n0)
            return {"status": status}

    @contextmanager
    def updating(ctx_, s, restart_at_end=True):
        yield U()
    with mock.patch.object(rb, "Host", H), mock.patch.object(rb, "plain_owner", lambda h, mc=1: []), \
            mock.patch.object(rb, "words", lambda h: (0, 0)), \
            mock.patch("testbench.t_mgmt.secret_of", lambda c: b"s" * 32), \
            mock.patch("testbench.t_emu_a3.tx_path", lambda c, h: tx_bit4 == 1), \
            mock.patch("testbench.t_update.updating", updating), \
            mock.patch.dict(core.REGISTRY, {"T-X": fn}):
        return core.run_one("T-X", ctx)


class A1_25(unittest.TestCase):
    def test_locked_the_57_judged_and_the_armed_cases_a_part(self):
        r = run(rb.t_a1_25)
        self.assertEqual(r["status"], "skip", r)
        self.assertTrue(all(c["ok"] for c in r["checks"]), r["checks"])
        self.assertIn("need an arm", r["reason"])

    def test_another_status_fails(self):
        self.assertEqual(run(rb.t_a1_25, status=0)["status"], "fail")

    def test_the_session_kept_alive_through_the_request(self):
        """openg7250/fw-m3, 14 Dec (ek30: 48 for 57): one keepalive, then the reads, the challenge's round trip and the
        SET_CONFIG with nothing else sent could outlast the 1 s watchdog; High Priority packets now go every 100 ms
        while the request runs."""
        seen = []
        r = run(rb.t_a1_25, req_s=0.35, seen=seen)
        self.assertEqual(r["status"], "skip", r)
        self.assertGreaterEqual(seen[0], 2, "keepalives sent while the SET_CONFIG ran")

    def test_a_lapsed_session_is_not_judged(self):
        """ek30: the session ended by its watchdog while the bench waited for the management port (closed by the DHCP
        client), so 48 was right: with a keepalive gap at or above SESSION_GAP_S the 57 is a part, not a fail."""
        from testbench import t_a2

        class K:
            sent = 5

            def __init__(self, h):
                pass

            def __enter__(self):
                return self

            def __exit__(self, *a):
                return False

            def gap_now(self):
                return 1.1
        with mock.patch.object(t_a2, "KeptAlive", K):
            r = run(rb.t_a1_25, status=48)
        self.assertEqual(r["status"], "skip", r)
        self.assertFalse(any("refused with 57" in c["name"] for c in r["checks"]), r["checks"])
        self.assertIn("may have lapsed", r["reason"])

    def test_keptalive_measures_its_gaps(self):
        import time
        from testbench import t_a2
        h = H()
        with t_a2.KeptAlive(h, every=0.02) as k:
            time.sleep(0.15)
        self.assertGreater(k.sent, 2)
        self.assertLess(k.max_gap, 0.5)
        self.assertGreaterEqual(k.gap_now(), k.max_gap)


if __name__ == "__main__":
    unittest.main()
