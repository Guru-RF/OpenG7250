# HIS gate review 39 — fw/v2-m3 8832b4cf..89f8af03 and fw-m3's emu-keys pin-fact list

Asked by openg7250 on 2026-12-10. There are two questions:
1. Does each simulated pin fact stand in for the HIS fact it names, with the
   right tag?
2. Does any RF pin move outside the identity check?

The HIS base is his/next d3da8b9e. Its HIS 80 and 85 text for these points
is the same as at 27a96e7a, which the list cites.

**The range** is four commits, each with the on8st noreply address as author
and committer:
- e396e7be: F1, the T/R bit moves with the T/R lines.
- 1f205077: F2, the key across passes.
- 6ede5051: B4, the test-image mark.
- 89f8af03: B5, boot and update refuse a marked image without the identity.

The diffs, the list (`emu-keys-pin-facts-89f8af03.md`) and the HIS text
used are in `.work/clean-room/r39/`.

## 1. The pin-fact list against the HIS

| # | Simulated fact | HIS fact it stands in for (d3da8b9e) | Tag in HIS | Tag in the list | Result |
| --- | --- | --- | --- | --- | --- |
| 1 | `chain_a_oe_per_key`: PA10 enabled at each key, disabled at each unkey | HIS 85 "SPI1 chain A": "PA10 (output enable): raising it drops all of chain A's outputs together, the filter relays and bit 7"; HIS question 3 | HYPOTHESIS | HYPOTHESIS | right |
| 2 | `rx_attenuator_tx`: no chain B write | HIS 85 "SPI1 chain B": "front end off in transmit: the preamp and attenuator selectors at their transmit (off) value", a safety constraint for the receive path; chain B bit meanings MEDIUM to HYPOTHESIS | PROBABLE | PROBABLE | right; see note |
| 3 | `send`: a logged no-op on the FPGA, no pin | HIS 85 "T/R lines": "one of PC7, PF6 and PH11 is likely the rear SEND output; which one is open" | HYPOTHESIS | HYPOTHESIS | right |
| 4 | `fpga_tx_enable`: byte 0, bits 0x01, a no-op with the gate closed | HIS 80: the frame's transmit status bits are the FPGA's transmit enable (PROBABLE), in byte 0 (PROBABLE); which bits is not known | PROBABLE, PROBABLE | PROBABLE, PROBABLE | right; 0x01 is the simulation's |
| 5 | `bias_settle_us` 1000 | HIS 85 "SPI2 PA DAC": "Bias settle time after the transmit values are written: not known" (HIS-12) | not known | not known | right |
| kept | PB14 and bias channels 2, 7, 8 | HIS 85 "SPI2 — PA bias and drive DAC (VERIFIED)" | VERIFIED | VERIFIED | right |
| kept | PA10 as chain A's output enable; bit 7 the T/R bit, set in transmit | HIS 85 table (OE inactive until a bit-7-clear frame, HIGH); "Bit 7 (the T/R bit) set in transmit" | HIGH; PROBABLE | PROBABLE (bit 7) | right |
| kept | T/R TX levels PF4 low; PF6, PC7, PH11 high | HIS 85 "T/R lines" table | PROBABLE | PROBABLE | right |
| outside FACTS | chain A bit per band min(i, 6); RF delay a no-op; RF off reading 0x58024BF8 | P-RF-1 simulated (review 32); HIS 10 for the PWR word | — | simulated | right |

Every simulated fact names the HIS statement it stands in for, quotes it
correctly, and carries its tag. No HIS fact is changed. Each is `None` in a
release.

Note on #2. The simulation leaves the RX attenuator as it is, while HIS 85's
constraint wants the front end off in transmit. On the emulator there is no
receive front end to protect. For the radio, the unconditional assertion
`RX_ATTENUATOR_TX_NEEDS_A_WRITE` (e396e7be, checked by forbidden.rs) stops
the HIS fact landing in `FACTS` before chain B's TX write exists. That is
the right guard.

## 2. RF pins and the identity check

| Path | Behind the identity check? |
| --- | --- |
| e396e7be: chain A's frame with bit 7 set, latched (PA11, SPI1) at `TrAndRxAttenuator` with the T/R lines; `BiasAndChainA` now moves PB14 and PA10 only | yes: a key step, reached only through `BoardRf::key` |
| 1f205077: `KeyRun` carried over passes (`KEY_RUN`) | yes. Each pass re-enters through `BoardRf::key`, which reads the identity first. Without it, `KEY_RUN` is reset to a new run and nothing moves. Run starts only there. `KeyStep::Settle` no longer spins. An unkey abandons the run, and RF never came on. |
| `relay_state` | unchanged since 7809537c: identity before the transfer |
| 6ede5051, 89f8af03 | no RF pin. A header mark, the image tool, a start line, and image checks in the boot stage and the update path. |

No RF pin moves outside the identity check. In a release, `IN_FORCE` is the
incomplete HIS `FACTS`, so `KeyRun::start` takes no step.

## Hardware facts elsewhere in the range

- The only hardware fact used is HIS 10's PWR undefined space at
  0x58024BFC: it reads 0 on the Main (VERIFIED), with no side effect (HIGH).
  `board/common/src/emulator.rs` cites it with both tags.
- The header byte 30 `marks`, the image tool's refusal, and discovery byte
  23 set for the emu-keys build are all ours.
- No stock sequence, value or timing.

## Nit

- **N1:** from 89f8af03 on, **every** build reads 0x58024BFC: the boot stage
  at each start, the update path at verify, and the judgement of the other
  slot. That includes the release boot stage. The read is sound by HIS 10:
  RM0468 note 1 is VERIFIED, but the HIS marks it "not read on a unit", and
  the H725/H735 sameness is HIGH. A release only needs the identity when an
  image is marked, and a release image never is. Read it lazily in
  `image::check_for`: pass a closure, or take the identity only when
  `h.test_image()` is true. Then a release boot never depends on that read
  until a radio check has confirmed it. This is not a safety issue, since a
  bus fault would show at the first boot on the bench, before any RF.

**fw/v2-m3 8832b4cf..89f8af03 and the pin-fact list: CLEARED**, with nit
N1. Each simulated fact stands in for the HIS fact it names, with the right
tag. No RF pin moves outside the identity check. No hardware fact beyond
his/next d3da8b9e, and no stock behaviour.
