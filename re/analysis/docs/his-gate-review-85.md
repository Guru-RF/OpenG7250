# HIS gate review 85: fw/v2-m1 f5c1b683..1aa884f7

Date: 2026-12-13. Reviewer: openg7250-gate (RE side). Cleared HIS base: his/next 40d38eb1.

## Range

The range starts at the last cleared m1 head (f5c1b683, review 84), so there is no gap. It is one
commit, 1aa884f7, with no merge. On origin, fw/v2-m1 = 1aa884f7. It answers fw-m2's T1 and T2 on
f5c1b683.

1aa884f7 changes 4 files (+55):

- net.rs: the 2 ms wait while DHCP has socket 7 also takes the keyed status due time (status_due_us)
  when that is sooner.
- forbidden.rs: a source test pins the keyed wake. The sleep's timer is the tick's due time, or the
  status clock's next due time in µs if sooner, taken after every other deadline. The DHCP wait does
  the same, and the net task's sleeps hold no other timer.
- build.sh: each image folder checks its own `build_prf3` line with grep -qx: eout mode1; dout, mout
  and out none.
- calset.rs: the build_prf3_line host test also holds those four checks.

## Checks

- Token scan (r67/scan.py): no hits.
- "Socket 7" for DHCP is the product's own socket allocation, already in cleared m1 net.rs (module
  doc, A1.11). It is not a chip fact.
- The build_prf3 lines repeat the emu-keys simulated P-RF-3 cleared in reviews 82 and 83. "Board"
  names the Annex P class of the parameter.
- No pin, chip register, stock-firmware behaviour, EEPROM calibration or crystal value.

## Verdict

CLEARED, no findings. The cleared m1 head is now 1aa884f7. The 1aa884f7 emu-keys image, built from
this tree, is not reviewed here. It gets the same check as review 84 when its build log is
reported.
