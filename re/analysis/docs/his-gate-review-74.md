# HIS gate review 74: fw/v2-m4 8fb3ed7e..7d28b1cc, fw/v2-m1 8fd028c8..656039e4, spec/draft 282ebbfa..e2eef642

- Date: 2026-12-13. Reviewer: openg7250-gate. Asked by openg7250.
- Base: his/next 40d38eb1.
- Ranges asked:
  - fw/v2-m4 8fb3ed7e..7d28b1cc;
  - fw/v2-m1 8fd028c8..656039e4;
  - spec/draft 282ebbfa..e2eef642.
- Each starts at its cleared head (reviews 73, 71 and 73), so there are no gaps. The diffs
  are in `.work/clean-room/r74/`.

## fw/v2-m4

- **a9384502 (fw-m2's B1 and N1).** The SEND_END_MS bound, already used for socket 7's DHCP,
  now covers every socket's SEND (`SendWatch`, once a pass). A SEND still under way past it
  resets the chip.
  - This is HIS 40 F2-Q6's MUST, which applies per SEND. The comment cites it as his/next
    `8de5214c`, an ancestor of 40d38eb1, as the cleared net.rs code already does.
  - Any error after a good SEND command write, including a failed read of Sn_CR, now counts
    the SEND as under way, because the chip may have taken it.
  - The rest is product logic.
- **7d28b1cc (fw-m2's R1 and N2; gate 73 N1).**
  - Bring-up §7 now gives an ARPing SEND as "about 1.8 to 2.0 s ... (HIS 40 F2-Q6: ... RCN
    as the ARP repeat count HIGH, whether 8 or 9 open)". This matches HIS 40, so gate 73 N1
    is fixed.
  - SEND_END_MS = 2.5 s, the product's bound, is set over that.
  - A flood to every port (1027, 1024, 7251) is added as a measurement, with what it decides.
    The ports are the spec's own.

## fw/v2-m1

- **656039e4.** spec 282ebbfa: the plausibility row judges every sensor that P-SEN-2 lists,
  of any kind and index, and no other. A listed sensor that this firmware does not read
  counts as missing after its detection time.
  - "The five this firmware reads (ADC1, index 0)" is the cleared sensor path; nothing new.
  - The test values (500 µs, 2 ms, 0..4095) are test inputs.

## spec/draft

- **e2eef642.** The P-SEN-2 remark: each kind and index it lists must be a sensor the
  hardware has (HIS-11, as GET_SENSORS_RAW reports). This is checked when the board value is
  fixed, and a sensor the board cannot read faults as missing. These are rules only, with no
  value, and they keep the board facts in HIS-11.

## Verdict

**CLEARED.** There are no findings, and gate 73 N1 is fixed. Nothing goes beyond his/next
40d38eb1 or comes from stock firmware.
