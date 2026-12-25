"""T-A3-80 (A3.9a item 1c, 0131; spec 44d715b's order): an RF off that keeps failing. The order on a synthetic
trace (the bias and PB14 at the first failure, the fault entry after the bias and before SEND, SEND t_rf_off after
the bias in guard mode, then T/R and chain A to receive), the rf-off log entry, and the skips until the endpoint
lists rf_off.fail and the image keys. No network. MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST."""
import unittest
from unittest import mock

from testbench import core, t_m3_faults as F, trace as T

FAIL = 1_000_000  # us: the first failure (rf_off.fail first_t_us)


def ev(t, kind, **k):
    return dict(t_us=t, kind=kind, **k)


def trace(bias_at=FAIL + 20, pb14_at=FAIL + 25, send_at=FAIL + 20 + 30_000, chain_at=None, keyed_after=False):
    """Keyed (bias on, chain A bit 7 set, T/R at TX) before the failure; then the bias, PB14, SEND (spec 8686ac46: the
    T/R lines PC7, PF6, PH11 back at RX, with PF4) and chain A's T/R bit 7 cleared as given."""
    chain_at = send_at + 100 if chain_at is None else chain_at
    out = [ev(10, "pa_dac", channel=c, value=500) for c in (2, 7, 8)]
    out += [ev(11, "gpio", pin="PB14", level=1)]
    out += [ev(12, "spi", bus="SPI1", data="80"), ev(13, "gpio", pin="PA11", level=0), ev(13, "gpio", pin="PA11", level=1)]
    out += [ev(14, "gpio", pin=p, level=1 - v) for p, v in T.TR_RX.items()]
    out += [ev(bias_at, "pa_dac", channel=c, value=0) for c in (2, 7, 8)]
    out += [ev(pb14_at, "gpio", pin="PB14", level=0)]
    out += [ev(send_at, "gpio", pin=p, level=v) for p, v in T.TR_RX.items()]
    # each frame as the emulator gives it (run a381f): one spi_byte, then PA11 0 and 1 at once (the rising edge latches)
    out += [ev(chain_at, "spi_byte", bus="SPI1", data="00"), ev(chain_at, "gpio", pin="PA11", level=0),
            ev(chain_at, "gpio", pin="PA11", level=1)]
    if keyed_after:
        out += [ev(chain_at + 10, "spi_byte", bus="SPI1", data="80"), ev(chain_at + 11, "gpio", pin="PA11", level=0),
                ev(chain_at + 11, "gpio", pin="PA11", level=1)]
    return out


def judge(events, fault_ms=1000, t_rf_off=30_000):
    return {n.split(" (")[0].split(":")[0]: ok for n, ok, _ in T.rf_off_fail_order(events, FAIL, fault_ms, t_rf_off)}


class Order(unittest.TestCase):
    def test_item_1c_in_order(self):
        self.assertTrue(all(judge(trace()).values()), judge(trace()))

    def test_bias_late_fails_the_fault_order(self):
        # the bias written 2 ms after the failure, after the fault entry at 1000 ms
        r = judge(trace(bias_at=FAIL + 2_000, pb14_at=FAIL + 2_005, send_at=FAIL + 2_000 + 30_000))
        self.assertFalse(r["INTERNAL_ERROR logged"])

    def test_fault_after_send_fails(self):
        self.assertFalse(judge(trace(), fault_ms=1_031)["INTERNAL_ERROR logged"])

    def test_send_before_t_rf_off_fails(self):
        self.assertFalse(judge(trace(send_at=FAIL + 20 + 20_000))["guard mode"])

    def test_no_log_entry_fails(self):
        self.assertFalse(judge(trace(), fault_ms=None)["INTERNAL_ERROR logged"])

    THEN = "then chain A's T/R bit 7 cleared in a later write than SEND's release, and every T/R line at its RX level"

    def test_chain_a_keyed_again_fails(self):
        self.assertFalse(judge(trace(keyed_after=True))[self.THEN])

    def test_chain_a_before_or_with_send_fails(self):
        """Spec 8686ac46: chain A's T/R bit 7 (a T/R relay or PA-enable line, HIS 85) is ordered with the relays; the
        image's order of dedd9601 (bit 7 first, the lines after)
        and the same write both fail."""
        self.assertFalse(judge(trace(chain_at=FAIL + 20 + 30_000 - 1_000))[self.THEN])
        self.assertFalse(judge(trace(chain_at=FAIL + 20 + 30_000))[self.THEN])

    def test_pb14_never_low_fails(self):
        ev_ = [e for e in trace() if not (e.get("pin") == "PB14" and e.get("level") == 0)]
        self.assertFalse(judge(ev_)["the bias channels 2, 7, 8 at 0 and PB14 low at the first failure"])

    def test_log_entry(self):
        self.assertEqual(F.rf_off_entry([(5, 900, "tx key"), (6, 1000, "fault 19 rf-off"), (7, 1001, "rf-off")]), 1000)
        self.assertIsNone(F.rf_off_entry([(5, 900, "tx key")]))


