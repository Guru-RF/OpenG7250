# HIS gate review 161: fw/v2-m4 482c09c9..2e580c78, tb/v1.1 993ec3f0..5cbeb8ce, spec/draft 8c97c592..a98479a8

Date: 2026-12-16. Reviewer: openg7250-gate (RE side). Cleared HIS base: his/next 40d38eb1.

The image set at 2e580c78 is reviewed in the addendum at the end.

## Ranges and gaps

| Range | Start cleared in | Commits | On origin |
|---|---|---|---|
| fw/v2-m4 482c09c9..2e580c78 | review 160 | 3 new + 2 spec merges | 2e580c78 |
| tb/v1.1 993ec3f0..5cbeb8ce | review 160 | 2 | 5cbeb8ce |
| spec/draft 8c97c592..a98479a8 | review 160 | 2 | a98479a8 |

In every range the start is an ancestor of the end, and all commits are by on8st.

fw/v2-m4 holds:

- 4358a9a0 and 8c97c592, cleared in reviews 159 and 160;
- 16a19412, in this review's spec range;
- the merges b4c5cef7 and 568ac5c3;
- the new commits f680007c, cac1e058 and 2e580c78.

`git log 482c09c9..2e580c78 ^8c97c592 ^993ec3f0` gives exactly those three commits, 16a19412 and
568ac5c3. Both merges are clean: `git show --remerge-diff` is empty.

Spec imports:

- fw: `git diff 16a19412 2e580c78 -- product/spec` is empty.
- tb: `git diff 8c97c592 5cbeb8ce -- product/spec` is empty.

## spec 16a19412: decision 0144, accepted (a)

- B6.1 holds: no FPGA configuration frame outside the A3.6 safe state.
- While armed or keyed, a new DDC0 rate or frequency takes effect at the next safe state. Only the
  newest set-up is held.
- STREAM_STATUS reason 16, "set-up waits for the safe state", applies to DDC0 only. It comes after
  15 in the order. No DDC0 packet goes out, and the wait is a planned pause of B11.7.
- T-B10-55 sets rates only while disarmed. There is a new row, T-B6-29.

Checks:

- 0144 keeps 0042's safety rule whole. It cites HIS 80 and HIS 85 only for what they already
  clear: the frame's status byte may hold a transmit enable.
- Alternative (c), writing the frame while armed with the TX bits off, is rightly left as a gate
  question. It is not decided, and no bit meaning is stated.
- Safety under 0023 and 0025: strengthened, not touched.

## spec a98479a8: release notes r1.0 draft, 0139 to 0144

Host notes only.

- The P-NET-1 line ("about 17 MHz seen; about 50 MHz needed") repeats the cleared spec text of
  review 112 and HIS 40's MEDIUM tag.
- No new hardware fact appears.

## fw f680007c, cac1e058, 2e580c78

- **f680007c (0143):**
  - ddc::DucStream implements 0143: start at the owner's first feeding DUC packet, end 25 ms
    after the last (DUC_STREAM_END_MS), and an immediate end by item 3 or an owner change.
  - A held datagram counts as an arrival. It is found with the existing ch394 driver call
    rx_pending, a received-size check, which the spec cites to [CH394].
  - The provisional 100 ms (DUC_STREAM_HOLD_MS) is gone. That closes review 160's observation.
- **cac1e058:** while passes are busy, the loop's tail runs once every 10 ms (mgmt::BUSY_TAIL_MS).
  The tail covers the GET_STATS copy, the load line, a management request on 7251, the chip's
  interrupt flags and the link check. The 10 ms is fw's own figure.
- **2e580c78 (0144):**
  - DDC0 reason 16 while a new set-up waits for the safe state (rf_safe: not armed and not
    keyed).
  - Only the newest set-up is written, at the safe state.
  - Host tests in ddc0_path.rs.
- Checks:
  - Every figure is fw's own or the spec's. No pin, register address or stock sequence appears.
  - The scan's "register read of 1029" is the CH394 socket received-size read, which the driver
    already does.
  - Safety: the frame is still written only in the safe state, so 0042 and B6.1 hold.
