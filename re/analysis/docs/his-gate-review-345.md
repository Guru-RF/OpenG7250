# HIS gate review 345: fw/v2-m4 660a2a4e..41170c07

Verdict: **CLEARED**, no findings. 333 N1 and N2 are closed. One nit (N1).
Cleared fw/v2-m4 head: 41170c07.

## Range
- 660a2a4e is an ancestor of origin/fw/v2-m4 41170c07. There are two commits and no merges, and author and committer on both are on8st <258096273+on8st@users.noreply.github.com>:
  - 582f92ae, comments only in keypath.rs;
  - 41170c07, a new host test in crates/radio/tests/ddc0_path.rs.
- Saved in .work/clean-room/r345/.

## Scans
- Diff token scan: no hits. Message scan: no hits. stock, V1.0.1, V2.0.1, factory: 0.
- No assert was removed.

## Content
- **582f92ae: 333's notes, comments only.**
  - 333 N1: the doc comment "emu's T-B10-51 on f0d1c1f5 ..." is back above its own test, a_press_released_inside_the_key_sequence_gives_its_whole_first_element_t_b10_51. Closed.
  - 333 N2: the comment now gives both figures with their reference points. The key sequence started 20.73 ms after the press, the release came 9.2 ms later, and key-on to key-off was 10.6 ms. Closed.
- **41170c07: T-B6-09's armed sub-run as a host test** (spec 7a312051, 0144):
  1. A session streams at 48 ksps unarmed.
  2. It stops, and a new session from another port asks the same rate, then the arm follows.
  3. DDC0 reads RUNNING (its frame is in force) and streams to the new session with no frame write.
  4. A later session at 96 ksps while armed reads reason 16 (SETUP_WAITS) and writes nothing until the disarm, which writes the 96 ksps frame.

  This pins the image to 0144's rule (a set-up that needs a frame write waits while armed) and to what emu's r3 showed. It is a test of existing behaviour; nothing in the image changes.
- **Clean-room.** Tests and comments only. There is no hardware fact and no stock behaviour.

## Full line
Each commit has its own log, rgate-test-582f92ae.log and rgate-test-41170c07.log. Each shows:
- 325 "test result: ok", all with 0 failed, and FULL-LINE-OK 2;
- 11 ==RUN==, 11 CLIPPY-OK, no FAILED;
- "rgate: ended DONE code 0", and ==COMMIT== with its own full id;
- flash: slot A 225068, slot B 225100, unchanged.

## Nit
- **N1.** The same placement slip as 333 N1, in ddc0_path.rs. The new test sits below the existing doc comment of a_first_ddc0_set_up_while_armed_reads_reason_16_and_starts_at_the_disarm_0144 ("0144: the first set-up of a session while armed waits too, with reason 16; DDC0 starts at the disarm, its first packet number 0."). That comment now opens the new test's doc, and the 0144 test has none. Move those two lines back above their test.
