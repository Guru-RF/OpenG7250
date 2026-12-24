"""T-B3-34 (fw's bench proposal B3.9-m, 6 Dec 2026): READ_LOG names the netmask and gateway a Set IP applied, the
values only (a cleared gateway as 0.0.0.0 or "none"), and the Set IP 0.0.0.0 entry names its source. On the fake radio
of test_setip. No network. MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST."""
import unittest

from testbench import t_setip
from unit.test_setip import Radio, failed, run


class NoC1InLog(Radio):
    """Logs the Set IP with its source and address only."""

    def setip(self, mac, new, kind, src):
        r = super().setip(mac, new, kind, src)
        if r and self.log and new != "0.0.0.0":
            self.log[-1] = f"Set IP from {src}:52000: {new}"
        return r


class NoZeroLog(Radio):
    """Does not log a Set IP 0.0.0.0."""

    def setip(self, mac, new, kind, src):
        n = len(self.log)
        r = super().setip(mac, new, kind, src)
        if new == "0.0.0.0":
            del self.log[n:]
        return r


class NoDhcpLog(Radio):
    """Logs the Set IP 0.0.0.0 with its source, but not that DHCP is selected (B3.9-m)."""

    def setip(self, mac, new, kind, src):
        r = super().setip(mac, new, kind, src)
        if new == "0.0.0.0" and self.log:
            self.log[-1] = self.log[-1].replace("; DHCP selected", "")
        return r


class Pure(unittest.TestCase):
    def test_names_dhcp(self):
        f = t_setip.names_dhcp
        self.assertTrue(f(["Set IP 0.0.0.0 from 192.168.0.20:1", "Set IP: DHCP selected; netmask and gateway from the lease"]))
        self.assertFalse(f(["Set IP 0.0.0.0 from 192.168.0.20:1"]))
        self.assertFalse(f(["dhcpx"]), "the word")

    def test_names_applied(self):
        f = t_setip.names_applied
        self.assertTrue(f(["Set IP from 1.2.3.4: 10.20.30.40/255.255.255.0 gw none"], "10.20.30.40", "255.255.255.0", "0.0.0.0"))
        self.assertTrue(f(["ip 192.168.80.61 mask 255.255.0.0 gw 192.168.1.1"], "192.168.80.61", "255.255.0.0", "192.168.1.1"))
        self.assertFalse(f(["ip 192.168.80.61 mask 255.255.0.0"], "192.168.80.61", "255.255.0.0", "192.168.1.1"))
        self.assertTrue(f(["Set IP 192.168.80.61 from 192.168.0.20:40530",
                           "Set IP: netmask 255.255.0.0 gateway 192.168.1.1 applied"], "192.168.80.61", "255.255.0.0",
                          "192.168.1.1"), "fw's two entries (the spec session, 7 Dec: no entry shape is fixed)")
        self.assertFalse(f(["Set IP 192.168.80.61 from 192.168.0.20:40530"], "192.168.80.61", "255.255.0.0",
                           "192.168.1.1"), "the address only")
        self.assertFalse(f(["Set IP: netmask 255.255.0.0 gateway 192.168.1.1 applied"], "192.168.80.61", "255.255.0.0",
                           "192.168.1.1"), "no address")
        self.assertFalse(f(["ip 192.168.80.61", "netmask 255.255.0.0", "gateway 192.168.1.1"], "192.168.80.61",
                           "255.255.0.0", "192.168.1.1"), "netmask and gateway together in an entry")
        self.assertTrue(f(["Set IP 10.20.30.40 from 192.168.0.20:1", "Set IP: netmask 255.255.255.0 gateway none applied"],
                          "10.20.30.40", "255.255.255.0", "0.0.0.0"))
        self.assertFalse(f(["ip 10.20.30.40 mask 255.255.255.0 gw 10.20.30.1"], "10.20.30.40", "255.255.255.0", "0.0.0.0"))
        self.assertFalse(f(["ip 192.168.80.611 mask 255.255.0.0 gw 192.168.1.1"], "192.168.80.61", "255.255.0.0",
                           "192.168.1.1"), "the value as a whole")


class T_B3_34(unittest.TestCase):
    def test_a_radio_that_logs_the_values_passes(self):
        res = run(t_setip.t_b3_34, Radio())
        self.assertEqual(failed(res), [])
        self.assertEqual(res["status"], "pass")

    def test_a_radio_that_logs_no_netmask_or_gateway_fails(self):
        bad = failed(run(t_setip.t_b3_34, NoC1InLog()))
        self.assertEqual(len([n for n in bad if "the log names the applied address, netmask and gateway" in n]), 2, bad)

    def test_a_radio_that_does_not_log_set_ip_0_fails(self):
        bad = failed(run(t_setip.t_b3_34, NoZeroLog()))
        self.assertIn("Set IP 0.0.0.0: logged with its source address 192.168.73.20 (A1.7)", bad)

    def test_a_radio_that_does_not_log_dhcp_selected_fails(self):
        bad = failed(run(t_setip.t_b3_34, NoDhcpLog()))
        self.assertEqual([n for n in bad if "names DHCP" in n and n.startswith("Set IP 0.0.0.0")], bad)
        self.assertEqual(len(bad), 1)


if __name__ == "__main__":
    unittest.main()
