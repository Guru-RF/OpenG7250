# HIS gate review 212: emu/bench e4c933ee..7ece38d3

Requested by openg7250 on 2026-12-21. Four commits, pushed.

## Range checks
- e4c933ee is an ancestor of 7ece38d3. The range has four commits and no merges.
  origin/emu/bench is 7ece38d3.
- Author and committer are on8st on all four.
- Twelve files changed, all under re/emu. Nothing under his/ or product/.
- Saved for the record: .work/clean-room/r212/emu.diff and msgs.txt.

| Commit | What it does |
|---|---|
| 97d83f09 | key.log gets an rf list, `{t_us, on}`, with from_rf, count_rf and next_rf, in pages of 5000. It shares key's cap and `dropped`. |
| b0113952 | time.wait's slow-call limit becomes 10 s plus 1.5 times the wait divided by r. r is the median of the row's last 20 waits of 100 ms or more, at least 0.1. It is a note only, never a status. |
| 075730e1 | The socket diag's exti10_mask record carries the whole IMR1 word (`imr`) and the bits each write changed (`chg`). |
| 7ece38d3 | m1_smoke keeps a failing check's output. Checks and verdicts are unchanged. |

## Checks

**The rf list (97d83f09).**
- `on` is 1 when key.log's key is 1 and the drive is above 0. It goes to 0 at the first
  of three events: the drive back to 0, the key back to 0, or the DAC reset.
- It is built only from terms the bench already used: key.log's key, chosen from HIS 85,
  and the drive, PA DAC channel 1. HIS 85's channel map at f36227a6 gives channel 1 as
  "drive level". rf.log already reports the same RF state.
- The model change only observes. KeyRfCheck reads state and appends an entry. It is
  called at the chain A latch edge, the port A write and the PA DAC latch or reset, and
  writes nothing to the plant.
- FIXTURES.md says plainly that the list is the emulator's model of RF from the drive
  word, not a measured RF output.
- The "30 to 32 ms before the key bit clears" in PRODUCT-RUNNER.md is from the 3683aa56
  runs. 3683aa56 is the product's own fw commit, on fw/v2-m1 and fw/v2-m4, so the figure
  is the open firmware's own timing, not stock behaviour.

**key_rf_check.py.** It drives the plant with real latches: two DAC bytes and an LD
edge, in the word form of HIS 85, and chain A bytes 0x85 and 0x05 on SPI1. It checks
seven cases:
- the key alone;
- the drive at 300;
- a bias channel non-zero, which gives no entry;
- the drive back to 0 while keyed, which gives on 0;
- the key off;
- the drive while unkeyed, then a re-key;
- the DAC reset.

This is an RE-side self-check. Its addresses and bytes stay in re/emu.

**Slow-call limit (b0113952).** This is wall-time bookkeeping in the harness, with no
hardware fact in it. The 0.22 and 0.79 ratios are emulator speeds. The limit never sets
a status, so it cannot hide a failure. A stall is still noted because of the 0.1 floor.

**IMR1 word (075730e1).** This is a diag record on the RE side. It names line 13 (the
CH394 INT#) beside line 10, both cleared in HIS 40 and HIS 80. It is observational only.

**m1_smoke (7ece38d3).** Only the handling of output changed: the last 20 lines go under
the FAIL line and the whole output into a fail log. The checks and verdicts are
unchanged.

**The four checks:**
- **Traceability:** the bench-facing text (FIXTURES, PRODUCT-RUNNER) uses only bench
  terms and HIS-cleared pins and channels: PA10 (already there), chain A's key bit, and
  PA DAC channels 1, 2, 7 and 8. It adds no new address or pin.
- **Tags:** no HIS statement changes, so no tag is claimed.
- **Indirect leaks:** none. No stock sequence, timing, value or format enters.
- **Safety under 0023 and 0025:** the rf list cannot report RF on unless the key is 1
  and the drive is above 0. An image that never keys leaves it empty, which the stock
  probe confirms.

## Scans
- **Token scan of the diff:** the hits are bias, latch, DAC, the chain A key bytes, the
  SPI and GPIO monitor commands, and the register addresses in key_rf_check.py's
  plant setup. They are all RE-side emulator terms. The bench-facing docs hold none of
  the addresses.
- **Commit-message scan:** 0xFFFFFFFF, CH394, DAC, EXTI, bias, latch and rcc. These are
  emulator and HIS-cleared names. No withheld stock item is described.

## Evidence from openg7250
- The whole smoke at 7ece38d3 was ALL PASS: self-check 68 pass and 3 skip, T-EMU-61 5 of
  5, key_rf_check ALL PASS.
- The earlier rcc_ccip failure on 075730e1 passed 3 of 3 alone. It is a load flake, of a
  class also seen on 13 Dec.
- Stock rule: the V1.0.1 Main rate probe gives the same result before e4c933ee and after
  7ece38d3: the same rate steps, frames and blocks, RX mode reached, and key.log empty
  (count_key, count_hp and count_rf all 0).
- rx_fixtures_check was 10 of 10 before and 9 of 10 after. The one miss is a "Machine
  paused" read at host load 22, the known flake class.

## Verdict
CLEARED, no findings.

## Note for tb
When tb uses the rf list for T-A3-81, it should use the fixture's name and fields only:
key.log, rf, t_us, on, from_rf, count_rf and next_rf. It should describe the condition as
"the bench reads RF off", without naming the drive channel, the chain or a command byte.
This is the same rule as review 157's note on follow_drive.
