# TX calibration: procedure

TX stays locked until the radio's calibration set holds every parameter that the freeze rule
of Annex P names, and the radio accepts them. Record `tx` bit 4 then reads 1, and `info` shows
"TX calibrated: yes" (A1.12 item 3). This page gives the order of work with g7250ctl, the stored
result, and the way back. The bench set-up and its safety rules are in [HIS] HIS 90, not here.
Every keyed step needs ON8ST's go.

## The stored result and the way back

- `SET_CALIBRATION` replaces the stored set as a whole (A1.12 item 1). Never write a set by
  hand with `calibration set` during this work. Use `calibration add`: it reads the set, keeps
  every other entry, and changes one.
- Every change saves the set in force first (`--backup FILE`; the file must not exist). The
  file holds the id, the date, the source and the entries, plus the command that restores the
  set by hand.
- The way back is `g7250ctl calibration restore ADDR --secret-file F --from FILE --backup
  FILE2`. It saves the set in force to FILE2, writes FILE's set, and checks the result by its
  id. A mismatch ends with exit 5: stop there.
- Keep the saved files with the unit's records. A return to stock loses the set (A1.12
  item 2). After the firmware is installed again, `calibration restore` brings it back.

## Order of work

0. Start: `g7250ctl info ADDR`, then `g7250ctl calibration status ADDR`, then
   `g7250ctl calibration save ADDR --out start.txt`.
1. Measure each parameter with its tool (table below). Fit and decide the values offline.
2. Confirm the value as Annex P asks for that parameter (for P-RX-2: T-B6-28 with
   `measure rx`).
3. Write it, for a **unit** value only: `g7250ctl calibration add ADDR --secret-file F --entry
   ID=HEX --source "..." --backup FILE`. The encoding of a value is fixed in Table P-1 when it
   is set (A1.12 item 5). A parameter whose encoding Table P-1 does not give yet cannot be
   written; that is a spec change first.
   - Under 0094 (b) (accepted), the **board** values are never written with `calibration add`.
     They go into Table P-1 by a spec change, and their data file says kind "board"
     (measurement-protocols.md 0.5). This covers P-PWR-2, P-SEN-2, P-SEN-4, P-PWR-3, P-PWR-4 and
     P-TIM. `sen2-file` prints P-SEN-2's Table P-1 bytes for that change. P-SEN-3 is unit or
     board, as `sen3-file --kind` says.
   - The encodings of Tables P-2 to P-4 are in force (0095, 0106; Table P-1). fw/v2 since
     d449c38 (the firmware on ctl/main) checks them when a set is written, and refuses a
     malformed value with 48. That covers P-RX-2, P-SEN-1 to P-SEN-6, P-PWR-1, P-PWR-3 to
     P-PWR-5, P-RF-2, P-RF-3, P-TIM-1 and P-TIM-2. Any other entry (P-ATU-1, for one) is stored
     as given, and `calibration add` says so. Check each data file with `measure check` before
     its entry is written either way.
4. Check: `g7250ctl calibration status ADDR` shows what is set and what is missing.
5. When every parameter is set: `g7250ctl info ADDR` shows "TX calibrated: yes" from the next
   session on (A1.12 item 3). The first arm and key after that are a radio session step of
   their own, with ON8ST's go.

| Parameter (Table P-1) | g7250ctl | What it gives |
|---|---|---|
| P-SEN-1, P-SEN-5 | `measure sen` | raw words and registers against reference values, one CSV row per point; the fit is offline |
| P-SEN-2 (protocol 3) | `measure sensors-log --label 3.1` beside `p2 session` (step 1), then `measure sen2-file` with the scope times and fw's detection times | the data file with the read period of each sensor (the largest age of its word), response and detection times, checks 3-a, 3-b and ctl's; a board value: the Table P-1 bytes are printed, nothing is written |
| P-SEN-1 (protocol 2) | `measure supply`, `measure pwr` (2.3, 2.4-cw and 2.4-two_tone with `--signal two-tone`, 2.5), then `measure sen1-file` | the supply step 2.2 now; the data file of measurement-protocols.md 0.5 with the fits, the checks and the Table P-2 bytes once the keyed steps 2.3 to 2.5 are logged |
| P-PWR-1 (protocol 6.2) | `measure pwr --section 6.2`, then `measure pwr1-file` | the data file with the mean power per drive and band, checks 6.2-a to 6.2-e and the Table P-4 bytes, from two runs or more |
| P-PWR-2, P-PWR-1, P-PWR-3 | `measure pwr` | the dry run now. The keyed sweep (protocols 2.3, 2.4-cw, 2.5 and 6.2: P-PWR-1 with drives 0, 16, ... 240, 255 per band) takes the wattmeter reading per step and stops at the band limit and on any fault; it needs `tx` bit 4 = 1, or `--measurement` on a measurement build (0105) |
| P-RX-2 | `measure rx`, then `measure rx1-file` | confirms a candidate from the logic capture (T-B6-28); the data file of protocol 1.3 from the capture and both runs. The capture itself is not a g7250ctl step |
| P-RX-2 level per rate, P-SEN-5 | `measure rxlevel` | DDC0 data at known generator levels, one CSV row per point and rate, with the level at ADC full scale; the fit is offline |
| P-PWR-5 (protocol 6.1) | `calibration add`, between keyed steps | the bias steps, each written with `calibration add` keeping the other entries; a measurement build keys with the stored P-PWR-5 (0112) |
| P-SEN-3 (protocol 4) | `measure sensors-log` (4.1-B keyed with zero I&Q, 4.2, 4.3) beside the keyed steps, then `measure sen3-file` with the analyser and scope readings | the data file with the threshold, `t_blank` and the CW gap; check 4-a stays open (not passed) until P-RF-3 is in the build; keyed under the measurement flag (0105) |
| P-RF-1 to P-RF-5, P-ATU-1, P-ANT-1, P-TX-1, P-TIM-1, P-TIM-2, P-SEN-4, P-PWR-4, P-SYS-9 | none yet | from the HIS answers and their radio checks (Annex P), written with `calibration add` once Table P-1 gives the encoding |

## Stop

- **Status 48 to `calibration add`.** The radio refused the set as a whole: an unknown id, a
  value that does not decode, or a value beyond the rating. Nothing changed (A1.12 item 1).
- **Status 57.** A P2 session runs. End it first: no calibration write during a session.
- **Status 50 or 58.** The radio is armed or keyed, or an update runs (A1.12 item 1).
- **Exit 5 from `restore`.** The restored set does not match the saved one. Do not go on.
- **`measure rx` says the restore failed.** Restore by hand from its backup file before
  anything else.

## Open

- Keyed measurements before the whole set run in a measurement build under its flag (0105,
  accepted): `measure pwr --key --measurement`, or `measure flag` on its own. The bias while
  keyed is the stored P-PWR-5 (0112).
- P-SEN-3 cannot pass before P-RF-3 (`P_rf_off`) is in the build: its check 4-a stays open.
  Once P-RF-3 is set, write the file again from the same readings with `--p-rf-off-mw`.
- Protocol 5 (P-PWR-2) has no data-file command of its own yet.
- fw/v2 (d449c38) checks no encoding for the entries outside the list above (above).
