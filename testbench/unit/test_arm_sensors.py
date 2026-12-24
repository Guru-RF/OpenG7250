"""The emulator's arm path sets the supply and PA temperature first (openg7250, 13 Dec): with no sensor value the
supply reads 0 V and every arm gets INHIBITED (0091 (a)). arm_sensors, its hooks, and core's record of the sensors a
test sets itself. Fakes, no network.
MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST."""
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


class CoreRawFallback(unittest.TestCase):
    """sensor.set on an endpoint that takes raw words only: on the emulator without sensor_conv the raw word comes
    from tb's simulated set (T-A3-03's own rise, T-A3-73's coupler reading, every other row); elsewhere a skip."""

    def args(self, kind, name, value, conv=None):
        ep = {"kind": kind, "radio": {"ip": "x"}, "fixtures": ["sensor.set"],
              "fixture_options": {"sensor.set": ["raw"]}}
        if conv:
            ep["sensor_conv"] = conv
        return core.Ctx(ep).sensor_raw_args(dict(name=name, value=value, while_keyed=True))

    def test_emulator_without_sensor_conv_uses_the_simulated_set(self):
        self.assertEqual(self.args("emulator", "pa_temp_mc", 55_000), dict(name="pa_temp_mc", raw=2100, while_keyed=True))
        self.assertEqual(self.args("emulator", "fwd_power_mw", 150_000)["raw"], 3546)
        self.assertEqual(self.args("emulator", "fwd_power_mw", 50_000)["raw"], 2048)

    def test_a_sensor_the_set_gives_no_law_for_still_skips(self):
        with self.assertRaises(core.Skip):
            self.args("emulator", "current_ma", 1_000)

    def test_an_endpoint_s_own_sensor_conv_wins(self):
        self.assertEqual(self.args("emulator", "pa_temp_mc", 25_000, {"pa_temp_mc": [100, 0]})["raw"], 250)

    def test_not_an_emulator_no_fallback(self):
        with self.assertRaises(core.Skip):
            self.args("radio", "pa_temp_mc", 25_000)


class PowerWords(unittest.TestCase):
    """The simulated set's forward and reverse constants (c1 100, c2 50) read every value the bench injects."""

    def w(self, raw, word=0):
        from testbench import encodings as enc
        c1, c2 = enc.POWER_C[2 * word] / 1e6, enc.POWER_C[2 * word + 1] / 1e6
        return (raw / 4095 * c1) ** 2 / c2 * 1000

    def test_round_trips_through_table_p_2(self):
        from testbench.encodings import sim_raw
        for mw in (500, 10_000, 50_000, 150_000):
            self.assertAlmostEqual(self.w(sim_raw("fwd_power_mw", mw)), mw, delta=mw * 0.005 + 5)

    def test_t_a3_73_s_readings_fall_either_side_of_l_100_w(self):
        from testbench.encodings import sim_raw
        self.assertLess(self.w(sim_raw("fwd_power_mw", 50_000)), 100_000)
        self.assertGreater(self.w(sim_raw("fwd_power_mw", 150_000)), 100_000)

    def test_t_a3_72_s_swr_2_5_stays_between_s1_and_s2(self):
        from testbench.encodings import sim_raw
        f, r = self.w(sim_raw("fwd_power_mw", 10_000)), self.w(sim_raw("rev_power_mw", 1_837), 1)
        rho = (r / f) ** 0.5
        self.assertTrue(2.0 < (1 + rho) / (1 - rho) < 3.0)

    def test_the_set_carries_the_constants(self):
        from testbench import encodings as enc
        v = enc.sen1()
        self.assertEqual([int.from_bytes(v[10 + 4 * k:14 + 4 * k], "big") for k in range(4)], list(enc.POWER_C))


class Hooks(unittest.TestCase):
    def test_route_or_block_and_tx_path_and_arm_call_it_first(self):
        from testbench import t_b10_more as B
        calls = []
        with mock.patch.object(E, "arm_sensors", lambda c, h=None: calls.append("s")):
            ctx = ctx_for(kind="model")
            B.route_or_block(ctx, {0x20: 1 << 4})
            with mock.patch.object(E, "need_record", lambda c, h: calls.append("rec") or {0x20: 1 << 4}):
                E.tx_path(ctx, object())
            h = mock.MagicMock()
            with mock.patch.object(E, "need_token", lambda *a: calls.append("tok") or 1), \
                    mock.patch.object(E, "value", lambda *a: 1):
                E.arm(ctx, h, [])
        self.assertEqual(calls, ["s", "s", "rec", "s", "tok"])


class WatchdogHost:
    """A session with the radio's watchdog (fw-m3, T-B10-49 on emu's count): a pause of more than 1 s with no High
    Priority keepalive ends it, unarmed, so a new token (A3.2); the next write starts a new session. An arm with any
    other token than the current one: BAD_TOKEN (10)."""

    def __init__(self, running=True):
        from testbench.p2 import TX_ARM_TOKEN
        self.running, self.hp_kw, self.token, self.alive, self.writes = running, {}, 0x1111, [], []
        self.pairs = [(TX_ARM_TOKEN, self.token)]  # up()'s session-start push

    def pause(self, s):  # radio_pause: no keepalive
        if self.running and s > 1.0:
            self.token += 1

    def recv_alive(self, timeout, *a, **k):
        self.alive.append(timeout)
        return []

    def write(self, pairs, timeout=0.3, radio=False):
        from testbench.p2 import ARM_MAGIC, TX_ARM, TX_ARM_STATE, TX_ARM_TOKEN
        self.writes.append(pairs)
        out = []
        for a, v in pairs:
            if a == TX_ARM:
                out.append((TX_ARM_STATE, 1 if v ^ ARM_MAGIC == self.token else 10 << 8))
            if a == TX_ARM_TOKEN:
                out.append((TX_ARM_TOKEN, self.token))
        return out


