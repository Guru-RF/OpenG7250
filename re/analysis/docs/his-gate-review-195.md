# HIS gate review 195: emu/bench ce32e88e..e4c933ee (byte 18 plan step 3: the FPGA model reads the rate from byte 18)

Requested by openg7250, 2026-12-20. Range on origin, fetched. Cleared HIS base: his/next 4333c01a.
The second part records my answer to emu's his-next proposal on the same run.

## Range

- ce32e88e is an ancestor of e4c933ee; one commit, no merges. Author and committer on8st.
- Six files, all under re/emu (RE side): the model G7250Gpioe.cs, the docs FIXTURES.md and
  FPGA-model-notes.md, the bench images fpga_test.c and net_test.c, and the baseline check
  rx_fixtures_check.py. Nothing under his/ or product/.

## Scans

- Token scan: three hits, all citing HIS 80 for byte 18 bits 7:6 (PROBABLE, 4333c01a).
- Commit-message scan: "HIS 80" and "stock" ("the stock-image check ON8ST's rule asks for").
  The message gives no stock value: no byte 18 or byte 23 values, no mode.

## Content

- `RateIndex` = (byte 18 >> 6) & 3, as HIS 80 at 4333c01a gives it. Byte 23 is no longer read.
  The fpga_frame trace's rate_index uses the same property. The docs (H3, FIXTURES) cite
  4333c01a and say what the model read before.
- The model still answers 8, 4, 2 or 1 samples per DRDY by rate index, and its DRDY rate does not
  follow the index. That is a model assumption, already listed (H3). HIS 90 F4-Q2 stays open.
- `RxBlockStats` and `RxBlockStatsClear`: a read-only counter of samples per 0x04 block, cleared
  at reset. It is observation only and changes nothing the image sees.
- The bench images write the index in byte 18. In fpga_test.c, byte 18 is 0xC0 | 18, that is
  index 3 over the existing "byte i = i" fill pattern. It is RE-side code, and the value comes
  from that pattern.
- rx_fixtures_check.py sends rate 2 in byte 18 and 3 in byte 23, and must read 2.
- Product side: nothing reaches it. The plan's fw side (3df66481, review 189) already writes
  byte 18.

## Evidence (emu's .private, split7)

- r18s, the whole smoke on e4c933ee: "M1 smoke: ALL PASS", rgate DONE code 0. A standalone
  rx_fixtures_check after the smoke failed once in its rx.late arm read, which took a "Machine
  paused" log line as its answer. r18k reran it 10 times on each commit, and all 20 runs had 0
  fails. I take that one failure as a harness flake, not a problem with this change.
- r18k, ON8ST's stock check: the stock V1.0.1 Main on ce32e88e and on e4c933ee, stepping its rate
  setting 0, 1, 2, 3, 0. I read r18k.out myself:
  - the old model's RateIndex was 3 at every step;
  - the new model's RateIndex is 0, 1, 2, 3, 0;
  - the most samples per 0x04 block on the new model are 8, 4, 2, 1, 8;
  - the frame mix is the same on both models, and rgate DONE code 0.

  The stock image's byte values are in that file, and they stay RE-side. This doc does not repeat
  them.

## Verdict

CLEARED, no findings. Cleared emu head e4c933ee. Byte 18 plan step 3 is done. Step 4 (the image
set at fw 1594966a) follows as the addendum.

## emu's his-next proposal (second basis for the byte 18 line)

emu proposed adding to HIS 80's row 0x01 bracket that byte 18 bits 7:6 "also [rest] on the
factory V1.0.1 image's own 0x01 writes in the emulator, which follow its sample-rate setting 0 to
3 while byte 23 stays the same". The options were (a) that text, (b) a shorter form, or (c) no
HIS change.

Answer: **(c)**, no HIS change. The run stays RE-side evidence. Reasons:

1. It is the same kind of basis. A stock image's writes, whether read in the disassembly or seen
   on the emulator, show what stock drives, not what the FPGA does with it. Under the review 12
   rule that is at most PROBABLE "rests on disassembly", and the line already says so. A second
   stock route adds no hardware fact to the HIS.
2. Indirect leak. "while byte 23 stays the same" tells the product side that stock holds byte 23
   constant across rates. Byte 23's stock value and use are RE-side items (part 3 note,
   08247da1). Even a shorter form ("and the image's writes in the emulator") would describe
   stock behaviour in the HIS without raising the tag.
3. The route that would raise the tag is the one HIS 90 F4-Q2 already names: the DRDY rate at each
   rate index on the radio (T-B6-28). The emulator run gives no evidence on it, as emu says.

The run is well documented on the RE side (r18k.out, tools/r18k_rates.py) and in this review.

## Addendum: image set 1594966a (byte 18 plan step 4)

Requested by openg7250, 2026-12-20. Commit 1594966a, cleared in review 194, on fw/v2-m4. Its
images write the rate index in byte 18 (since 3df66481, review 189) and pair with emu's model at
e4c933ee above. One build.sh --repro run with the three emulator-only images, built on rgate.

- Sums: in both the shared images folder and fw-m4's, repro SHA256SUMS 26 of 26 OK, and
  emu-keys, emu-ddc0 and emu-keys-ddc0 EMU-SHA256SUMS 8 of 8 OK each. The sums files are
  identical in both copies.
- The 17 hashes openg7250 gave are all in the sums files, in build-1594966a-set.log and in
  rgate-image-1594966a-set.raw.
- Logs (the .raw and the build log):
  - "no test text" x18;
  - "out/ holds exactly what SHA256SUMS lists" x1;
  - "is refused as a product image" x6;
  - "marked a test image and refused for a first install" x3;
  - 24 warning lines with 24 max_value lines, the known 12 warnings;
  - check-ramfunc 24 lines, all "no branch out of RAM";
  - the .raw: "rgate: ended DONE code 0" and ==COMMIT== 1594966a868a7024c100329389b8ab53bf73ee7b.
- BUILD.txt (in each folder): revision 1594966a86 in all four.
  - repro: build_prf3 none.
  - emu-keys: emu_keys_build true, build_prf3 mode1.
  - emu-ddc0: emu_ddc0_build true, build_prf3 none.
  - emu-keys-ddc0: both emu markers, ddc0_keyed_max 48, build_prf3 mode1.

  Each emulator folder says "never a release, never on a radio".
- Only g7250-boot.elf is shared between the sets.
- Flash slot A, from size.txt, the same as the request: 229700 (87.6 %), 237236 (90.5 %),
  238612 (91.0 %), 246100 (93.9 %).
- Note: axi RAM is at 94.0 to 94.1 % with WARN in all four. That is not a gate matter, but the
  RAM margin is getting small.

Verdict: CLEARED, no findings. The 1594966a set may be used with emu e4c933ee for emu's rerun and
the count. The count should carry the next-count items: review 193 O1 (UPDATE_VERIFY time against
697 ms) and review 194 O1 and O2 (T-A1-94's two reply-to-reset times against 100 ms, and the
console ring's fill at the flush).