STEP = lambda n: "TEST emu-keys step: " + n
ITEM_1C = [STEP("rf-off"), STEP("rf-off-failed"), STEP("bias-safe"), "fault 19 entered (class 2)",
           "internal error rf-off", STEP("rf-gone"), STEP("send-released"), STEP("tr-bias-chain-a-back"),
           STEP("deferred"), STEP("pins-back")]


def log(texts):
    return [(i, 1000 + i, t) for i, t in enumerate(texts)]


class EmuKeys(unittest.TestCase):
    """fw-m3, 10 Dec: emu-keys logs 'TEST emu-keys step: NAME' per step; T-A3-80's order with no time bound."""

    def judge(self, texts):
        return F.emu_keys_order(F.emu_keys_sequence(log(texts)))[0]

    def test_item_1c_in_order(self):
        self.assertTrue(self.judge(ITEM_1C))

    def test_retries_repeat_later_and_other_lines_pass(self):
        self.assertTrue(self.judge(["session start"] + ITEM_1C[:6] + [STEP("rf-off"), STEP("rf-off-failed")]
                                   + ITEM_1C[6:]))

    def test_fault_before_bias_safe_fails(self):
        t = ITEM_1C[:2] + ITEM_1C[3:5] + [ITEM_1C[2]] + ITEM_1C[5:]
        self.assertFalse(self.judge(t))

    def test_send_released_before_rf_gone_fails(self):
        t = ITEM_1C[:5] + [ITEM_1C[6], ITEM_1C[5]] + ITEM_1C[7:]
        self.assertFalse(self.judge(t))

    def test_a_missing_step_fails(self):
        self.assertFalse(self.judge([x for x in ITEM_1C if x != STEP("deferred")]))

    def test_an_overflow_entry_fails(self):
        self.assertFalse(self.judge(ITEM_1C + ["TEST emu-keys step: 3 more not logged (queue full)"]))

    def test_tokens(self):
        self.assertEqual(F.emu_keys_sequence(log(ITEM_1C))[:5],
                         ["step:rf-off", "step:rf-off-failed", "step:bias-safe", "fault-19", "internal-error-rf-off"])


class Skips(unittest.TestCase):
    def ctx(self, fixtures, trace_file=None):
        c = core.Ctx({"kind": "emulator", "radio": {"ip": "x"}, "fixtures": fixtures})
        c.trace_file = trace_file
        return c

    def test_without_the_fixture(self):
        with self.assertRaises(core.Skip) as e:
            F.t_a3_80(self.ctx(["hw.trace", "hw.observe"]))
        self.assertIn("rf_off.fail", str(e.exception))

    def test_an_image_that_does_not_key(self):
        ctx = self.ctx(["rf_off.fail", "hw.observe"])
        host = mock.MagicMock()
        with mock.patch.object(F, "Host", lambda net: host), mock.patch("testbench.t_emu_a3.tx_path", lambda c, h: False):
            with self.assertRaises(core.Skip) as e:
                F.t_a3_80(ctx)
        self.assertIn("0129", str(e.exception))

    def test_no_transmit_enable_count_judged(self):
        import inspect
        self.assertNotIn("fpga_tx_enable_writes", inspect.getsource(F.t_a3_80))


class RetryTaken(unittest.TestCase):
    """emu 4b7adeae: rf_off.fail's read gives taken_t_us; the retry after the clear is a check where it is given."""
    def go(self, reads, window_s=5.0):
        it, t = iter(reads), [0.0]

        def wait():
            t[0] += 0.1
        return F.retry_taken(lambda: next(it), wait, lambda: t[0], FAIL, window_s)

    def test_taken_after_a_few_reads(self):
        ok, _, last = self.go([{"state": "cleared", "taken_t_us": None}] * 3 + [{"state": "cleared", "taken_t_us": FAIL + 9}])
        self.assertTrue(ok)
        self.assertEqual(last["taken_t_us"], FAIL + 9)

    def test_never_taken_fails(self):
        ok, detail, _ = self.go(iter(lambda: {"state": "cleared", "taken_t_us": None}, 0), window_s=0.5)
        self.assertFalse(ok)
        self.assertIn("no retry took", detail)

    def test_taken_before_the_failure_fails(self):
        self.assertFalse(self.go([{"state": "cleared", "taken_t_us": FAIL - 1}])[0])

    def test_a_read_without_the_key_is_a_part(self):
        ok, _, last = self.go([{"state": "cleared", "attempts": 4, "first_t_us": FAIL}])
        self.assertIsNone(ok)
        self.assertEqual(last["state"], "cleared")