class SessionKeptAlive(unittest.TestCase):
    """T-B10-49 on emu's count (fw-m3, 13 Dec): up() first, then arm(), whose first arm_sensors paused 2.2 s with no
    keepalive; the watchdog ended the session, a new token, and the arm with up()'s token got BAD_TOKEN (10)."""

    def go(self, h, fn):
        ctx = ctx_for()
        f = Fake(ctx)
        with mock.patch("testbench.p2.radio_pause", lambda s: (f.pause(s), h.pause(s))):
            return fn(ctx), f

    def test_arm_after_up_keeps_the_session_and_its_token_accepted(self):
        h = WatchdogHost()
        st, f = self.go(h, lambda ctx: E.arm(ctx, h, h.pairs))
        self.assertEqual(st, (1, 0))
        self.assertEqual(h.token, 0x1111)
        self.assertAlmostEqual(sum(h.alive), E.SUPPLY_OK_S + E.ARM_MARGIN_S, places=3)
        self.assertEqual(f.pauses, [])

    def test_the_old_pause_would_have_carried_the_old_token(self):
        h = WatchdogHost()
        h.recv_alive = None  # as before the fix: a radio pause inside the session
        ctx = ctx_for()
        Fake(ctx)
        with mock.patch("testbench.p2.radio_pause", h.pause):
            E.arm_sensors(ctx)
        from testbench.p2 import ARM_MAGIC, TX_ARM, TX_ARM_STATE, value
        st = value(h.write([(TX_ARM, 0x1111 ^ ARM_MAGIC)]), TX_ARM_STATE)
        self.assertEqual(st >> 8 & 0xFF, 10)

    def test_no_session_running_a_radio_pause(self):
        h = WatchdogHost(running=False)
        _, f = self.go(h, lambda ctx: E.arm_sensors(ctx, h))
        self.assertEqual(h.alive, [])
        self.assertAlmostEqual(sum(f.pauses), E.SUPPLY_OK_S + E.ARM_MARGIN_S, places=3)

    def test_tx_path_after_up_keeps_the_session(self):
        h = WatchdogHost()
        with mock.patch.object(E, "need_record", lambda c, hh: {0x20: 1 << 4}):
            ok, _ = self.go(h, lambda ctx: E.tx_path(ctx, h))
        self.assertTrue(ok)
        self.assertEqual(h.token, 0x1111)
        self.assertTrue(h.alive)

    def test_route_or_block_passes_its_host(self):
        from testbench import t_b10_more as B
        h = WatchdogHost()
        self.go(h, lambda ctx: B.route_or_block(ctx, {0x20: 1 << 4}, h))
        self.assertEqual(h.token, 0x1111)
        self.assertTrue(h.alive)

    def test_a_second_arm_waits_no_more(self):
        h = WatchdogHost()
        ctx = ctx_for()
        f = Fake(ctx)
        with mock.patch("testbench.p2.radio_pause", f.pause):
            E.arm_sensors(ctx, h)
            f.t += int((E.SUPPLY_OK_S + E.ARM_MARGIN_S) * 1e6)
            E.arm_sensors(ctx, h)
        self.assertEqual(len(h.alive), 1)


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



class SensorsAlive(unittest.TestCase):
    """A long row moves the PA temperature and supply words by one LSB in turn, so none reads stuck past P-SEN-2's
    detection time (Table A3-2; emu 1594966a-emu-keys, T-A3-81 (b) code 9 from trial 65)."""

    def test_alternates_one_lsb_notes_once_not_the_tests_own(self):
        ctx = ctx_for()
        f = Fake(ctx)
        ns = [E.sensors_alive(ctx) for _ in range(3)]
        self.assertEqual(ns, [1, 2, 3])
        self.assertEqual(f.sets, [("supply_mv", 2761), ("pa_temp_mc", 1501), ("supply_mv", 2760), ("pa_temp_mc", 1500),
                                  ("supply_mv", 2761), ("pa_temp_mc", 1501)])
        self.assertEqual(sum("sensors_alive" in n for n in ctx.notes), 1)
        self.assertNotIn("_sensors_test", ctx.__dict__)
        self.assertFalse(ctx.__dict__.get("_arm_sensor_call"))

    def test_a_sensor_the_test_set_is_left_alone(self):
        ctx = ctx_for()
        ctx.__dict__["_sensors_test"] = {"pa_temp_mc"}
        f = Fake(ctx)
        E.sensors_alive(ctx)
        self.assertEqual(f.sets, [("supply_mv", 2761)])

    def test_alive_after_an_arm_changes_the_word(self):
        ctx = ctx_for()
        f = Fake(ctx)
        with mock.patch("testbench.p2.radio_pause", f.pause):
            E.arm_sensors(ctx)
        E.sensors_alive(ctx)
        temps = [r for k, r in f.sets if k == "pa_temp_mc"]
        self.assertEqual(temps, [1500, 1501])

    def test_model_or_no_sensor_set_nothing(self):
        for c in (ctx_for(kind="refmodel"), ctx_for(fixtures=("hw.observe",))):
            f = Fake(c)
            self.assertIsNone(E.sensors_alive(c))
            self.assertEqual(f.sets, [])

if __name__ == "__main__":
    unittest.main()
