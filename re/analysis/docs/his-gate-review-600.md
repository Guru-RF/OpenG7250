# HIS gate review 600: fw/v2-m4 b3c42c81..0f4e95ef (the DDC0 slot one packet at a time, the safety tick between)

Verdict: **CLEARED**, no findings, one note. Cleared fw/v2-m4 head: 0f4e95ef.

## Range
- b3c42c81 is an ancestor of 0f4e95ef. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Files: board/app/src/p2.rs, crates/layout/tests/forbidden.rs.
- Saved in .work/clean-room/r600/.

## Scans
- **Message hit:** DMA. That is generic.
- stock and similar words: 0.
- **Removed asserts:** the slot's two pins (`ddc0_pass(chip, packets)` and the old ddc0_slot body), rewritten to the per-packet loop and slot_tick's body. They are as strict as before.

## Full line
- Log rgate-test-c3657a9d (old label). Its tree equals 0f4e95ef's (fd7494c3). ==COMMIT== 0f4e95ef72bd.
- 325 ok, 0 FAILED, 12 CLIPPY-OK, FULL-LINE-OK twice, 13 ==RUN==. DONE code 0.
- Flash: A and B each 225860, +192 (code +214, all P2::ddc0_slot; padding -22). Under 1 KB.

## Content
- **ddc0_slot now sends one packet at a time.** For each packet: slot_tick before every packet but the first, then ddc0_pass(chip, 1), then chip.complete().
  - The slot's cap and count (ddc0_slot_packets) are unchanged.
- **slot_tick** runs only when safety_tick_due: tick_key, then tick_limits. That is check_ticked's order, without its reads of 1027.
- **What it fixes:** beside a DUC stream, the four packets (3.2 ms of SPI, about 9.6 ms with the DRDY load and the radio factor) were one stretch with no limit check, past the 8 ms a section may take.

## N1: the slot with its ticks inside 1027's 10 ms bound
- The slot is still one stretch between two checks of 1027. Beside a DUC stream that stretch's bound is 10 ms (spec 4358a9a0). The ticks added inside it (tick_key and tick_limits, with their event sends) lengthen it.
- State the slot's worst case with its ticks under the DRDY load against that 10 ms. Or point at emu's hp_gap_beside_us on a run of this tree.
- For the measure run; not blocking.

## Clean-room
Our own firmware's scheduling. No stock behaviour; no hardware value.
