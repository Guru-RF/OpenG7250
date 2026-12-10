"""T-B11-18 (0130): rx_lost and rx_late. The skips in DDC0 sequence numbers, and a forced loss judged against
B11.7's counts from GET_STATS before and after. No network. GPL-3.0-or-later, (c) 2026 ON8ST."""
import struct
import unittest
from unittest import mock

from testbench import core, p2, t_rx_loss as R


class Skipped(unittest.TestCase):
    def test_gaps(self):
        self.assertEqual(R.skipped([1, 2, 3]), 0)
        self.assertEqual(R.skipped([1, 2, 5, 6, 9]), 4)
        self.assertEqual(R.skipped([0xFFFFFFFE, 0xFFFFFFFF, 1]), 1)  # the wrap
        self.assertEqual(R.skipped([5, 3, 4]), 0)  # a restart backwards is no skip


class H:
    def __init__(self, seqs):
        self.seqs = seqs

    def recv_alive(self, s, port=None):
        if port == p2.PORT_DDC0:
            return [(p2.PORT_DDC0, struct.pack(">I", n) + bytes(4), 0.0) for n in self.seqs]
        return []


class Forced(unittest.TestCase):
    def go(self, fixtures, before, after, seqs, want):
        ctx = core.Ctx({"kind": "emulator", "radio": {"ip": "x"}, "fixtures": fixtures})
        vals = iter([before, after])
        with mock.patch.object(R, "counters", lambda ctx: next(vals)), mock.patch.object(ctx, "fixture", lambda *a, **k: {}):
            R.forced(ctx, H(seqs), "case", "rx.late", {"count": 3}, want)
        return ctx

    def test_counts_as_b11_7(self):
        ctx = self.go(["rx.late"], {"rx_lost": 2, "rx_late": 0}, {"rx_lost": 6, "rx_late": 3}, [1, 2, 4, 5, 9],
                      lambda n: {"rx_lost": n, "rx_late": 3})
        self.assertEqual([c["ok"] for c in ctx.checks], [True])
        self.assertIn("4 packets skipped", ctx.checks[0]["name"])

    def test_a_late_read_not_counted_fails(self):
        ctx = self.go(["rx.late"], {"rx_lost": 0, "rx_late": 0}, {"rx_lost": 1, "rx_late": 0}, [1, 3],
                      lambda n: {"rx_lost": n, "rx_late": 3})
        self.assertEqual([c["ok"] for c in ctx.checks], [False])

    def test_without_the_fixture_a_part(self):
        ctx = self.go([], {}, {}, [], lambda n: {})
        self.assertEqual((ctx.checks, len(ctx.parts)), ([], 1))


class Registered(unittest.TestCase):
    def test_registered_and_whole(self):
        import testbench.__main__  # noqa: F401
        self.assertTrue(core.REGISTRY["T-B11-18"].whole)


class CatalogueRow(unittest.TestCase):
    """Spec's cross-check of the 44d715b import: T-B11-18 needs both forced losses and has a TX half; T-A3-80 needs
    hw.trace and rf_off.fail."""

    def rows(self):
        import json
        from pathlib import Path
        cat = json.loads((Path(__file__).resolve().parents[1] / "catalogue" / "catalogue.json").read_text())
        return {t["id"]: t for t in cat["tests"]}

    def test_t_b11_18(self):
        r = self.rows()["T-B11-18"]
        self.assertEqual((sorted(r["needs"]), r["tx_part"]), (["rx.late", "rx.overrun"], True))

    def test_t_a3_80(self):
        self.assertTrue({"hw.trace", "rf_off.fail"} <= set(self.rows()["T-A3-80"]["needs"]))


if __name__ == "__main__":
    unittest.main()
