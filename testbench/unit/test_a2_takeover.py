import struct
import unittest
from unittest import mock

from testbench import t_a2


class FakeHost:
    def __init__(self, items):
        self.items = list(items)

    def recv(self, timeout=0.5, from_port=None):
        out, self.items = self.items[:1], self.items[1:]
        return out


class Window(unittest.TestCase):
    def test_reads_both_in_turns(self):
        a = FakeHost([(1025, b"a1", 1.0), (1025, b"a2", 1.1)])
        b = FakeHost([(1025, b"b1", 1.0)])
        e = mock.MagicMock()
        e.more.side_effect = [True, True, False]
        e.left.return_value = 0.02
        with mock.patch.object(t_a2, "Elapsed", return_value=e):
            ga, gb = t_a2.split_window(a, b, 0.6)
        self.assertEqual(([d for _, d, _ in ga], [d for _, d, _ in gb]), ([b"a1", b"a2"], [b"b1"]))

    def test_seqs_from_one_port(self):
        got = [(1025, struct.pack(">I", 0) + b"x", 0), (1035, struct.pack(">I", 9), 0), (1025, struct.pack(">I", 1), 0),
               (1025, b"\x00", 0)]
        self.assertEqual(t_a2.seqs_from(got, 1025), [0, 1])

    def test_fresh_rate_drops_the_queue(self):
        h = mock.MagicMock()
        h.recv.return_value = [(1035, b"q", 0.0)] * 300  # queued while the test read registers
        h.recv_alive.return_value = [(1035, b"p", 0.0)] * 200 + [(1025, b"s", 0.0)] * 10
        self.assertEqual(t_a2.fresh_rate(h, 1035, 0.5), 400)
        h.recv.assert_called_once_with(0.05)

    def test_registered(self):
        import testbench.__main__  # noqa: F401
        from testbench import core
        self.assertTrue({"T-A2-07", "T-A2-08"} <= set(core.REGISTRY))


class PingPong(unittest.TestCase):
    """T-A2-09: every accepted arm dropped with TAKEOVER at the other host's next turn; notices picked from pushes."""

    def test_judgement(self):
        from testbench import t_a2
        self.assertEqual(t_a2.ping_pong_judgement([1, 1, 0, 1], [True, True, False, True]), [])
        self.assertEqual(t_a2.ping_pong_judgement([1, 1, 1], [True, False, True]), [1])
        self.assertEqual(t_a2.ping_pong_judgement([None, 0], [False, False]), [])

    def test_takeover_notices(self):
        import struct
        from testbench import p2, t_a2
        reg = lambda *pairs: b"\x00" * 4 + b"".join(struct.pack(">HI", a, v) for a, v in pairs)
        got = [(p2.PORT_REG, reg((p2.TX_ARM_STATE, 4 << 16)), 0), (p2.PORT_REG, reg((p2.TX_ARM_STATE, 2 << 16)), 0),
               (p2.PORT_REG, reg((p2.TX_ARM_STATE, 4 << 16 | 1)), 0), (p2.PORT_DDC, b"x" * 60, 0)]
        self.assertEqual(t_a2.takeover_notices(got), [4 << 16])


class LogFloor(unittest.TestCase):
    def test_zero_entries_allowed_only_where_locked(self):
        from testbench.t_a2 import log_floor
        self.assertEqual((log_floor(True), log_floor(False)), (1, 0))


if __name__ == "__main__":
    unittest.main()