- Full lines, each in repo g7250-fw-m4, file .work/logs/rgate-test-<id>.log:

  | Commit | test result: ok | FAILED | FULL-LINE-OK | rgate: ended DONE code 0 | ==COMMIT== and rgate-job id |
  |---|---|---|---|---|---|
  | f680007c | 285 | 0 | yes | yes | match |
  | cac1e058 | 285 | 0 | yes | yes | match |
  | 2e580c78 | 285 | 0 | yes | yes | match |

  The merges b4c5cef7 and 568ac5c3 have no log of their own. They change product/spec only.

## tb 2e03d296, 5cbeb8ce

- 2e03d296 imports spec 8c97c592 (identical) and rebuilds the catalogue.
- 5cbeb8ce adds T-B5-26:
  - The owner streams DUC I&Q at 192 ksps, unkeyed, with High Priority packets 10 ms apart, then
    stops.
  - From 30 ms after the last DUC packet, a pair back to back and 20 packets 1 ms apart, judged
    by hp_rx.
  - The disarm case is given as a part.
- Checks:
  - Fixtures: net.inject and time.wait, with the fields of the cleared FIXTURES at emu/bench
    eaf2e287, as in review 160.
  - The scan's hits 0x0201 and 0x0202 are management register ids TX_ARM and TX_ARM_STATE, which
    tb already uses in p2.py. They are product-protocol ids, not hardware addresses.

## Token scan

- No commit message hits in any range.
- Diff hits, all explained above:
  - fw: the 1029 received-size read; HIS 80 and HIS 85 cited.
  - tb: the management register ids.
  - spec: HIS 80 and HIS 85 cited; "register" in P2 and management terms; P-NET-1's cleared
    figures.

## Verdict

CLEARED per range, no findings:

- fw/v2-m4 2e580c78
- tb/v1.1 5cbeb8ce
- spec/draft a98479a8

Review 160's observation (DUC_STREAM_HOLD_MS) is closed by f680007c.

## Addendum (2026-12-16): image set 2e580c78

There were four folders: 2e580c78-repro, -emu-keys, -emu-ddc0 and -emu-keys-ddc0. Each had a
BUILD.txt beside it. They came from one build.sh --repro of commit 2e580c78b1542cd8 with the three
emulator-only images. The build log is repo g7250-fw-m4, file .work/logs/build-2e580c78-set.log,
with rgate-image-2e580c78-set.raw.

| Image | Sums file | shasum -a 256 -c | BUILD.txt |
|---|---|---|---|
| 2e580c78-repro | SHA256SUMS | 24 of 24 OK | revision 2e580c78b1, repro yes, build_prf3 none |
| 2e580c78-emu-keys | EMU-SHA256SUMS | 8 of 8 OK | emu_keys_build true, build_prf3 mode1, repro yes |
| 2e580c78-emu-ddc0 | EMU-SHA256SUMS | 8 of 8 OK | emu_ddc0_build true, build_prf3 none, repro yes |
| 2e580c78-emu-keys-ddc0 | EMU-SHA256SUMS | 8 of 8 OK | emu_keys_build and emu_ddc0_build true, ddc0_keyed_max 48, build_prf3 mode1, repro yes |

- All 23 sums in openg7250's request are in the folders' sums files, and every sums-file hash is
  in the build log or the .raw.
- Of the emulator images, only g7250-boot.elf (c25c28e9) is shared with the release sums, as
  allowed.
- The log shows:
  - "no test text" ×18;
  - "out/ holds exactly what SHA256SUMS lists" ×1;
  - "is refused as a product image" ×6;
  - "marked a test image and refused for a first install" ×3, the emu-keys-ddc0 image's line
    among them;
  - the full commit id.
- The .raw shows "rgate: ended DONE code 0".

Observation, not a finding: the 2e580c78 folders are in fw-m4's own .work/images, not yet in the
shared images folder that earlier sets used. The content checks do not depend on the place.

**Images CLEARED for the count**, no findings: 2e580c78-repro, -emu-keys, -emu-ddc0 and
-emu-keys-ddc0. Review 161 is complete. Open: nothing.
