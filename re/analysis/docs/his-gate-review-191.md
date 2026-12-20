# HIS gate review 191: tb/v1.1 0595776c..652a46af (0146 (a) and byte 18 in the model and bench)

Requested by openg7250, 2026-12-20. Range on origin, fetched. Cleared HIS base: his/next 4333c01a.

## Range

- 0595776c is an ancestor of 652a46af; three commits (8c15fd01, 544d443e, 652a46af), no merges.
  Author and committer on8st on each.
- The three spec imports are exact: `git diff <spec> <commit> -- product/spec` is empty for
  e9c8deb2 at 8c15fd01, 9b27f505 at 544d443e and d62e87bf at 652a46af. Those spec texts were
  cleared in reviews 188 and 189.

## Scans

- Token scan: hits are the HIS 80 citations (cleared text at 4333c01a and 72c99f8b), the
  existing FPGA bus pin names in trace.py (FPGA_D, FPGA_CMD, FPGA_STB, already in tb at
  0595776c, cleared HIS pin map), command byte 0x01 and bench constants (SENSOR_VALID 0x0307,
  DDC_RATES 0x10, masks 0x3F and 0x0F). No stock value.
- Commit-message scan: three "HIS 80" citations only. The messages name no withheld stock item
  (byte 23's stock value, TX flags, mode, layout or timing).

## Content

- refmodel prx2.rs: `decode` refuses an entry whose byte 0 has bit 2 set (0146 (a)); bit 0 and
  the other bits as captured. `rate_index()` = byte 18 bits 7:6; `decode_offered` matches the
  entries to ddc_rates, one per offered rate, duplicate or missing does not decode (d62e87bf).
  The rate bit order (0 to 3 as 384 to 48 ksps) is HIS 80's.
- The entry's byte 23 is kept "as captured", with no value given. The simulated P-RX-2 puts
  the rate number 0 to 3 in it, the same number as in byte 18, for the emulator until emu's
  model switch (0134's correction, step 3). It is a simulated value, not stock's.
- radio.rs `write_frame`: the frame is taken from the entry whose byte 18 names the rate. Bit 2
  is checked again at the write. If it is set (only through the model fixture frame.fault), the
  frame is not written and the radio faults with INTERNAL_ERROR. This matches fw 3df66481
  (review 189). `frame_stale` after SET or CLEAR_CALIBRATION makes the next set-up write the
  frame from the new set. Model behaviour only.
- testbench: trace.frames_01 reads byte 0 of each 0x01 frame on the bench trace, with the same
  strobe reading check_fpga already used. t_proposed T-A1-112 adds the duplicate and missing
  cases and log_mark. Units cover the entries, the rate cases and the trace reading.
- Safety under 0023 and 0025: in the model and on the bench, no frame with bit 2 set is written
  outside a key sequence. HIS 80's MUST is enforced and tested.

## Run

openg7250 reports the full unlocked list on 652a46af: 311 pass, 119 skip, 1 blocked, 0 fail.
I took this as reported; tb run logs are not part of the gate's evidence (as in reviews 176
to 185).

## Verdict

CLEARED, no findings. Cleared tb head 652a46af.
