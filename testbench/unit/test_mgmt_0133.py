"""0133 (accepted 9 Dec, spec a40d53c): A1.10 tracks the per-source limit for at least 16 sources; the sources it
does not track share one window of 20 replies per second. T-A1-26's added case: 16 sources at 5 per second each (80
in all, under the total cap of 100) every request answered, mg_rate_drop not rising. No network.
GPL-3.0-or-later, (c) 2026 ON8ST."""
import unittest
from unittest import mock

from testbench import core, t_mgmt as M


class C:
    def __enter__(self):
        return self

    def __exit__(self, *a):
        return False

    def close(self):
        pass


def go(table, bound=16):
    """A radio whose table holds `table` sources; the rest share one window of 20 per second."""
    ctx = core.Ctx({"kind": "emulator", "radio": {"ip": "x"}})
    drops = {"n": 0}

    def flood_per(socks, cmd, secs, every):
        sent = round(secs / every)
        tracked, shared = socks[:table], socks[table:]
        left = 20  # the shared window over the second
        out = [sent] * len(tracked)
        for _ in shared:
            got = min(sent, left)
            left -= got
            out.append(got)
            drops["n"] += sent - got
        return out
    with mock.patch.object(M, "open_sources", lambda ctx, idx, most: [C() for _ in range(min(most, bound))]), \
            mock.patch.object(M, "flood_per", flood_per), mock.patch.object(M, "radio_pause", lambda s: None), \
            mock.patch.object(M, "m", lambda ctx: C()), \
            mock.patch("testbench.mgmt.stats", lambda c: {"mg_rate_drop": drops["n"]}):
        M.tracked_sources(ctx)
    return ctx


class Tracked(unittest.TestCase):
    def test_a_table_of_16_answers_every_request(self):
        ctx = go(16)
        self.assertEqual([c["ok"] for c in ctx.checks], [True, True])

    def test_a_table_of_4_fails(self):
        # the 0133 floor before fw's table: 4 tracked, 12 sharing 20 per second (60 sent): replies short and drops
        ctx = go(4)
        self.assertEqual([c["ok"] for c in ctx.checks], [False, False])

    def test_too_few_sources_bind_is_a_part(self):
        ctx = go(16, bound=10)
        self.assertEqual((ctx.checks, len(ctx.parts)), ([], 1))

    def test_80_per_second_in_all(self):
        self.assertEqual(M.TRACKED * round(1 / M.TRACKED_EVERY_S), 80)


if __name__ == "__main__":
    unittest.main()
