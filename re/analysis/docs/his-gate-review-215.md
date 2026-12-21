# HIS gate review 215: tb/v1.1 07296b30..6c2c99be

Requested by openg7250 on 2026-12-21. Two commits, 65ddda01 and 6c2c99be, pushed.

## Range checks
- 07296b30 is an ancestor of 6c2c99be. The range has two commits and no merges.
  origin/tb/v1.1 is 6c2c99be.
- Five files changed, 260 lines in and 15 out: testbench/testbench/t_a3_81.py,
  t_b10_more.py and t_cw.py; testbench/unit/test_a3_81.py and test_b10_33_ends.py.
- Nothing under product/spec, so no spec import to check.
- Saved for the record: .work/clean-room/r215/tb.diff and msgs.txt.

## The change
I read every changed line.
- **65ddda01 (T-B10-33).** Log takes a guard (t_reset_rf.rf_off_guard_us, the spec's
  t_rf_off) off each key.log key 0 that it uses as an element end. It does so only in the
  key.log branch; cw.log's end marks are used as stored. The 1 s cap is judged on that end,
  and the check name says which source it used. end_note records both sources. The iambic
  clear case runs primed. Every CW High Priority packet now carries CW_DRIVE = 255 in byte
  345, in t_cw and hold_b5 alike. 13 units.
- **6c2c99be (T-A3-81, T-A3-73).** An rf list left empty while key.log's key went on is
  read as no list. has_rf is set false, the RF-off timings become a part, and the test notes
  this once. An empty list with no key-on still counts as the list. 3 units.

Every term is a bench-interface term: key.log, cw.log, rf.log, High Priority byte 345,
t_rf_off, TX_STATE and the unkey reason. The context lines that name chain A bit 7, T/R and
bias are unchanged; review 214 covered them.

## The four checks
- **Traceability:** no new hardware statement. The drive rule (the drive in force is the
  minimum of byte 345 and the caps, so 0 keys with no RF) is the project's own firmware
  behaviour, from fw-m4. The guard is the spec's t_rf_off.
- **Tags:** none claimed.
- **Indirect leaks:** none. No stock item, value or sequence enters.
- **Safety under 0023 and 0025:** the CW rows now key with RF on the emulator, at a drive
  capped by P-PWR-1, L and REDUCE in the firmware. The fallback makes no check more
  lenient: an empty list after a key-on turns the RF-off timings into a part and adds a
  note. openg7250 reports clean exports 1627 and 1630 OK, and a model run of 40 CW rows
  with no fail and no error.

## Scans
- **Token scan of the diff:** no hits.
- **Commit-message scan:** no hits.

## Verdict
CLEARED, no findings. The cleared tb head is now 6c2c99be.
