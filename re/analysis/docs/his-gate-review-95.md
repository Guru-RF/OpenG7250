# HIS gate review 95: image 444bdd92-emu-keys, spec/draft f510a8d3..86825544, tb/v1.1 8ba0d7a9..c94c1bc4, emu/bench 62499f69..dcdf0d8b

Date: 2026-12-14. Reviewer: openg7250-gate (RE side). Cleared HIS base: his/next 40d38eb1.

## Ranges

Every range starts at its cleared head, so there is no gap: spec f510a8d3 and tb 8ba0d7a9 from
review 94, emu/bench 62499f69 from review 87. Each start is an ancestor of its end. Merges: none.
On origin:

| Branch | Head | Commits |
|---|---|---|
| spec/draft | 86825544 | 1 |
| tb/v1.1 | c94c1bc4 | 1 |
| emu/bench | dcdf0d8b | 2 (259ea2d5, dcdf0d8b) |

## The image 444bdd92-emu-keys

- Build log: g7250-fw-m3 .work/logs/rgate-lit-img444bdd92.log.
- Image folder: /Users/Shared/work/og7250/g7250-fw/.work/images/444bdd92-emu-keys.
- BUILD.txt: emu_keys_build true, build_prf3 mode1, revision 444bdd92e5, repro yes.
- `shasum -a 256 -c EMU-SHA256SUMS` passes all 8 entries, and every hash appears in the log.
- The log has 17 "no test text" lines, one "out/ holds exactly what SHA256SUMS lists", and ends
  with "rgate: ended DONE code 0".
- Result: OK. The revision is the m3 head cleared in review 94.

## spec 86825544 (5 files, +129 -5)

- Decision 0140 is accepted. It applies 0139's shape to three more periods:
  - fast registers: mean ± 2 % over 100 gaps, cap 15 ms, the first within 15 ms of the key;
  - the snapshot: mean ± 2 % over 10 gaps, cap 1.005 s;
  - wideband frames: measured at sequence 0, mean ± 2 % over 20 gaps, cap 55 ms, packets in order.
  A drop under B11.7 counts as a loss, not a schedule fault. The text lands in B9.4, B6.10,
  T-B9-05 and T-B6-21, and the changelog, checklist and traceability row follow.
- The hardware it rests on is already cleared: the CH394 SPI and "about 17 MHz, P-NET-1"
  (HIS 40, MEDIUM), and the 0.7 ms transfer (0054). The 4 ms per frame is scaled from those
  figures. "ADC0 wideband" is the product's stream name.
- 0140 says "about 17 MHz, P-NET-1", which is the wording review 94 N1 asked for. 0139 itself is
  not touched in this range, so that N1 stays open for the next 0139 touch.

## tb c94c1bc4 (10 files, +372 -65)

- tb imports spec f510a8d3. These are 0139 and the B9.4 and T-B9-01 text cleared in review 94,
  copied byte for byte. The catalogue is rebuilt.
- t_b9.py now judges T-B9-01 by 0139:
  - judge_periodic and judge_rates apply 0139 (1) and (2) over consecutive gaps.
  - KeyMark takes the key from rf.log: the first RF enable at or after the key event.
  - The stamp and host-clock slack are the bench's own.
- The rf.log event kinds "key" and "rf" and Host.radio_clock were already used by tb at 8ba0d7a9
  (t_b10_more.py, core.py), so they are cleared bench-interface names. net.log and hw.observe are
  cleared too.
- No pin, chip register, ADC channel, stock behaviour or calibration value appears.

## emu/bench 259ea2d5, dcdf0d8b (re/emu only, 10 files, +151 -23), for the record

- The flash model now treats a program over a word that is not virgin as keeping old AND new,
  with a double ECC error.
  - Basis: ST RM0468 Rev 3, 4.3.9 and 4.7.7, and AN5342. This is a chip fact from the
    manufacturer's documents.
  - Which of the two ECC errors a real word reports is tagged HYPOTHESIS, and the model takes the
    stricter one. The tag is justified.
- Every end of programming is now named by the controller's write-buffer address, read from
  Renode's controller by reflection. same_data, unidentified and overwrite entries are emulator
  behaviour, so they stay in re/emu.
- The addresses in the self-checks (0x080E0080, 0x080E00C0) lie in the product's own store map
  (0104, sectors 6–7).
- Nothing touches his/ or product/. No HIS statement is needed.
- New fixture fields (same_data, unidentified, overwrite in flash.log and a power.cut's
  fired_entry): tb does not read them yet. The first tb use goes through a gate review, like the
  adc_conv watch item from review 87.

## Checks

- Token scan (r67/scan.py):
  - spec: CH394, SPI, 17 MHz and ADC0 wideband, all covered above.
  - tb: only the imported 0139 text, cleared in review 94.
  - emu: the flash addresses in the store map.
- No EEPROM calibration, crystal value, stock sequence or stock register value appears anywhere in
  the three ranges.

## Verdict

CLEARED, no new findings. Review 94 N1 stays open for the next 0139 touch. The 444bdd92 emu-keys
image is OK.

Cleared heads are now:

| Branch | Cleared head |
|---|---|
| fw/v2-m1 | 1aa884f7 |
| fw/v2-m3 | 444bdd92 |
| fw/v2-m4 | c14d58d3 |
| spec/draft | 86825544 |
| tb/v1.1 | c94c1bc4 |
| emu/bench | dcdf0d8b |
