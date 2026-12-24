"""After vendor.install the image starts as a fresh radio and is reachable only after its link-local probing (count of
fw/v2 02e69e16: probing from 5.4 s, reachable at about 13 s; T-A1-99 sent IDENTIFY from 0.0 to 3.4 s and its six tries
were dropped as 'not our address'). vendor_install waits until reachable, as after a power.cycle, before anything is
sent; T-A1-99 and the C-3 put-back of t_store use it. No network. MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST."""
import unittest
from unittest import mock

from testbench import t_auth, t_store
from testbench.core import Ctx


class VendorInstall(unittest.TestCase):
    def test_install_then_the_wait_and_the_secret_forgotten(self):
        order = []
        ctx = Ctx({"radio": {"ip": "127.0.0.1"}, "fixtures": ["vendor.install"], "_learned": {"secret": "x"}})
        ctx.fixture = lambda op, **a: order.append(op) or {}
        with mock.patch.object(t_store, "wait_reachable", lambda c, what, limit_s: order.append(("wait", limit_s))):
            t_store.vendor_install(ctx)
        self.assertEqual(order, ["vendor.install", ("wait", t_store.VENDOR_REACH_S)])
        self.assertNotIn("secret", ctx.endpoint["_learned"])
        self.assertGreaterEqual(t_store.VENDOR_REACH_S, 13.0 * 2)

    def test_t_a1_99_waits_before_its_factory_state_checks(self):
        order = []
        ctx = Ctx({"radio": {"ip": "127.0.0.1"}, "fixtures": ["vendor.install"]})
        with mock.patch.object(t_auth, "secret", lambda c: b"s" * 32), \
                mock.patch.object(t_auth, "with_secret", lambda c, s: None), \
                mock.patch.object(t_auth, "after_factory_reset", lambda c, s: True), \
                mock.patch.object(t_auth, "vendor_install", lambda c: order.append("install and wait")), \
                mock.patch.object(t_auth, "no_secret", lambda c, label: order.append("IDENTIFY")):
            t_auth.t_a1_99(ctx)
        self.assertEqual(order, ["install and wait", "IDENTIFY"])


if __name__ == "__main__":
    unittest.main()