class A0558f5bLog(unittest.TestCase):
    """emu's trial on a0558f5b (12 Dec): the image logged item 1c's order with CamelCase step names; the bench read
    the log during the session without keepalives (watchdog at 19.71 s) and asked READ_LOG 351 times, to a timeout."""
    CAMEL = ["TEST emu-keys step: RfOff", "TEST emu-keys step: RfOffFailed", "TEST emu-keys step: BiasSafe",
             "fault 19 entered (class 2): TX locked until reset, RX goes on", "internal error rf-off",
             "TEST emu-keys step: RfGone", "TEST emu-keys step: SendReleased", "TEST emu-keys step: TrBiasChainABack",
             "TEST emu-keys step: Deferred", "TEST emu-keys step: PinsBack", "alive"]

    def test_camel_case_steps_in_order(self):
        ok, detail = F.emu_keys_order(F.emu_keys_sequence(log(self.CAMEL)))
        self.assertTrue(ok, detail)

    def test_camel_case_out_of_order_still_fails(self):
        texts = list(self.CAMEL)
        texts[2], texts[3] = texts[3], texts[2]  # the fault before BiasSafe
        self.assertFalse(F.emu_keys_order(F.emu_keys_sequence(log(texts)))[0])

    def test_the_log_is_read_after_the_session_ends(self):
        import inspect
        src = inspect.getsource(F.t_a3_80)
        self.assertLess(src.index("h.stop()"), src.index("read_log(c, n0 + 1"))


class NoOpLines(unittest.TestCase):
    """emu's rerun on a0558f5b with 2ec3ddd8 (12 Dec): every expected entry reported missing and 16 'overflow' tokens:
    the build's FPGA no-op lines ('TEST emu-keys: <step> (simulated: ...)') were taken for the queue's overflow."""
    NOOP = "TEST emu-keys: {} (simulated: a no-op step, the FPGA gate closed)"

    def texts(self):
        out = ["TEST emu-keys step: Rf", self.NOOP.format("SEND asserted"), self.NOOP.format("RF delay"),
               self.NOOP.format("FPGA transmit enable on"), A0558f5bLog.CAMEL[0], self.NOOP.format("RF off")]
        out += A0558f5bLog.CAMEL[1:]
        out[6:6] = ["TEST emu-keys step: RfOff", "TEST emu-keys step: RfOffFailed"] * 30  # the retries before the rest
        return out

    def test_no_op_lines_are_expected_not_overflow(self):
        seq = F.emu_keys_sequence(log(self.texts()))
        self.assertEqual(sum(k.startswith("noop:") for k in seq), 4)
        self.assertIn("noop:send-asserted", seq)
        self.assertNotIn("overflow", seq)
        ok, detail = F.emu_keys_order(seq)
        self.assertTrue(ok, detail)

    def test_the_tail_past_16_entries_is_judged_and_shown(self):
        seq = F.emu_keys_sequence(log(self.texts()))
        self.assertGreater(seq.index("step:pins-back"), 16)
        self.assertIn("step:pins-back", F.emu_keys_order(seq)[1])

    def test_a_real_overflow_still_fails(self):
        texts = self.texts() + ["TEST emu-keys step: 12 more not logged (queue full)"]
        seq = F.emu_keys_sequence(log(texts))
        self.assertIn("overflow", seq)
        self.assertNotIn("step:12-more-not-logged-(queue-full)", seq)
        ok, detail = F.emu_keys_order(seq)
        self.assertFalse(ok)
        self.assertIn("an overflow entry", detail)

    def test_another_emu_keys_line_neither_step_nor_overflow(self):
        seq = F.emu_keys_sequence(log(["TEST emu-keys: identity 0x4737454d present"]))
        self.assertEqual(seq, ["emu-keys?"])


class ReadLogEnds(unittest.TestCase):
    """read_log ends on a page that does not move on, and at LOG_PAGES_MAX pages, never asking for ever."""

    def go(self, pages, complete=False):
        from testbench import mgmt as G
        asked = []

        def req(c, cmd, payload):
            asked.append(int.from_bytes(payload, "big"))
            p = pages(asked[-1])
            return {"status": 0, "payload": b"".join(q.to_bytes(4, "big") + (5).to_bytes(4, "big") + bytes([1]) + b"x"
                                                     for q in p)}
        c = mock.Mock()
        with mock.patch.object(G, "req_retransmit", req):
            if complete:
                with self.assertRaises(core.Missing) as e:
                    G.read_log(c, 3, complete=True)
                return asked, c, str(e.exception)
            return asked, c, G.read_log(c, 3)

    def test_reads_on_to_the_empty_page(self):
        asked, c, out = self.go(lambda f: [f, f + 1] if f < 7 else [])
        self.assertEqual(([e[0] for e in out], asked), ([3, 4, 5, 6], [3, 5, 7]))
        self.assertEqual(c.log_stall, "")

    def test_a_page_of_older_entries_ends_the_read(self):
        asked, c, out = self.go(lambda f: [1, 2] if f >= 5 else [3, 4])
        self.assertEqual(([e[0] for e in out], asked), ([3, 4], [3, 5]))
        self.assertIn("none numbered 5 or later", c.log_stall)

    def test_complete_fails_on_it(self):
        asked, c, why = self.go(lambda f: [0], complete=True)
        self.assertEqual(asked, [3])
        self.assertIn("none numbered 3", why)

    def test_bounded(self):
        from testbench import mgmt as G
        asked, c, out = self.go(lambda f: [f])
        self.assertEqual(len(asked), G.LOG_PAGES_MAX)
        self.assertIn("still more after", c.log_stall)


if __name__ == "__main__":
    unittest.main()
