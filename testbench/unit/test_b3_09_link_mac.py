"""T-B3-09 (B3.6; spec 7c8cb34's relabel): the link MAC from the endpoint's radio.mac, else the source of the
radio's own frames in eth.log; neither gives a part. Fakes, no network. MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST."""
import unittest
from unittest import mock

from testbench import core, t_radio_bodies as rb
from testbench.core import Ctx

MAC = bytes.fromhex("020000007250")


def run(ep_mac=None, frames=None, reply_mac=MAC):
    fixtures = ["power.cycle"] + (["eth.log"] if frames is not None else [])
    radio = {"ip": "192.0.2.1"}
    if ep_mac:
        radio["mac"] = ep_mac
    ctx = Ctx({"radio": radio, "fixtures": fixtures})

    def fixture(op, /, **a):
        if op == "eth.log" and a.get("action") == "read":
            return {"count": len(frames), "entries": frames, "dropped": 0}
        return {}
    ctx.fixture = fixture

    class H:
        def __init__(self, *a, **k):
            pass

        def __enter__(self):
            return self

        def __exit__(self, *a):
            return False

        def discover(self, *a, **k):
            return [bytes(5) + reply_mac + bytes(49)]
    with mock.patch.object(rb, "Host", H), mock.patch("testbench.p2.wait_reachable", lambda *a, **k: 0.0), \
            mock.patch.dict(core.REGISTRY, {"T-X": rb.t_b3_09}):
        return core.run_one("T-X", ctx)


class B3_09(unittest.TestCase):
    def test_the_endpoint_s_mac(self):
        self.assertEqual(run(ep_mac="02:00:00:00:72:50")["status"], "pass")
        self.assertEqual(run(ep_mac="02:00:00:00:72:51")["status"], "fail")

    def test_the_radio_s_frames(self):
        f = [{"dir": "from_radio", "src": "02:00:00:00:72:50"}, {"dir": "to_radio", "src": "aa:bb:cc:dd:ee:ff"}]
        self.assertEqual(run(frames=f)["status"], "pass")
        self.assertEqual(run(frames=[{"dir": "from_radio", "src": "02:00:00:00:72:99"}])["status"], "fail")

    def test_neither_a_part(self):
        self.assertEqual(run(frames=[])["status"], "skip")
        self.assertEqual(run()["status"], "skip")


if __name__ == "__main__":
    unittest.main()
