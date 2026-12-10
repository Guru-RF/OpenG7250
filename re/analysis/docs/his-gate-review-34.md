# HIS gate review 34 — fw/v2-m3 84f3e0ba..f6dee213 (review 32 W1 diff check, the A3.9a key steps, the transmit bias)

Asked by openg7250 on 2026-12-10. There are two questions:
1. Does the range carry any hardware fact beyond his/next 27a96e7a?
2. Does it move any RF pin outside the identity check?

The range has three commits, 7809537c, 70b03154 and f6dee213, each with the
on8st noreply address as author and committer. Their diffs are in
`.work/clean-room/r34/`.

## Review 32 W1 — 7809537c: fixed

`BoardRf::relay_state` now reads the identity right before the SPI1
transfer, in the emu-keys build only:

`#[cfg(feature = "emu-keys")] if !may_key(identity_word()) { return; }`

Without the identity there is no transfer and no PA11 edge. `on_state` has
already cleared `ok`, so chain A stays not latched and a key cannot follow.
forbidden.rs pins the check right before `spi1::shift_then(` and now counts
two identity reads, one in the key path and one in relay_state. This is fix
(a) of review 32. The comment on bands 6–9 sharing simulated bit 6 is a
simulation note, not a fact.

## Every RF-pin path in the range

| Path | When it runs | Behind the identity check (emu-keys)? | Release and measurement builds |
| --- | --- | --- | --- |
| `relay_state`: chain A frame | a TX state is commanded | **yes**, since 7809537c | `CHAIN_A_BITS` None (release) or confirmed bits (measurement): unchanged |
| `run_key` → `BoardSequence::key_step` → `KeySequence::key_step` (`key_level_writes`: PB14 high, PA10 low, T/R TX levels); the bias 0 words and `write_bias`; the chain A key frame with bit 7 set | a key | **yes**: `BoardRf::key` checks the identity before `run_key` | `IN_FORCE` = the HIS's incomplete `FACTS`: `run_key` returns FactsPending before any step (test `a_release_and_a_measurement_build_never_reach_a_key_step_…`) |
| unkey `TrBiasChainABack`: the bias 0 words and the chain A frame with bit 7 clear | only if `KEYED_BUSES`, which only a key's `BiasAndChainA` sets | **yes**, through the key | never set |
| `bias_safe` (0131) | a failed RF off while RF was on | not needed: PB14 low and code 0, both HIS safe levels | unchanged |
| FPGA steps (SEND, RF delay, transmit enable, RF off) | key and unkey | emu-keys: logged no-ops, nothing on the bus | transmit enable through `rx::key_frame`, refused while the gate is closed; SEND and RF delay have no path |

So no simulated pin fact, and no key step, moves an RF pin outside the
identity check in the emu-keys build.

One change of design, safe as it stands. `safe::KeySequence::key_step`
used to refuse every step, as a second guard. It now writes the step's pins.
In a release or measurement build the only guard is the completeness check
of `IN_FORCE`, which is the HIS's `FACTS`. That check is host-tested and
holds as long as HIS leaves a key fact open (SEND, the transmit enable bits,
the bias settle time). When HIS closes those facts, the key steps become
reachable in a release. That is the intended path (M4), and the gate will
see it in the HIS change that closes them.

## Hardware facts and their order

| What | Source | Result |
| --- | --- | --- |
| At `BiasAndChainA`: bias 0 words while PB14 is low, then PB14 high, so the first LD after RESET latches a 0 | HIS 85 "RESET and the 0 words, each alone" (a2409b1c) | HIS, followed exactly |
| PA10 low only after a TX frame with bit 7 clear is latched; the T/R bit (bit 7) set by a second frame after it; at the unkey, the frame with bit 7 clear behind PA10 high | HIS 85 (chain A order, bit 7 the T/R bit, PA10 active-low OE) | HIS |
| T/R lines at their TX levels; bias channels 2, 7, 8; drive on channel 1 | HIS 85 (`FACTS`; T/R levels PROBABLE) | HIS |
| Transmit bias codes `KeyPermit::bias` (P-PWR-5) to channels 2, 7, 8 after PB14 high, each code ≤ 1023 or refused; recorded in `DAC_BIAS_LAST` before the result | the calibration (0112), a unit value from the stored set, not in the firmware | no value in code |
| Step order: BiasAndChainA, TrAndRxAttenuator, Settle, Send, RfDelay, Rf | spec A3.9a item 4 | spec |
| On a failed bias write after PB14 high, `run_key` unkeys, and the unkey writes the 0s back behind PB14 low | ours, consistent with HIS 85 | fine |

No value, sequence or timing chosen by the factory firmware appears. Review
31 N1 is also done: emu_keys.rs tags "no side effect" HIGH.

**fw/v2-m3 84f3e0ba..f6dee213: CLEARED.** Review 32 W1 is fixed. There is no
hardware fact beyond HIS 27a96e7a, no stock behaviour, and no RF pin moved
outside the identity check.
