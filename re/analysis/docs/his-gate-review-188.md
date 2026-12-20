# HIS gate review 188

- Ranges:
  - fw/v2-m4 0afdf283..2d21739d (three commits);
  - spec/draft c3ffe6ce..e9c8deb2 (three commits).
- Neither range has merges, and each base is an ancestor of its head.
- Cleared HIS base: his/next 72c99f8b. These changes were written against it. 4333c01a is cleared (review 187 addendum) but not yet on origin at the time of writing.
- Verdict: **CLEARED, no findings.** Two observations, O1 and O2.
- Cleared heads: fw/v2-m4 2d21739d and spec/draft e9c8deb2.

## Logs

fw-m4's rgate-test-6fa8927e.log, rgate-test-2d6d1292.log and rgate-test-2d21739d.log each have:

- "test result: ok" ×285 and "test result: FAILED" ×0;
- FULL-LINE-OK;
- "rgate: ended DONE code 0";
- the ==COMMIT== line with the full id.

## fw

### 6fa8927e: stop_bound.rs refreshed (review 171's O1)

- The step maxima now come from emu's job on 3683aa56-emu-keys-ddc0, with emulator 535c02bd, whose ADC model is review 183's: tick_limits 294 µs, tick_key 897 µs, the longest stretch 3005 µs, and a check of 100 µs. The 200 µs for conversions is kept.
- I re-derived the bound: the period is 2000 + 3005 + 100 + 897 + 294 + 200 = 6496 µs. Adding 294 + 200 gives **6990 µs**, which matches the test's new bound of at most 7000 µs.
- Keeping 200 µs for conversions, now that the ADC model is realistic, is conservative.
- Tests only. Review 171's O1 is done for this head.

### 2d6d1292: Ddc0::wait_drop

- While DDC0 runs keyed beside a DUC stream at or below ddc0_keyed_max and the 0145 slot is withheld, the ring's oldest whole packets go as unintended losses: rx_lost, the 1035 sequence number, and byte 30 bit 0. Their gap entries are consumed.
- This follows spec 0145 (c) and B11.7, as cleared in review 166.
- This is a spec matter with no hardware content. Host tests are in ddc0_path.rs.

### 2d21739d: rx_frame::TX_ENABLE_BIT (HIS 80's MUST of 72c99f8b)

- `config_frame` writes P-RX-2's byte 0 without bit 2, the receive frame and the RF-off frame keep it clear, and only the key overlay may set it.
- A `debug_assert` guards the receive and RF-off frames. The doc comment cites HIS 80 72c99f8b with its tag, PROBABLE, rests on disassembly.
- The host test runs every byte 0 value, 0 to 255, through the receive frame, the builder's receive frame, RF off and a retune. Bit 2 is clear in every case, and the other bits are kept.
- The test values 0x0ECB1C2A and 0x10000000 are synthetic NCO words.
- This meets HIS 80's MUST.

**O1.** Spec 0146 (a) now asks for a refusal and a fault instead of this silent clear. That is a spec matter, and fw-m4 replaces it next. Both satisfy HIS 80: bit 2 never reaches a receive frame. So there is no HIS objection to either, nor to the order of the change.

## spec

- **c7291c1e.** Release notes and the r1.0 PR checklist to fw/v2-m1 3683aa56. Editorial.
- **f17172d6 and e9c8deb2.** Decision 0146, proposed and then accepted (a) by ON8ST, and applied:
  - Table P-1: P-RX-2 with byte 0 bit 2 set gets 48 at the write, and a stored set with it is not held at start (DDC0 reason 2).
  - B6.1: the check before each write, with INTERNAL_ERROR and the fault state (A3.5).
  - New test T-A1-112.
- The spec cites "[HIS] HIS 80" with the HIS's own wording ("most likely the FPGA's TX enable") and adds nothing beyond it.
- **O2.** The spec still names the P-RX-2 fields "bytes 9–18" and HIS 80 at 72c99f8b. That is consistent today. Once his/next 4333c01a is on origin (byte 18 bits 7:6 the rate index, byte 23 not), P-RX-2's field description and 0134's "byte 23 the rate index" must follow, as gate note 08247da1 lists. That is follow-up work, not a fault of this range.

## Scans

- fw diff: 11 lines, with HIS 80 in comments, ADC, and the two synthetic NCO words.
- spec diff: 23 lines, with HIS 80 ×19, and HIS 40, HIS 85, CH394, DMA, DAC, bias and ADC in existing references.
- Commit messages: HIS 80 and ADC.
- No stock value, no crystal or clock, and no local path.

## Safety (0023, 0025)

- 2d21739d puts HIS 80's MUST into code, and 0146 into the spec: the likely TX enable can never reach a receive or RF-off frame.
- The bound of the Table A3-2 chain is refreshed, at 6990 µs.
- Nothing weakens a rule.
