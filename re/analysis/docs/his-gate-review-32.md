# HIS gate review 32 — clean-room check of fw/v2-m3 f3f844ff..84f3e0ba (emu-keys simulated values and pin facts)

Asked by openg7250 on 2026-12-10. There are two questions:
1. Does the range carry any hardware fact beyond his/next a2409b1c?
2. Review 31's noted check: does any simulated pin fact move an RF pin
   outside the identity check?

The range is one commit, 84f3e0ba (S2-6 B2), with the on8st noreply address
as author and committer. It touches 15 files (+357 −19). The diff is in
`.work/clean-room/r32/range.diff`.

## 1. Hardware facts

| What | Where | Source | Result |
| --- | --- | --- | --- |
| Board values P-PWR-2, P-RF-3, P-PWR-3, P-PWR-4, P-SEN-2, P-SEN-4, P-TIM-1, P-TIM-2, P-ATU-1 | `calset::values::simulated` | the reference model's simulated encodings (tb/v1.1 7e7ea26), marked SIMULATED: "none is a unit's value and none comes from the HIS" | ours, simulated |
| P-RF-4 steps 0, 10, 20 dB; P-ANT-1 default 1 | `frontend.rs`, `regmap.rs` | the reference model; "HIS-07 and HIS-08 give the real ones" | ours, simulated |
| `BUILD_HOLDS`, every board id | `freeze.rs` | the freeze rule (0094 (b)), names only | ours |
| Pin facts `emu_keys::FACTS` | `safety/src/emu_keys.rs` | the HIS's `keyseq::FACTS` kept where HIS gives them (PB14, bias channels, PA10, chain A bit 7, T/R TX levels; checked by a test). Simulated where HIS does not: PA10 per key, the RX attenuator in TX, SEND on the FPGA as a no-op step, the FPGA transmit enable as byte 0 bit 0 as a no-op step with the gate closed, bias settle 1 ms | HIS, plus simulated |
| Chain A TX low-pass bit per band, min(i, 6) | `main.rs` `CHAIN_A_BITS` | "SIMULATED P-RF-1 ... Never a fact of the radio" | ours, simulated |

- Every simulated value is marked as such. None is presented as a radio
  fact, and none is a stock value.
- The SEND choice does not touch HIS 85's HYPOTHESIS. It is a logged no-op
  step with no pin and no change to the step table.
- The release and measurement builds keep both main.rs locks, gated by
  `not(emu-keys)` alone (checked in forbidden.rs). Their `IN_FORCE` is the
  HIS's incomplete `FACTS`, so `run_key` refuses before any step.

No hardware fact beyond HIS a2409b1c, and no stock behaviour.

## 2. The noted check — W1

| Path | Uses simulated pin facts? | Behind the identity check? |
| --- | --- | --- |
| `BoardRf::key` → `run_key(&IN_FORCE, …)` | yes | **yes**: `may_key(identity_word())` comes first, re-applies the safe state and returns otherwise |
| `run_unkey`, `unkey_moves`, `safe_level_writes` | no: the step table's own pins and their safe levels | not needed |
| `bias_safe` (0131) | no: PB14 from `FACTS.dac_reset` (HIS), code 0 | not needed |
| `BoardRf::relay_state` → `CHAIN_A.on_state(state, &CHAIN_A_BITS)` → `spi1::shift_then(frame, safe::chain_a_latch_pulse)` | **yes**, the simulated P-RF-1 bits | **no** |

**W1.** `relay_state` runs when the relays are commanded to a TX state
(S2-5). That is before any key, and it does not pass the identity check. In
the emu-keys build, `CHAIN_A_BITS` holds a simulated bit for every band. A
TX state command on a radio running this build would therefore:
- shift a chain A frame built from a simulated bit over SPI1 (SCK PG11 and
  MOSI PD7, which chain B and the ATU latches share, per HIS 85), and
- give PA11 a rising edge.

Both are RF-section pins, moved by a simulated pin fact, outside the
identity check. That is exactly the case the noted check was set to catch.

It is not an immediate hazard. `relay_state` leaves PA10 alone, and in this
build PA10 goes low only in the key sequence, behind the identity check. So
chain A's outputs stay disabled (PA10 active-low output enable, HIS 85:
HIGH), and no filter relay switches. The safety then rests on PA10's
polarity, which is HIGH from the power-off path only, and on the shared
SPI1 lines not latching chain B or the ATU without their own strobes (HIS
85: whether chain A shifts other transfers is not known). A simulated fact
should not depend on that.

**Fix (one of these):**
- (a) In the emu-keys build, `relay_state` returns without a frame
  (`latched(false)`) unless `may_key(identity_word())` holds, read there as
  in `BoardRf::key`. forbidden.rs then checks for that guard, as it does for
  the key path's.
- (b) In the emu-keys build, use `[None; …]` as `CHAIN_A_BITS` until the
  identity is seen, for example as a const in a static that the identity
  check opens.

Either one makes "no simulated pin fact moves an RF pin outside the identity
check" hold by construction.

Seen and fine:
- Without the identity, `run_key` is never reached, so the simulated
  `FACTS` move nothing.
- The compile-time check `moves_exactly_the_key_sequence_pins(&IN_FORCE)`
  holds the simulated facts to the safe state's pin list.

**84f3e0ba: finding W1** (relay_state writes the simulated chain A bits
before the identity check). Otherwise there is no hardware fact beyond HIS
a2409b1c and no stock behaviour. With W1 fixed, a diff check is enough.

## Diff check of W1

fw-m3's 7809537c fixes W1 with fix (a): relay_state checks the identity
right before its SPI1 transfer, and forbidden.rs pins the check. See review
34, `his-gate-review-34.md`. **84f3e0ba with 7809537c: CLEARED.**
