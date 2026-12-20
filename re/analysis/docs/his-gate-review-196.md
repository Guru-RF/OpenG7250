# HIS gate review 196: spec/draft d62e87bf..f4b990b6 (B10.5 "unkeyed" = RF off) and fw/v2-m4 1594966a..24da722c (DUC FIFO in DTCM)

Requested by openg7250, 2026-12-20, as spec 0878526c..f4b990b6 and fw 1594966a..24da722c. Both
ranges are on origin, fetched. Cleared HIS base: his/next 4333c01a.

## Ranges

- spec: 0878526c (checklist and release notes) had not yet been through the gate, so I reviewed
  from the last cleared spec head, d62e87bf (review 189). d62e87bf is an ancestor of f4b990b6;
  two commits, no merges, author and committer on8st. Files: network-interface.md, CHANGELOG.md,
  r1.0-pr-checklist.md, release-notes-r1.0-draft.md.
- fw: 1594966a is an ancestor of 24da722c. dba7bdaf plus the merge 24da722c (first parent dba7bdaf,
  second f4b990b6). The remerge diff is empty. The merge brings only product/spec, and
  `git diff f4b990b6 24da722c -- product/spec` is empty.

## Scans

- spec diff: one hit, the T-A3-81 row, whose words are already cleared spec text.
- fw diff: CH394, BDMA, SRAM4, GPIOE, DTCM 0x20000000 and 128 KiB. These are the cleared CH394 on
  SPI6 (HIS 40), the FPGA bus on GPIOE (HIS 80), and the MCU's own memory map (public reference
  manual). The memory-slot linker files already name DTCM.
- Commit messages, the first-parent fw range and the spec range: CH394, SPI6, GPIO, DMA, with
  the same meaning. No stock content.

## spec: B10.5 and the Table A3-2 note (a correction)

- "Unkeyed" in B10.5's tolerance and in every timed unkey now means A3.9a item 4's first step:
  RF off (item 1c's FPGA write) with TX_STATE bit 0 clear. SEND follows once RF is gone. In guard
  mode SEND comes between t_rf_off and t_rf_off + 10 ms after RF off; with P_rf_off, no later
  than 10 ms after the first reading below it. T-A3-81 (a) and (b) and T-A3-73 now judge RF off
  and SEND separately.
- Safety (A3, 0023, 0025): the bound that protects the PA and the antenna is when RF stops, and it
  stays at +10 ms. Table A3-2's note already said "RF stopped ... relays then follow A3.9a", and
  A3.9a already ordered RF off, RF gone, SEND, relay. So the text now says what the order already
  required. The old T-A3-81 wording (SEND within +10 ms) could not be met with a guard time while
  keeping that order. The new SEND bound (+10 ms over t_rf_off) is a tightening: before, there was
  no upper bound for that step. t_rf_off is P-RF-3, simulated on the emulator (Annex P). No HIS or
  stock value enters.
- 0878526c, checklist and release notes: the counted run's figures (pass 200, fail 2, skip 93,
  blocked 29, error 1), the DUC underflow 6 of 1761, and open items. Status text only, nothing
  normative. The run's image 3683aa56 was cleared in review 182.

## fw: dba7bdaf, the DUC FIFO in DTCM

- p2::DUC gets `#[link_section = ".dtcm"]`. The section is NOLOAD, and main zeroes it with
  rx::clear_dtcm before any spawn on either executor (forbidden.rs checks the order).
- So the empty FIFO must be all-zero bytes. The two Option<u64> fields become `Ms` (time + 1,
  0 for none). Every use maps one to one. The getters still return Option<u64>, and 0 ms is
  kept. A time of u64::MAX ms cannot occur. The tests check that new() is all-zero bytes, that an
  all-zero FIFO reads as empty, and the encoding at 0, 1, 25, 2^40 and u64::MAX - 1. forbidden.rs
  checks that no Option field is left.
- The wrapper `Mutex<CriticalSectionRawMutex, RefCell<..>>` is also all-zero when zeroed: a
  RefCell borrow flag of 0 means not borrowed, and the raw mutex holds no state. The tests check
  the FIFO only, but this holds.
- Safety: underflow_since feeds B10.5's underrun unkey, and last_nonzero_ms feeds A3.9a item 6's
  t_blank. Both keep their meaning exactly. Only the CPU touches the FIFO (CH394 data is copied
  from SRAM4, and the FPGA bus is driven without DMA), so DTCM is not reached by a DMA it cannot
  serve.
- check-dtcm.py now also requires p2::DUC inside DTCM, at least 20 × 1440 bytes. It runs at image
  build, so the next image set's log should show it for each application ELF.
- RAM: AXI 94.0 % → 57.9 %, stack margin 15684 → 45860. This answers the note on the 1594966a
  set. Flash +128 bytes (87.7 %).

## Test logs

fw-m4's rgate-test logs for dba7bdaf and 24da722c: each "test result: ok" x285, FAILED x0,
FULL-LINE-OK, "rgate: ended DONE code 0", and the right ==COMMIT==.

## Verdict

CLEARED, no findings. Cleared spec head f4b990b6, cleared fw head 24da722c.

- O1: the next image set's log should show check-dtcm's "p2::DUC in DTCM" line for every
  application ELF (the 12 images).
