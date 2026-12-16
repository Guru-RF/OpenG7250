# HIS gate review 163: fw/v2-m4 afaac685..3e99a61f, spec/draft 62c1a7b4..7f13ee4f (code part)

Date: 2026-12-16. Reviewer: openg7250-gate (RE side). Cleared HIS base: his/next 40d38eb1.

The images of this head follow as an addendum, after emu's rerun.

## Ranges and gaps

| Range | Start cleared in | Commits | On origin |
|---|---|---|---|
| fw/v2-m4 afaac685..3e99a61f | review 162 | e0fb513e, merge f295303b, 3e99a61f | 3e99a61f |
| spec/draft a98479a8..7f13ee4f | review 161 | 9afcec98, 9d6d3b27, 62c1a7b4, e2ab23d2, 7f13ee4f | 7f13ee4f |

In both ranges the start is an ancestor of the end, and all commits are by on8st.

The last cleared spec head was a98479a8 (review 161). The commits up to 62c1a7b4 were read and
scanned for the gate note 8bab8bfd, but they had no review number. This review covers the whole
range a98479a8..7f13ee4f, so there is no gap.

Merge and spec import:

- The merge f295303b is clean: `git show --remerge-diff` is empty.
- fw's product/spec equals e2ab23d2, the spec head it merged: `git diff e2ab23d2 3e99a61f --
  product/spec` is empty.
- fw's product/spec differs from 7f13ee4f only by 7f13ee4f's own checklist line.

## fw e0fb513e: the 1027 read gap in two maxima

- GapMeter keeps max_us for stretches with no DUC stream, against the 2 ms bound
  (hp_gap_max_us).
- It keeps duc_max_us for stretches that end beside a DUC stream, against the 10 ms bound of
  0143.
- The new GET_STATS entry hp_gap_beside_us comes after Table M-6's counters. Network-interface
  GET_STATS allows this: "the firmware MAY add counters" after them.
- STATS_ROOM_FREE drops from 100 to 75. The load line's length limit is now under 1300 bytes.
- Checks:
  - Diagnostics only. The figures are the spec's own (0054, 0143) or emulator measurements of our
    image: F3 on 1c2f46b2, 2178 and 2450 µs beside a stream.
  - No hardware fact appears.

## fw 3e99a61f: docs, the TX lock audit repeated on fw/v2-m1 afaac685

- tx-lock-audit.md and SAFETY.md now describe the state after the key steps (70b03154) and the
  bias safe (11229ad9). In a release no path is open:
  - `BoardRf::key` stops at FactsPending, because the HIS's keyseq::FACTS is incomplete (send,
    rx_attenuator_tx, bias_settle_us and the FPGA transmit-enable bits are not known).
  - The 0x01 builder needs the FPGA permit, and a release has none.
- A new section 9 covers the emulator builds: their identity guard, the test-image refusal, and
  their own build targets.
- Checks:
  - The doc names PB14, PA4 and DAC1, SPI1 and SPI2. All are in HIS 85 and already in fw's docs at
    afaac685.
  - The key-step order it describes is spec A3.9a item 4 as written in 70b03154, which was cleared
    before.
  - "The FPGA transmit-enable bits are unknown" matches HIS 80 (PROBABLE) and the gate note
    8bab8bfd. No new hardware fact appears.
  - Safety under 0023 and 0025: the audit confirms the locks. Nothing is opened.

Full lines, repo g7250-fw-m4, files .work/logs/rgate-test-<id>.log:

| Commit | test result: ok | FAILED | FULL-LINE-OK | rgate: ended DONE code 0 | ==COMMIT== and rgate-job id |
|---|---|---|---|---|---|
| e0fb513e | 285 | 0 | yes | yes | match |
| 3e99a61f | 285 | 0 | yes | yes | match |

The merge f295303b has no log of its own. It changes product/spec only.

## spec 9afcec98..7f13ee4f: analysis only

- 9afcec98 and 9d6d3b27: PR checklist section 7, test files with 64-hex strings for the
  umbrella's leak-allow list.
- 62c1a7b4: the HIS question from 0144 (c), answered by the gate note 8bab8bfd.
- e2ab23d2: the checklist as a status list.
- 7f13ee4f: the TX lock audit marked done.
- Checks:
  - HIS facts appear only as cleared: HIS 80 PROBABLE and byte 0 open, HIS 85 "Keying", HIS 90.
  - "Waits on the radio" items name the HIS key-sequence facts and P-PWR-5 without values.
  - Normative spec text is unchanged.

## Token scan

- fw diff: the pins and buses above, the FPGA 0x01 builder, and bias and DAC. All are HIS 85 and
  HIS 80 terms already in fw's docs.
- fw message hits: DAC, SPI2, bias and HIS-02, the same terms.
- spec: HIS-02 and the question rows, citations only.

## Verdict

CLEARED per range, no findings:

- fw/v2-m4 3e99a61f
- spec/draft 7f13ee4f

Open: the images of 3e99a61f (addendum).
