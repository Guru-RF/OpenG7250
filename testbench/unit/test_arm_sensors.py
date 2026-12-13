"""The emulator's arm path sets the supply and PA temperature first (openg7250, 13 Dec): with no sensor value the
supply reads 0 V and every arm gets INHIBITED (0091 (a)). arm_sensors, its hooks, and core's record of the sensors a
test sets itself. Fakes, no network.
GPL-3.0-or-later, (c) 2026 ON8ST."""
import io
import json
import unittest
from unittest import mock

from testbench import core, t_emu_a3 as E


def ctx_for(kind="emulator", fixtures=("sensor.set", "hw.observe")):
    return core.Ctx({"kind": kind, "radio": {"ip": "x"}, "fixtures": list(fixtures),
                     "control": {"address": "127.0.0.1:1"}})


class Fake:
    """hw.observe t_us and the sensor.set calls; radio_pause advances the radio clock."""

    def __init__(self, ctx, t_us=5_000_000):
        self.t, self.sets, self.pauses = t_us, [], []
        ctx.fixture = self.fixture

    def fixture(self, op, **a):
        if op == "hw.observe":
            return {"t_us": self.t}
        if op == "sensor.set":
            self.assertNoValue(a)
            self.sets.append((a["name"], a["raw"]))
        return {}

    @staticmethod
    def assertNoValue(a):
        assert "value" not in a, "the emulator takes raw words only (no sensor_conv)"

    def pause(self, s):
        self.pauses.append(s)
        self.t += int(s * 1e6)


class ArmSensors(unittest.TestCase):
    def run_it(self, ctx, fake, n=1):
        with mock.patch("testbench.p2.radio_pause", fake.pause):
            for _ in range(n):
                E.arm_sensors(ctx)

    def test_emulator_first_arm_sets_both_and_waits_2_s(self):
        ctx = ctx_for()
        f = Fake(ctx)
        self.run_it(ctx, f)
        self.assertEqual(sorted(f.sets), [("pa_temp_mc", 1500), ("supply_mv", 2760)])
        self.assertAlmostEqual(sum(f.pauses), E.SUPPLY_OK_S + E.ARM_MARGIN_S, places=3)
        self.assertTrue(any("supply_mv 13800 (raw 2760)" in n for n in ctx.notes), ctx.notes)

    def test_a_second_arm_in_the_test_sets_nothing_and_does_not_wait_again(self):
        ctx = ctx_for()
        f = Fake(ctx)
        self.run_it(ctx, f, 2)
        self.assertEqual(len(f.sets), 2)
        self.assertEqual(len(f.pauses), 1)

    def test_after_a_power_cycle_set_again(self):
        ctx = ctx_for()
        f = Fake(ctx)
        self.run_it(ctx, f)
        f.t = 100_000  # t_us restarted
        self.run_it(ctx, f)
        self.assertEqual(len(f.sets), 4)
        self.assertEqual(len(f.pauses), 2)

    def test_a_sensor_the_test_set_is_left_alone(self):
        ctx = ctx_for()
        ctx.__dict__["_sensors_test"] = {"supply_mv"}
        f = Fake(ctx)
        self.run_it(ctx, f)
        self.assertEqual(f.sets, [("pa_temp_mc", 1500)])

    def test_model_nothing(self):
        ctx = ctx_for(kind="model")
        f = Fake(ctx)
        self.run_it(ctx, f)
        self.assertEqual((f.sets, f.pauses), ([], []))

    def test_without_sensor_set_a_note_once(self):
        ctx = ctx_for(fixtures=("hw.observe",))
        f = Fake(ctx)
        self.run_it(ctx, f, 2)
        self.assertEqual(f.sets, [])
        self.assertEqual(sum("no sensor.set" in n for n in ctx.notes), 1)


class RawWords(unittest.TestCase):
    """The raw words from tb's simulated set, the one the emulator's store holds (emu_calibrate)."""

    def test_supply_13_8_v_and_25_degc(self):
        from testbench import encodings as enc
        self.assertEqual((E.arm_raw("supply_mv", 13_800), E.arm_raw("pa_temp_mc", 25_000)), (2760, 1500))
        lo, hi = enc.sen2_range(2, 0)
        self.assertTrue(lo <= 1500 <= hi, "PA temperature inside P-SEN-2's plausible range")
        self.assertTrue(lo <= 2760 <= hi, "the supply inside the same range (P-SEN-2 does not list it)")

    def test_the_set_converts_them_back_inside_the_supply_range_and_below_t3(self):
        from testbench import encodings as enc
        n, c = 4095, int.from_bytes(enc.sen1()[5:9], "big")
        v_mv = 2760 * c / n / 1000
        self.assertTrue(11_730 <= v_mv <= 15_870, v_mv)
        law = enc.sen6_law(enc.P4["P-SEN-6"])
        self.assertEqual(law(1500), 25_000)
        self.assertLess(law(1500), 70_000 - 5_000)

    def test_the_sets_supply_c_reaches_above_the_over_voltage_value(self):
        # the old c 3.3 read at most 3.3 V: the supply inhibit could never lift
        from testbench import encodings as enc
        self.assertGreater(4095 * int.from_bytes(enc.sen1()[5:9], "big") / 4095 / 1000, 15_870)


class Hooks(unittest.TestCase):
    def test_route_or_block_and_tx_path_and_arm_call_it_first(self):
        from testbench import t_b10_more as B
        calls = []
        with mock.patch.object(E, "arm_sensors", lambda c: calls.append("s")):
            ctx = ctx_for(kind="model")
            B.route_or_block(ctx, {0x20: 1 << 4})
            with mock.patch.object(E, "need_record", lambda c, h: calls.append("rec") or {0x20: 1 << 4}):
                E.tx_path(ctx, object())
            h = mock.MagicMock()
            with mock.patch.object(E, "need_token", lambda *a: calls.append("tok") or 1), \
                    mock.patch.object(E, "value", lambda *a: 1):
                E.arm(ctx, h, [])
        self.assertEqual(calls, ["s", "s", "rec", "s", "tok"])


class CoreRecordsTheTestsSensors(unittest.TestCase):
    def fixture(self, ctx, **a):
        class Sock(io.StringIO):
            def __enter__(self):
                return self

            def __exit__(self, *e):
                return False

            def sendall(self, b):
                pass

            def makefile(self):
                return io.StringIO(json.dumps({"ok": True}) + "\n")
        with mock.patch("socket.create_connection", lambda *x, **k: Sock()):
            ctx.fixture("sensor.set", **a)

    def test_a_tests_own_sensor_set_is_recorded_the_arm_paths_is_not(self):
        ctx = ctx_for()
        self.fixture(ctx, name="supply_mv", value=16_500)
        ctx.__dict__["_arm_sensor_call"] = True
        self.fixture(ctx, name="pa_temp_mc", raw=1500)
        self.assertEqual(ctx.__dict__["_sensors_test"], {"supply_mv"})


if __name__ == "__main__":
    unittest.main()
