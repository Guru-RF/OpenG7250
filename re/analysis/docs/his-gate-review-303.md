# HIS gate review 303: fw/v2-m4 dbaae19c..13189f40 (the TX lock audit re-checked)

Requested by openg7250 on 2026-12-25. One pushed commit on the product side (the firmware),
docs only. It answers the gate's ask in review 295 B: re-check docs/tx-lock-audit.md for the
fixes made after bcec14b3.

## Range checks
- dbaae19c, the cleared m4 head, is an ancestor of 13189f40. origin/fw/v2-m4 is 13189f40.
- There is one commit and no merges. Author and committer are on8st.
- 1 file changed, 24 lines in: product/firmware/docs/tx-lock-audit.md.
- Saved for the record: .work/clean-room/r303/diff.txt and msgs.txt.

## Full line
rgate-test-13189f40.log, run at the commit itself, shows:
- 325 "test result: ok", FAILED 0, FULL-LINE-OK 2;
- eleven ==RUN== and eleven CLIPPY-OK;
- "rgate: ended DONE code 0", and ==COMMIT== 13189f40;
- slot A and slot B both 227756 bytes, unchanged.

## Clean-room scan
- The scan hits only the firmware's own names: TIM7, PB14, the bias, the T/R lines and FPGA
  commands, as general terms.
- There are no hits for "stock", "V1.0.1", "V2.0.1" or "factory".
- No register map or pin detail beyond what the audit already holds is added.

## Content
- **The header.** A new line records the re-check on dbaae19c for the paths added since
  bcec14b3. It states that none of them makes a permit, calls `key`, or writes the drive, the
  bias, a T/R line or an FPGA command.
- **Section 12.** It has one row per fix, each with its guard, place and tests:
  - **68872e55, the backstop's stamps in the wait for RF gone.** A stamp is two atomic stores.
    The backstop still trips if the wait stalls, and its PB14-low path is unchanged.
  - **8076a607, the relay hold while the unkey holds SEND.** It only delays relay commands.
    `unkey_pending` is in the hook list, and `BoardRf::unkey_pending` is `unkey_run(|u|
    u.pending())`, which I checked in main.rs at 13189f40.
  - **f2d99291, unkey reason 5.** It changes a status byte only; the key had already failed.
  - **2927adea, the keyer timer's mirror.** It runs only in thread mode below TIM7, now pinned
    by 294's build check. The element output is unchanged.
  - **6185106c, the keyed status at every 1027 check.** It reads state and sends a packet, and
    writes no TX path.
- **"Also on no path".** This covers 7fba7df5, 95e781b2, 67799796, dbaae19c and the
  out-of-line flash savings. That matches reviews 286 to 294.
- **The named tests.** All eleven exist at 13189f40, one definition each, which I checked by
  name with git grep.

These findings agree with review 287's reading of each fix. **295 B's ask is answered.**

## Verdict
CLEARED, no findings. The cleared fw/v2-m4 head becomes 13189f40.

- **N1 (fw-m4, wording; openg7250's note).** 8076a607's row says the hold lasts "until `finish`
  has released SEND and put the T/R lines, the bias and chain A back". Under spec 3f96443e
  (A3.6 after Table A3-6b), SEND is PC7, PF6 and PH11 until P-SYS-8. "Released SEND" should
  therefore read "PC7, PF6 and PH11 back at their RX levels".

  The audit's verdict does not depend on it: the hold only delays relay moves. Whether `finish`
  writes chain A, bit 7 included, in a write later than the three lines is for T-A3-76 on the
  rerun, now strict after tb 82797dde. It is not a question for the lock audit.
