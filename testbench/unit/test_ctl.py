"""T-A1-93's judges of g7250ctl's traffic (A1.4, A1.10) on synthetic net.log entries. No network.
MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST."""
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


class Files(unittest.TestCase):
    def test_package_file_and_its_faults(self):
        from testbench.update import header
        import hashlib
        img = bytes(range(256)) * 4
        hdr = header(len(img), hashlib.sha256(img).digest(), version=(0, 1, 2), slot=2)
        good = t_ctl.package_file(hdr, img)
        self.assertEqual((len(hdr), len(good), good[:4]), (53, 53 + len(img), b"G7PK"))
        self.assertEqual(len(t_ctl.package_file(hdr, img, "length")), len(good) + 1)
        self.assertNotEqual(t_ctl.package_file(hdr, img, "magic")[:4], b"G7PK")
        self.assertEqual(t_ctl.package_file(hdr, img, "header_version")[4], 2)
        self.assertEqual(t_ctl.package_file(hdr, img, "signature_length")[50:52], b"\x00\x01")
        bad = t_ctl.package_file(hdr, img, "hash")
        self.assertNotEqual(hashlib.sha256(bad[53:]).digest(), bad[18:50])


class Replies(unittest.TestCase):
    def test_replies_to_a_port(self):
        import struct
        from testbench.mgmt import MAGIC
        d = struct.pack(">IBBBBIHHH", MAGIC, 1, 0, 2, 0, 7, CMD["RESTART"], 34, 0)
        ent = [{"dir": "from_radio", "radio_port": 7251, "peer": "10.0.0.2:40000", "t_us": 5, "data": d.hex()},
               {"dir": "from_radio", "radio_port": 7251, "peer": "10.0.0.2:40001", "t_us": 6, "data": d.hex()}]
        self.assertEqual([(r["cmd"], r["status"]) for r in t_ctl.replies_of(ent, 40000)], [("RESTART", 34)])

    def test_every_command_is_planned(self):
        names = {c for c, _ in t_ctl.every_command(None)} | {c for c, _ in t_ctl.SESSION_ONLY}
        names |= {t_ctl.LAST, "RESTART", "CHANGE_SECRET", "UPDATE_BEGIN", "UPDATE_BLOCK", "UPDATE_VERIFY", "UPDATE_ACTIVATE"}
        self.assertEqual(sorted(set(CMD) - names), [])


class Order(unittest.TestCase):
    def test_factory_reset_is_not_a_session_refusal(self):
        # spec: RESTART and FACTORY_RESET are accepted while armed or keyed; sent in the session it erased the secret
        self.assertNotIn("FACTORY_RESET", {c for c, _ in t_ctl.SESSION_ONLY})
        self.assertEqual(t_ctl.LAST, "FACTORY_RESET")


class Sum(unittest.TestCase):
    def test_the_binary_against_its_sha256(self):
        import hashlib
        import os
        import tempfile
        with tempfile.TemporaryDirectory() as d:
            b = os.path.join(d, "g7250ctl-5fada54")
            open(b, "wb").write(b"binary")
            open(b + ".sha256", "w").write(hashlib.sha256(b"binary").hexdigest() + "  g7250ctl-5fada54\n")
            self.assertTrue(t_ctl.ctl_sum_ok(f"{b} --local-port {{lport}} bench {{ip}}:{{port}}")[0])
            open(b, "wb").write(b"other")
            self.assertFalse(t_ctl.ctl_sum_ok(b)[0])
            self.assertFalse(t_ctl.ctl_sum_ok(os.path.join(d, "missing"))[0])


if __name__ == "__main__":
    unittest.main()
