"""T-A1-42's outside phase: the requests from the outside host counted in net.log before the reply cap is judged
(count of 3f4508ed: 0 replies from 20 outside sources, the host saw 0). No network. GPL-3.0-or-later, (c) 2026 ON8ST."""
import unittest

from testbench import t_mgmt as M

E = lambda d, port, peer, t: {"dir": d, "radio_port": port, "peer": peer, "t_us": t}


class Arrivals(unittest.TestCase):
    def test_counts_only_the_outside_ip_on_7251_from_since(self):
        ent = [E("to_radio", 7251, "10.9.0.5:40001", 100), E("to_radio", 7251, "10.9.0.5:40002", 200),
               E("to_radio", 7251, "10.9.0.50:40001", 200), E("to_radio", 1024, "10.9.0.5:40001", 200),
               E("from_radio", 7251, "10.9.0.5:40001", 200), E("to_radio", 7251, "192.168.1.9:40001", 200)]
        self.assertEqual(M.arrivals(ent, "10.9.0.5", 150), 1)
        self.assertEqual(M.arrivals(ent, "10.9.0.5", 0), 2)

    def test_none_reached(self):
        self.assertEqual(M.arrivals([E("to_radio", 7251, "192.168.1.9:40001", 200)], "10.9.0.5", 0), 0)


if __name__ == "__main__":
    unittest.main()
