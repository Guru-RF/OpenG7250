# HIS gate review 418: tb/v1.1 c482be03..015cb818

Verdict: **CLEARED**, no findings. The 0x01 transmit bit is a cleared HIS fact, tagged PROBABLE. One note (N1).
Cleared tb/v1.1 head: 015cb818.

## Range
- c482be03 is an ancestor of origin/tb/v1.1 015cb818. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Files changed (+137 -7):
  - testbench/trace.py, t_a3_81.py and t_emu_a3.py;
  - unit/test_rf_off_ref.py (new, 5 tests);
  - unit/test_a3_81_worst.py.
- Saved in .work/clean-room/r418/.
- **Units:** I ran the full discover on a detached checkout of 015cb818, since removed: 1983 tests OK, as tb reports.

## Scans
- Diff token scan: DAC and "HIS 80", tb's terms and a cleared reference.
- stock, V1.0.1, V2.0.1, factory: 0.
- Removed asserts: one, extended. The worst-trial detail now also shows the drive DAC 0.

## The HIS check, as asked
HIS 80 (his/next, 80-rf-fpga.md) says of the 0x01 configuration frame:
- "the meaning of the flag bits in byte 0 is unknown apart from bits 2 and 0 (most likely TX and RX enable, **PROBABLE**)";
- "The configuration frame carries transmit status bits: that they are the FPGA's transmit enable is PROBABLE, and that they sit in the status byte (byte 0) is PROBABLE".

The spec already uses it that way, for example "A captured frame with byte 0 bit 2 set is not used for …". So "byte 0 bit 2, the transmit bit" is a cleared HIS fact at PROBABLE. tb's constant says "most likely the FPGA's TX enable (HIS 80; 0146)". That is the right strength.

## Content
- **The reference (j4).**
  - trace.fpga_tx_off finds hw.trace fpga_frame 0x01 events whose byte 0 has the transmit bit clear.
  - trace.rf_off_ref takes the first such event within 20 ms after the drive's 0, or else the drive's 0 itself.
  - T-A3-81 (b) re-references each trial's RF off this way, keeping and showing the drive's 0. The RF-off and SEND checks name the reference used: "from the drive DAC 0, a lower bound of RF off; the FPGA RF-off write is not traced in this build", or the FPGA write.
  - band_change_order_lines counts `t_rf_off` from the same reference.
  - That is A3.9a item 1c's "the FPGA write that turns RF off", as I answered on j4. Where it is not traced, the drive's 0 serves as a lower bound.
- **The direction of the error is safe.** A later reference makes "SEND at least `t_rf_off` after RF off" stricter, and the RF-off reaction times longer. If the bit's PROBABLE reading were wrong, the check would err toward failing, never toward a false pass.
- **Clean-room.** Judging code using a cleared HIS fact at its stated strength. No stock behaviour.

## Note
- **N1. Take the first TX-off frame after a TX-on frame, not any frame with the bit clear.**
  - fpga_tx_off accepts any 0x01 frame with bit 2 clear. A build that writes 0x01 for other reasons, a receive retune for example, without ever having set bit 2 would hand rf_off_ref an unrelated frame within 20 ms. That moves the reference later.
  - It is a false fail at worst. But asking for a transition (the previous 0x01 frame had bit 2 set) would make it the real RF-off write.
  - Also, naming "HIS 80, PROBABLE" in the check's detail when the FPGA reference is used would keep the strength visible in result.json.
