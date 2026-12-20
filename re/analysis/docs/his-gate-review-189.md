# HIS gate review 189 (byte 18 plan, step 1)

- Ranges:
  - fw/v2-m4 2d21739d..3df66481: 7139121f and 3df66481, plus the spec merges c7ea1c45 and c7f858a0;
  - spec/draft e9c8deb2..d62e87bf: 9b27f505, 1cfa6928 and d62e87bf.
- Each base is an ancestor of its head.
- Cleared HIS base: his/next 4333c01a.
- Verdict: **CLEARED, no findings.** One observation, O1.
- Cleared heads: fw/v2-m4 3df66481 and spec/draft d62e87bf.

## Range checks

- fw's merges c7ea1c45 (spec e9c8deb2) and c7f858a0 (spec 1cfa6928) are spec merges.
- `git diff 1cfa6928 3df66481 -- product/spec` is empty, so fw's spec is identical to 1cfa6928.
- d62e87bf, spec's later Table P-1 matching text, is not in fw yet. fw's code already matches the entries by byte 18, as d62e87bf states.
- Logs in fw-m4's .work/logs:
  - rgate-test-7139121f.log has 285 ok, 0 FAILED, FULL-LINE-OK, DONE code 0 and its ==COMMIT==.
  - rgate-test-a771c807.log has the same. a771c807 has tree ae2e0351, the same as 3df66481's, checked in fw-m4's repo.

## Every 0x01 builder and fixture (the check promised)

I grepped 3df66481 for byte 23, `[23]`, `byte23`, `[18]`, `bytes_9_18`, `EMULATOR_PRX2` and the rate-index shifts, in product/firmware/crates and board/app/src.

### The one builder

- `rx_frame::config_frame`, crate-private, is reached only through `ConfigFrame`. rx.rs calls `ConfigFrame` "the 0x01 frame's one builder", and fw-m2's I2 guards it.
- It writes bytes 9–18 as captured, so byte 18 bits 7:6 carry the entry's rate index.
- It writes byte 23 as captured, as data of unknown meaning.
- `debug_assert` checks that the entry's byte 18 names the rate asked for.

### Decode

- `RxCal::decode` takes each entry's rate from byte 18 bits 7:6 (`RateFrame::rate_index`, `bytes_9_18[9] >> 6`).
- It refuses two entries that name one rate, and an entry with byte 0 bit 2 set (0146 (a)).

### The one write

- rx.rs `write_config` checks `rx_frame::frame_writable` (byte 0 bit 2 clear) before the 0x01 command.
- A frame with bit 2 is not written, and the firmware raises INTERNAL_ERROR `frame-tx-bit` (0146, B6.1, A3.5).
- The key step's frame goes through the same `write_config`.

### EMULATOR_PRX2

- It carries the index in byte 18 bits 7:6 and, for now, also in byte 23. That is for emu's model, which still reads byte 23 (rx_frame.rs H3 note), until step 3 of the plan.
- The emu-ddc0 start line in net.rs says the same.
- This is the emulator-only build of 0134, so no radio frame carries it.

### Fixtures

All of them now put the index in byte 18:

- calset.rs (the 0060 correction comment);
- ddc0_path.rs and key_frame_discard.rs (`b[9] = idx << 6`, `byte23: idx`);
- ctl_encodings.rs;
- the rx_frame units, which include "two entries naming one rate are refused, whatever byte 23" and "byte 23 as captured" (0xFF and 2).

### No byte-23 rate left

The remaining "byte 23" and `[23]` hits are other fields:

- Discovery byte 23 (B3.5, the beta flag);
- General packet byte 23 (wideband enable);
- the STREAM_STATUS comment.

None is a 0x01 frame.

## 7139121f: 0146 (a)

- Decode refuses byte 0 bit 2, and SET_CALIBRATION gets 48. A stored set with it is not held at start, so DDC0 reason 2.
- 2d21739d's silent clear is gone: `config_frame` takes byte 0 as stored again, and `frame_writable` is the guard at the write.
- Tests cover all 256 byte-0 values.
- This meets HIS 80's MUST, and this is review 188's O1 done.

## spec e9c8deb2..d62e87bf

- **9b27f505.** 0060 and 0134 are corrected after HIS 80 4333c01a:
  - the rate index is byte 18 bits 7:6 (PROBABLE), and the byte 23 line is withdrawn;
  - P-RX-2's entry carries byte 23 as data;
  - T-A1-112 and the measurement protocol are adjusted.
- **1cfa6928.** The checklist and release notes.
- **d62e87bf.** Table P-1: entries are matched to the offered rates by byte 18 bits 7:6, with exactly one entry per offered rate.
- The spec cites "[HIS] HIS 80" at his/next 4333c01a in the HIS's own words and tags. This is review 188's O2 done.

## O1 (observation, for later)

- `frame_writable` refuses **any** frame with byte 0 bit 2, the key frame included.
- That is right today. `keyseq::FACTS.fpga_tx_enable` is None, because the HIS gives no TX-enable bits for keying, so no key frame sets bit 2.
- HIS 80's MUST allows bit 2 inside a key sequence that passed all A3 conditions. If a later HIS and FACTS change ever makes bit 2 the key's TX enable, `frame_writable` must admit exactly that key frame and nothing else.
- Until then, the guard fails toward safety: it faults, it never keys.

## Scans

- fw diff (outside product/spec): 16 lines, with HIS 80 in comments and two synthetic NCO words.
- spec diff: 18 lines, with HIS 80, HIS-02 and MHz in the cited HIS text.
- Commit messages: HIS 80.
- No stock value, no crystal or clock, and no local path.

## Safety (0023, 0025)

- The likely TX enable is refused at decode and checked again at the one write, with a fault.
- The rate index now sits where the HIS says it most likely is, so a future radio frame will not select 384 kS/s by mistake.
- Nothing weakens a rule.
