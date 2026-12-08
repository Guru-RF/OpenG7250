"""T-A1-93's judges of g7250ctl's traffic (A1.4, A1.10) on synthetic net.log entries. No network.
GPL-3.0-or-later, (c) 2026 ON8ST."""
import unittest

from testbench import t_ctl
from testbench.mgmt import CMD, build


def e(t_s, cmd, rid, payload=b"", auth=False, port=40000):
    return {"t_us": int(t_s * 1e6), "dir": "to_radio", "radio_port": 7251, "peer": f"10.0.0.2:{port}",
            "data": build(CMD[cmd], payload, rid, flags=1 if auth else 0).hex()}


class Judges(unittest.TestCase):
    def test_requests_of_reads_the_datagram(self):
        r = t_ctl.requests_of([e(1.0, "GET_STATS", 7), {"dir": "from_radio", "radio_port": 7251}])
        self.assertEqual([(x["cmd"], x["id"], x["auth"]) for x in r], [("GET_STATS", 7, False)])

    def test_ids(self):
        ok = t_ctl.requests_of([e(0, "GET_STATS", 1), e(0.5, "GET_STATS", 1), e(1, "IDENTIFY", 2)])
        self.assertEqual(t_ctl.judge_ids(ok), [])
        bad = t_ctl.requests_of([e(0, "GET_STATS", 1), e(1, "IDENTIFY", 1)])
        self.assertTrue(t_ctl.judge_ids(bad))
        bad2 = t_ctl.requests_of([e(0, "READ_LOG", 3, b"\x00\x00\x00\x00"), e(0.5, "READ_LOG", 3, b"\x00\x00\x00\x05")])
        self.assertTrue(t_ctl.judge_ids(bad2), "same id, another payload")

    def test_retransmits(self):
        five = t_ctl.requests_of([e(0.5 * k, "GET_STATS", 9) for k in range(6)])
        self.assertEqual(t_ctl.judge_retransmits(five, {9}), [])
        self.assertTrue(t_ctl.judge_retransmits(five[:4], {9}), "3 retransmissions only")
        fast = t_ctl.requests_of([e(0.2 * k, "GET_STATS", 9) for k in range(6)])
        self.assertTrue(t_ctl.judge_retransmits(fast, {9}))
        flash = t_ctl.requests_of([e(0.5 * k, "SET_CONFIG", 4) for k in range(33)])
        self.assertEqual(t_ctl.judge_retransmits(flash, {4}), [])
        self.assertTrue(t_ctl.judge_retransmits(flash[:10], {4}), "flash work: 16 s")

    def test_challenges(self):
        ok = t_ctl.requests_of([e(0, "GET_CHALLENGE", 1), e(0.1, "SET_CONFIG", 2, auth=True),
                                e(0.6, "SET_CONFIG", 2, auth=True), e(1, "GET_CHALLENGE", 3), e(1.1, "RESTART", 4, auth=True)])
        self.assertEqual(t_ctl.judge_challenges(ok), [])
        reuse = t_ctl.requests_of([e(0, "GET_CHALLENGE", 1), e(0.1, "SET_CONFIG", 2, auth=True), e(1, "RESTART", 4, auth=True)])
        self.assertTrue(t_ctl.judge_challenges(reuse))


if __name__ == "__main__":
    unittest.main()
