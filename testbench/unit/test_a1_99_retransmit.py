"""T-A1-99 sends each yes-command as a host does (A1.4: the same bytes, every 500 ms, up to 5 times), so that a DHCP
borrow of the management socket (A1.2, A1.11 "Bound on a borrow", 0041) that loses one send cannot fail the check
(fw and emu, 7 Dec: 3 of 68 requests sent once were dropped while socket 7 was on port 68). No network.
MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST."""
import unittest
from unittest import mock

from testbench import t_auth
from testbench.core import Ctx


class Retransmit(unittest.TestCase):
    def run_no_secret(self, answers):
        ctx = Ctx({"radio": {"ip": "127.0.0.1"}, "fixtures": []})
        c = mock.MagicMock()
        c.__enter__.return_value = c
        sent = {"authed": [], "plain": [], "req": []}

        def authed(cc, cmd, secret, p, window=None):
            sent["authed"].append(cmd)
            return answers("authed", cmd)

        def plain(cc, data, window, cmd):
            sent["plain"].append(cmd)
            return answers("plain", cmd)

        def req(cc, cmd, payload=b""):
            sent["req"].append(cmd)
            return answers("req", cmd)

        with mock.patch.object(t_auth, "req_retransmit", req), mock.patch.object(t_auth, "Mgmt", return_value=c), mock.patch.object(Ctx, "net", mock.Mock()), mock.patch.object(t_auth, "RadioClock"), \
                mock.patch.object(t_auth, "authed_retransmit", authed), mock.patch.object(t_auth, "send_retransmit", plain), \
                mock.patch.object(t_auth, "identify", lambda cc: {11: b"\x00", 16: b"\0\0\0\x05"}), \
                mock.patch.object(t_auth, "counted", lambda cc: 0), mock.patch.object(t_auth, "get_config", lambda cc: {}), \
                mock.patch.object(t_auth, "first_secret", lambda cc, new: 0), mock.patch.object(t_auth, "st_of", lambda r: r):
            t_auth.no_secret(ctx, "x")
        return ctx, c, sent

    def test_every_request_goes_through_the_retransmitting_senders(self):
        ctx, c, sent = self.run_no_secret(lambda kind, cmd: 32)
        names = [x for x, _ in t_auth.auth_yes()]
        self.assertEqual((sent["authed"], sent["plain"]), (names, names))
        c.req.assert_not_called()
        self.assertEqual(sent["req"], ["GET_CHALLENGE"], "the later check, retransmitted too")
        c.authed.assert_not_called()
        self.assertTrue(next(k for k in ctx.checks if "every command marked yes" in k["name"])["ok"])
        self.assertTrue(any("DHCP client borrows its socket" in n for n in ctx.notes), ctx.notes)

    def test_a_request_never_answered_still_fails_the_check(self):
        ctx, c, sent = self.run_no_secret(lambda kind, cmd: None if (kind, cmd) == ("plain", "SET_CALIBRATION") else 32)
        self.assertFalse(next(k for k in ctx.checks if "every command marked yes" in k["name"])["ok"])

    def test_the_later_get_challenge_is_retransmitted_1137a46d(self):
        # 1137a46d: in the factory state the GET_CHALLENGE after the yes-commands arrived while the DHCP client held the
        # management socket and was dropped; sent once, the check failed. A1.4's retransmission gets its answer
        def answers(kind, cmd):
            return 0 if kind == "req" else 32
        ctx, c, sent = self.run_no_secret(answers)
        self.assertEqual(sent["req"], ["GET_CHALLENGE"])
        self.assertTrue(next(k for k in ctx.checks if "GET_CHALLENGE still answered" in k["name"])["ok"])
        ctx, c, sent = self.run_no_secret(lambda kind, cmd: None if kind == "req" else 32)
        self.assertFalse(next(k for k in ctx.checks if "GET_CHALLENGE still answered" in k["name"])["ok"])


if __name__ == "__main__":
    unittest.main()
