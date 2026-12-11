# HIS gate review 47: clean-room check (fw/v2-m1, tb/v1.1, spec/draft) and emu's DDC0 trial NOTE

- Date: 2026-12-11. Reviewer: openg7250-gate. Asked by openg7250.
- Base: his/next d3da8b9e; review 36's cleared model answers (gate/review-2 37dce61a).
- Ranges as asked: fw/v2-m1 a91688ed..443dcf0c, tb/v1.1 8ce6405f..591c083f,
  spec/draft 39948da7..2faf8fb8.
- Gaps since the last gated heads (review 45: m1 dc502c27, spec dc9f014; review 44:
  tb bf1ce28), reviewed too, so the diffs are dc502c27..443dcf0c, bf1ce28..591c083f
  and dc9f014..2faf8fb8:
  - m1: a947a245, 3aabb8b8, 1137a46d, 42e0c391, a91688ed;
  - tb: 0731ef2f, 8ce6405f;
  - spec: 7fc36ccc, 39948da7.
  Each gated head is an ancestor of the range's start.
- NOTE: `.work/fw-92aea5a-dd-NOTE-trial.txt` (emu-ddc0 trial on fw/v2-m4 92aea5a7,
  emu/bench 4eab6a59, tb 4a5c0b5).
- Diffs and the added-line extract are in `.work/clean-room/r47/`.

## fw/v2-m1 dc502c27..443dcf0c: CLEARED

- Most of the diff is clippy's style changes, with behaviour unchanged: let chains,
  `is_multiple_of`, `as_chunks`, `div_ceil`, type aliases and `const` asserts. Two
  allows were added and argued: `mut_from_ref` on `Once` and `large_enum_variant`.
- Ddc0 now keeps byte 30 bit 0 and clears it at a session end (fw-m4's F1). This is
  protocol state only.
- A stop of DDC0 is no loss (spec d8a4468e). This is ring and protocol accounting.
- LINK_STATUS now gives refusal reason 1 on a down link and from start (B5.8). The
  comment's "until PHY_CFG shows it up" is HIS 40 (cleared).
- T-A1-38: an unkey's pushes are flushed before a management reply, with a 1 ms wait
  under B9.4. This is protocol timing from the spec, with no hardware value.
- 0135: the authentication-failure table holds 16 entries and one shared entry.
  This is protocol only.
- The comment on `unasked.rs` now cites spec dc9f014. The forbidden.rs scans were
  extended (code_of literals, T-A1-71 order, T-A1-38, once.rs).
- Every pin and hardware item named in these lines was already in the context lines
  and cleared HIS:
  - PB14 and VrefL (HIS 85);
  - the latch strobes PD13, PG2 and PG5;
  - the RM0468 unique-ID address;
  - the nominal DRDY of about 48 kHz and 8 per DRDY at 384 kS/s (HIS 80).

  No new pin, register value, timing or stock sequence.

## tb/v1.1 bf1ce28..591c083f: CLEARED

- refmodel:
  - the `seq.set` fixture;
  - takeovers logged at most once per second per pair;
  - UPDATE_ACTIVATE and ROLLBACK as commanded resets with RF present;
  - an abandoned update makes no restart while RF is present.

  All of these are the spec's A1.8, A1.9 and A2.4. Model only.
- Tests:
  - T-A1-36, -37, -41, -49, -51;
  - T-A2-09;
  - T-B6-07;
  - T-B8-18 (S1 is the model's simulated 2.0, P-PWR-2 pending);
  - T-A3-80's retry check;
  - T-A1-99's retransmission;
  - `take_loss_flag` (fw-m4 F1).

  All of these are protocol and fixture level.
- 0731ef2f is the product/spec copy of spec b7d6d47, which review 43 already
  cleared. The catalogue was rebuilt.
- The `rf_off.fail` row's "PWR 0x3F8; HIS 10 his/next 27a96e7a" was already in
  bf1ce28. Only the row's text around it changed, and HIS 10 is cleared.

## spec/draft dc9f014..2faf8fb8: CLEARED

- Analysis:
  - run tables for the two emulator builds (m4-evidence section 7, r1.0-status);
  - the checklist and status updated up to 0129–0135;
  - release notes for the host-visible changes (B11.7, B5.4, B5.8, A1.10, GET_STATS).
- 0135 and A1.10's two sentences. The B11.7 and Table M-6 `rx_lost` note, "a stop is
  no loss". The CHANGELOG and traceability rows.
- None of it is a hardware statement. The `rx_late` row's [HIS] HIS 80 F4-Q6 citation
  is unchanged.

## The NOTE: no hardware fact beyond his/next d3da8b9e and review 36, but one line

What the NOTE states, against the base:

- DRDY at a fixed rate of about 48 kHz at every rate index, with 8, 4, 2 and 1
  samples per block at indexes 0 to 3 (384, 192, 96 and 48 kS/s). HIS 80 gives
  this: the 0x04 row ("8/4/2/1 per DRDY for rate index 0–3"), the sample-rate line,
  and DRDY about 48 kHz (MEDIUM). Review 36 C.10 and C.12 cleared it as the model's
  basis. HIS 80 is cited.
- The emulator runs the image at one instruction per core cycle, at the core
  frequency the image sets up itself; a real Cortex-M7 can issue two a cycle. No
  frequency is given. Dual issue is a public property of the core, not a board fact.
- Packets of 1444 bytes, sequence numbers, rx_lost and rx_late: spec.
- The run results (watchdog restart, no DDC0 after it, the counters, rows T-B11-05,
  -17 and -18) are firmware-in-emulator observations. They are not hardware facts.

| # | Text | Problem | Change |
| --- | --- | --- | --- |
| L1 | §1: "the rate index (configuration frame byte 23, **low 2 bits**)" | This is review 36's L3 again. Bits 0–1 are the model's choice: emu said the choice does not come from the RE. HIS 80 says only "byte 23 most likely the rate index (MEDIUM)". Unmarked, a reader on the product side takes the bit field as a hardware fact and may build it into a release frame. It is not a leak, since nothing stock-derived is in it. It is a labelling slip in a text that has already gone to fw-m4. | Send fw-m4 a one-line correction: "byte 23's low 2 bits are the emulator's choice; HIS 80: byte 23 most likely the rate index (MEDIUM), the bit field not known". In later NOTEs, mark it the same way each time. |

Nit N1: §1 says that whether the real FPGA keeps DRDY fixed and sets the block size
per rate "is not in the HIS". In fact HIS 80 states it, at MEDIUM: DRDY is about
48 kHz and gives 8/4/2/1 samples per rate index. The open parts are the absolute
rate, which is unmeasured, and F4-Q6 (late service). The NOTE errs on the safe side,
so no change is needed. Emu may want to cite it precisely next time.

## Verdict

- fw/v2-m1 dc502c27..443dcf0c, tb/v1.1 bf1ce28..591c083f and spec/draft
  dc9f014..2faf8fb8: **CLEARED**.
- NOTE: it carries no hardware fact beyond his/next d3da8b9e and review 36. Line L1
  must still be fixed: fw-m4 gets the correction that byte 23's low 2 bits are the
  emulator's choice. No diff check is needed for that.
