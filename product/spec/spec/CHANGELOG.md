# Changelog — G7250-P2 network-interface spec

- © 2026 Joeri Van Dooren (Guru-RF) and ON8ST, MIT (see `LICENSE.md`; 0151)

All dates 2026-11-19 unless stated. Decision numbers refer to `decisions/`.

## After 1.1 (from 2026-12-06; not a version)

Editorial:
- Above Table A3-2 (editorial, for the gate's view; fw-m4's question on 0156, relayed by the
  openg7250 session): `TRIP_COUNT` is per input, each trip counted by what its action does; a
  second input that cannot be read while the radio is already unkeyed adds 0 by its `UNKEY` and 1
  only through a fault entry of its own (0107 items 3 and 4).
- A3.10 "Interrupt storms" new (0158): every interrupt source from outside
  the core (the sample-ready line, the CH394's INT#, any source on a vector they share) counts in
  the whole-entry count and is shed past the cap; under a storm, keyed or not, the safety timing
  and the independent watchdog's refresh keep their timing and the backstop never acts; a
  received-size check after a shed; whether a shed INT# loses nothing is open ([CH394]). T-A3-86
  new, the storm-at-floor run; T-A3-13 points to it.
- B10.7 "Lead of the DUC I&Q" new (openg7250's item of 2027-01-02): the lead is the
  samples held in the DUC FIFO, read out of port 1029 and not yet fed to the DUC; samples in the
  socket or in transit are not part of it. A host's figure carries the socket's margin of two
  packets, 2.5 ms (Table B2-2): a lead of *N* ms needs the host's I&Q at least *N* + 2.5 ms ahead,
  so 7.5 ms for the 5 ms of item 1 (0145, 0148; B4.8 `ddc0_keyed_max`, D35 and T-B6-09 were "5 ms
  ahead"). Host note: arm, then stream from at least *N* + 2.5 ms before the key; keyed, catch up
  only within 0141's figures (about 0.25 ms a packet at 1 ms apart). T-B10-55 (second half),
  T-B10-58 and T-A3-81 state that set-up. No new id.
- B10.7 "DUC FIFO while unkeyed" (0157; fw-m4's question, relayed by the openg7250 session):
  P-TIM-2 declares the FIFO the build holds while keyed (a larger keyed FIFO declares its size,
  one of 20 packets declares 4800); a larger keyed capacity leaves the unkeyed 4800 samples and
  25 ms unchanged.
- A3.9a items 2 and 4 (gate review 621 N1): the settle runs from the command of the
  last relay commanded; where item 4's first steps are commanded with the band relays inside the
  one settle, it runs from the later of the band relay command and the T/R relay command, the bias
  settle beside it from the bias write, the step ending with the later of the two.
- A3.10 (DL1), the gate's statement after review 604: every span the fail-safe judges starts and
  ends inside one entry of the sample-ready handler, with no sleep (WFI or WFE) between, so a time
  base that stops in sleep cannot raise `dl1-cycle-counter`; verified by the image check and the
  `forbidden.rs` pin of fw/v2-m4 08fa2302.
- T-A3-84 (f) new, gate review 591 N1 (no new id): a sensor that feeds several rows, on the
  reference model: keyed, forward power alone unknown before the detection time: reason 4 with id 2,
  4 or 10, `LIMIT_STATUS` bits 18, 20 and 26 set, bit 25 clear.
- Above Table A3-2, gate review 590 N1: a single sensor's value unknown for another reason unkeys
  with the limit id of any one of the rows it feeds (forward power feeds 2, 4 and 10; the reference
  model takes the lowest), with `LIMIT_STATUS` bit 16 + *n* set for every row it feeds; was "that
  row's own limit id", which did not say which.
- T-A3-84 (e), gate review 586 F1: after the reader reads again, a firmware that reads it again
  keys on a new edge with no reset, and one that keeps a reader it saw fail marked failed until a
  reset refuses until then; both pass, and no refusal is latched beyond what the reader's state
  explains (was: a new edge keys with no reset, which failed the stricter design).
- T-A3-84 (a) and T-A3-85 (a), reworded (the gate): `TX_STATE` unkey reason 4 with limit id 9, or
  reason 5 (`SENSOR_IMPLAUSIBLE`), whichever unkeys first; in both cases `LIMIT_STATUS` bit 16 + 9
  set within the bound. T-A3-84 (e) new: a failed reader none of whose sensors P-SEN-2 lists, on
  the reference model: only the trip acts, reason 4 with id 9 required, no fault, and a key once
  the reader reads again, so the rule "whether or not P-SEN-2 lists that sensor" is seen working.
- T-A3-85 (a), gate review 582 F1: RF off within 10 ms of the hold, flat; the alternative of a
  detection time the firmware states is dropped, as nothing caps it (the simulated P-SEN-2's
  detection time is 3000 ms); the firmware's conversion bound (about 1.2 ms on fw-m4's design)
  named informatively.
- T-A3-85 new (emulator; tb's row; gate review 582): a failed sensor reading with emu's `adc.stall`
  fixture, keyed with DUC I&Q: RF off within 10 ms of the hold, reason 4 with `LIMIT_SENSOR` and
  `LIMIT_STATUS` bit 16 + 9 whichever unkeys first, the `SENSOR_IMPLAUSIBLE` fault, the next key
  refused, recovery only after a reset (A3.9a item 1b; above Table A3-2). One test id more (612).
- A3.5 "Entry" and Table B8-3 code 19: the end of the firmware's network task, its
  run returning, is an internal error under 0089 item 3, logged `net-task-ended` (`INTERNAL_ERROR`,
  class 2): TX blocked until a reset, so that a radio is never left able to key with no limits
  running (the gate's condition). No new code. The cause named informative (on fw-m4's design the
  CH394 not opened again after a socket send that never ends; fw-m4, relayed by the openg7250
  session, 2026-12-30).
- T-A3-84 (a), gate review 577 N1: unkey reason 4 with limit id 9 and the `LIMIT_STATUS` bits are
  required whichever unkeys first, this rule's trip or the plausibility row's `SENSOR_IMPLAUSIBLE`
  for the sensors still listed on the failed reader, which may enter in the same tick.
- Above Table A3-2, gate review 575 F1, N1: one limit id in `TX_STATE`: a failed reader unkeys with
  `LIMIT_SENSOR` (9), however many rows it makes unreadable; a single row's value unknown for another
  reason unkeys with that row's id; `LIMIT_STATUS` bit 16 + *n* for every row tripped. An input
  counts as absent only where HIS-11 records it so, never by a build, record field or calibration
  set. T-A3-84 new (reference model): one test id more (611).
- Above Table A3-2, gate review 573 N1: while armed or keyed, a row whose input cannot be read
  (its reader failed, or its value unknown for a reason other than the build not being calibrated)
  acts as tripped (`UNKEY`, the next key refused), whether or not P-SEN-2 lists that sensor, so a
  set whose P-SEN-2 leaves forward and reflected power out cannot let a failed reader turn the SWR
  row off; a row whose input the hardware does not have is not judged.
- Table A3-2 "Sensor plausibility", A3.9a item 1b, T-A3-66 (gate review 573): a failure of the sensor
  reader itself that the firmware detects (an ADC conversion that does not end) makes every listed
  sensor that reader serves missing at once, from that detection, not after P-SEN-2's detection
  time; `SENSOR_IMPLAUSIBLE` (9, class 2) within 10 ms of it, once `tx` bit 4 = 1; with `tx` bit 4
  = 0 nothing is judged (0090) (fw-m4's ADC fix, relayed by the openg7250 session, 2026-12-30).
- A3.10 (DL1), gate review 551 F1, F2, N1: the MUST is on the time base DL1 counts the vector
  on stopping, not on a zero span; how a stop is found is informative (on fw-m4's design a zero
  span on the cycle counter, every entry spanning at least about 98 instructions while it runs).
  With the time base stopped every sample-ready edge is shed: DDC0 stops until the reset, its
  losses in `rx_lost`, the rest of receive and management going on (was "RX going on"). A3.5
  "Entry" and Table B8-3 code 19 follow. T-A3-83 new (emulator), judging also that no processor
  reset comes while the time base stays stopped (no watchdog reset; `IDENTIFY` tag 17 unchanged).
- A3.10 (DL1) and Table B8-3 code 19 (the gate's choice (a)):
  a zero span in the firmware's timing of the sample-ready vector (its counter stopped) is a
  firmware consistency check under 0089 item 3: the fault state with `INTERNAL_ERROR` (code 19,
  class 2), logged and on the debug console as `dl1-cycle-counter`, counted in `fault_19`; TX
  blocked until a reset; named in A3.5 "Entry". The time base (the core's cycle counter on fw-m4's
  design) informative.
- A3.10 (DL1), informative: the 500 µs budget per 1 ms slice counts the sample service as before
  (0149's 18 % at 192 ksps stands); beside it the firmware's second count of the whole interrupt
  entry, carried across slices against a cap only a storm reaches, keeps thread mode a share of each
  ms in a storm, the share a firmware figure judged by the storm-at-floor run; the cap a firmware
  design value under A3.10, 750 µs a ms on fw/v2-m4 040ac513 (fw-m4's finding on 987f7d80; the
  gate's choice (a), review 535; reviewed in 544, F1: no per-ms floor stated).
- A3.9a item 4: where the key needs an RF-path change, the key sequence's first steps (bias, chain
  A, the T/R relay, the RX attenuator during TX) may be commanded with the band relays inside the
  one settle, with no second settle; the key of A3.1a is the settle's end, and a request released
  before it gives the key up with no SEND and no RF (fw-m4's placing of T-B10-51's break-in-clear
  case, 2026-12-28); a relay commanded inside that settle is commanded back only after its own
  settle, unless HIS-07 allows otherwise (gate review 504 N1).
- B10.5 "Start": the underflow starts at the key of A3.1a, the moment every key condition holds
  and A3.9a item 4's sequence starts (B10.5a's key-on; with an RF-path change, the end of the one
  settle), not the RF enable B10.5b calls "the PTT key" (fw-m4's placing of T-B10-32 on 73a8d45a,
  2026-12-28).
- T-A3-17, T-B10-22, T-B8-16: A3.9b item 1's order puts `NOT_CALIBRATED` before `NOT_ARMED`,
  `KEYED` and `NOT_KEYABLE`, so each row's refusal is shown on a build that holds P-ATU-1; without
  it the answer is `NOT_CALIBRATED`, with no start (openg7250's question, 2026-12-27).
- Consistency with B11.7's session-end rule (e8b0eaed): Table M-6 `rx_lost`, T-B6-09's marks,
  T-B10-56 and T-B11-18 name the loss after its session's last status packet, counted without the
  mark (openg7250's consistency pass over 2026-12-27, 1b716f05 to e8b0eaed).
- B11.7 and T-B6-09's marks: byte 30 bit [0] is a field of the session's own status, set in that
  session's next status packet; a loss after the session's last status packet is shown by the
  skip and counted, not marked, and the bit is not carried into a later session (emu's placing of
  the unmarked skip in the 08e38ede timed T-B10-55, 2026-12-27).
- T-B9-01: its stream start and end while keyed run keyed by PTT inside B10.5's underrun bound
  (the end, 25 ms after the last packet, comes before the underrun unkey; the 1 ms rules judged
  from 4 ms after the end until the unkey); a CW key has no stream and is a 1 ms case (tb's
  question, 2026-12-27).
- B10.5a "First element of a transmission": where the key needs an RF-path change, the one settle
  of A3.9a items 2, 3 and 3a is item 3's wait for that edge; key-on comes when it ends, a paddle
  released before then forms no element and nothing is latched (T-B10-51's second case), and only
  an element still held then is sent whole (fw-m4's placing of T-B10-51 case 2 on the 0cec9687
  count, 2026-12-27).
- T-B6-09: the 18 % share at 192 ksps applies with no DUC stream and in the unarmed sub-run
  beside the owner's DUC stream (port 1029 read to the header only), not in the armed sub-run
  (port 1029 read whole), where the marks alone judge and the share is information, as
  654ad96f did for T-B10-55 (gate review 411 F1).
- T-B10-55: its 192 ksps half is judged by the marks of T-B6-09 alone; T-B6-09's 18 % share is
  for DDC0 with no DUC stream (0149 (a1)'s count of the sample-ready service) and does not apply
  beside an armed DUC stream, where port 1029 is read whole (B10.7 item 3); the share lost is
  recorded, every loss counted and marked (D36) (fw-m4's question, emu's 20.5 to 21.4 % on
  660a2a4e, 07d02618 and cd323efe, 2026-12-27).
- A3.6 after Table A3-6b: PA10 (chain A's output enable) counts as chain A's word for the unkey's
  order, after the three T/R lines in a later write, at every run-time return to the safe state
  while the TX path is open (an unkey, a session end, takeover, standby or fault entry, a key
  refused or released during its sequence, a reassert when pins are found out), after RF gone,
  except the unexpected stop (0075), which sets the pins within 20 µs without the wait and still
  writes the lines before PA10 inside them; at the start [HIS] HIS 85's reset rule holds (PB14
  first) and the other pins' order is the firmware's own (fw-m4's question for the unkey-order
  fix, 2026-12-27; gate review 382 F1, F2).
- B11.7, Table M-6 `rx_late`, T-B11-18: the first read of the sample-ready signal after DDC0
  starts or resumes is no late read; an edge left from before the start is discarded without a
  skip, byte 30 bit [0] or a count, as a stop is no loss (B11.7 already); T-B11-18 adds a stop and
  restart and takes T-B6-09's window-edge rule for its `GET_STATS` windows (emu's and tb's
  questions on 660a2a4e, 2026-12-26).
- `analysis/radio-day-checklist.md` section 3: a row for T-A3-81 (a)'s worst trial against
  `KEYED_TIMEOUT` + 10 ms checked again on the radio, since fw's upper bound rests on an assumed
  5 ms longest tick gap and the radio's steps are slower (gate review 358 N2). Its RF off and the
  last packet are read on one named time base, its uncertainty logged, and a trial within that
  uncertainty of the bound judged with it (gate review 360 N1).
- The root `LICENSES.md`: the g7250ctl row names the tool's own `product/tools/g7250ctl/LICENSE`
  (MIT, shipped at the top of its package; ctl/mit-m4 4bb0cd62) in place of the root `LICENSE`
  (gate review 356 N1).
- The DG-503 on the reserved bench (gate review 346 N1 to N3): the manual's ±5 % is flat; the
  14 to 50 MHz near-high-power figure is labelled the spec's conservative reading of the
  calibration points and the 28.5 MHz, 100 W alignment, and "larger and not stated" holds below
  14 MHz (7 MHz is a comparison band), not only at 1.8 and 3.5 MHz; 0.2a says "calibration
  points". The DG-503 is powered: in the leakage set-up (a) it is off for the readings, or each
  band is read with it on and off and the off reading counts, or it is out (protocols 0.2a, 0.3;
  the leakage instruction; radio-day checklist 2; 0105 item 6's third note).
- B10.5 keyed timeout and T-A3-81 (a): the tolerance (`KEYED_TIMEOUT` to `KEYED_TIMEOUT` + 10 ms)
  counts from the last High Priority packet's arrival at the radio, in port 1027's socket, not
  from its read; beside a DUC stream the 10 ms read bound of B2.3 sits inside the 10 ms, as A3.10
  already requires (load MUST NOT delay an unkey); the firmware may time from the check that finds
  the packet held. On the emulator the arrival is the bench's send where the emulator adds no
  transit (fw-m4's question, 2026-12-26). Gate review 349 N1: before acting on the keyed timeout
  the firmware checks port 1027's socket (the received size is enough), since a newer packet may
  sit there unread for up to 10 ms beside a DUC stream. Gate review 350 N1: a held packet counts
  once read and found to be the owner's; the unkey, if it is not, still comes by
  `KEYED_TIMEOUT` + 10 ms.
- T-A3-81: "each of (a) to (c) at least 100 times" counts (a) at each timeout, 500 ms and the
  written 100 ms, at least 100 times each, as each has its own bound (tb's question, 2026-12-26).
- `design-note.md` (Decisions) and `product-handover.md` (the decisions table and the numbers in
  use) brought to 0001–0152: 0129–0152 added to the list and the table, and the 1.2 tag decided;
  they still stopped at 0128 (openg7250, 2026-12-26).
- The header's Status line names the decisions after 1.1 as 0122–0152 (accepted 2026-12-06 to
  2026-12-25, 0152 (b) conditional on 2026-12-26) and the decided 1.2 tag; it still said
  0122–0128 (openg7250, 2026-12-26).
- T-A3-79's drive-change case is triggered by a host drive-level change while keyed (keyed at
  drive level 255, then 128; B10.8), not by a lower `LIMIT_FWD_POWER`, which caps the drive only
  at the next key (A3.4 rule 4, 0085) and while keyed acts only through the loop; a build whose
  drive acts by scaling the samples alone (0086) records the case as not applicable (tb's
  question, 2026-12-25).
- The SEND radio-check row after gate review 301: of step 1a only (a), which line follows the
  SEND contact, is a hardware fact; PF4's and bit 7's functions read from the factory firmware's
  edge order are at most PROBABLE, and that order stays on the RE side and never reaches A3.9a;
  step 3b's frame `0x80`, the project's own state, gives (c) as a fact; no change there is "not
  shown to be a T/R relay", the PA enable not shown either (2026-12-25).
- Annex P's P-SYS-8 row names what the radio check settles for A3.6's SEND text: which of PC7,
  PF6, PH11 is the rear SEND, PF4's function, and what chain A bit 7 drives; the bench method is
  in the radio-day list (step 1a's capture, step 3b's frame `0x80` with T/R state 0), with
  `analysis/his-questions-transmit-2026-11-30.md` question 1 and measurement protocols 0.7 step 6
  updated; a test state per T/R line, if step 1a leaves it open, would be a proposed decision
  (2026-12-25).
- A3.6 after Table A3-6b (gate review 298 N1): PF4 "not named as a candidate" ([HIS] HIS 85), not
  "no SEND candidate"; its open function cited as `analysis/his-questions-transmit-2026-11-30.md`
  question 1 (2026-12-25).
- SEND after gate review 297: F1, chain A's T/R bit 7 is "a T/R relay or PA-enable line" as
  [HIS] HIS 85 says, not "one of the relays" (A3.6 and the line below); nothing firmer than
  HYPOTHESIS on which of PC7, PF6, PH11 is SEND, PF4 not named as a candidate ([HIS] HIS 85). N2: "not driven"
  while P-SYS-8 is pending means not driven as SEND; the three lines are driven as T/R lines and
  taken as SEND only for the order (A3.6, Annex P's P-SYS-8 row, a dated note in 0066 item 8)
  (2026-12-25).
- SEND named (tb and fw-m4, through openg7250): SEND in A3.9a and A3.1b is the rear SEND
  contact's transmit control (HIS-09, P-SYS-8), not chain A's T/R bit 7 (a T/R relay or PA-enable
  line, [HIS] HIS 85), which A3.9a orders with the relays; [HIS] HIS 85 has it as likely one of
  PC7, PF6, PH11 (HYPOTHESIS). Until P-SYS-8 names the line, all
  three count as SEND at the unkey, and no relay of A3.9a moves until all three are back, in a
  later write; the order among the T/R lines, and at the key, waits for P-SYS-8. T-A3-76 says so
  (2026-12-25).
- T-B6-09's window (gate review 295 N1): its edge is as fine as the bench can place the answer;
  a skip in a packet received between a `GET_STATS` request and its answer, or within one DDC0
  packet period after the answer, counts in either window, every other skip in its own
  (2026-12-25).
- `ddc0_keyed_max` read the same everywhere after 0152 (i) (openg7250's consistency pass): T-B4-12
  accepts 48 on the emulator keying and DDC0 build (its value under test, Annex P) or on another
  build once B4.8's run has passed, not "the rate the build has shown"; the release notes' 4.1
  paragraph no longer says 0 "in every build", the combined build excepted (2026-12-25).
- T-B6-09's marks (tb, through openg7250): `rx_lost` rises by exactly the packets skipped with
  byte 30 bit [0] (Table M-6), judged over a window bracketed by two of the radio's own
  `GET_STATS` answers, a skip within one DDC0 packet period of an answer counting in either
  window; the fail sentence says "does not rise by the packets skipped" (2026-12-25).
- B10.7 "DDC0 beside a DUC stream" item 1 (fw-m4, through openg7250): "keyed" and "the keyed
  interval" start at the key sequence's first step (A3.9a item 4), as in item 2, and end at the
  unkey; the reason-15 pause starts there, so the packets not sent during the settle are part of
  its planned skip (no byte 30 bit [0], not in `rx_lost`); T-B10-55 says so (2026-12-25).
- T-B6-09's marks (fw-m4, through openg7250): every loss raises `rx_lost`, and only a loss from a
  late sample-ready service also raises `rx_late`, as Table M-6 and B11.7 say, which win; a
  send-side loss (a packet dropped at a full transmit buffer) raises `rx_lost` alone (the
  example "DDC0 giving way for the bus" dropped, gate review 291 N1: no loss case in the spec). A
  run fails if `rx_lost` does not rise with a loss, not if `rx_late` does not. T-B10-55 to -57
  take this through "the marks of T-B6-09" (2026-12-25).
- T-B6-09 (tb and fw-m4, through openg7250): the unkeyed run beside the owner's DUC stream has
  two sub-runs, TX not armed (port 1029 may be read to the header only, B10.7 item 3) and TX
  armed (port 1029 read in full from the arm on, DDC0 still first, item 2), the armed sub-run's
  rates set before the arm (0144); the same marks for both. 0142 item 2's "unkeyed" covers both
  (2026-12-25).
- 0151 and `LICENSES.md` (gate review 286 F1, ON8ST's word, 2026-12-25): Joeri Van Dooren
  (Guru-RF) and ON8ST hold everything together, and every part's notice reads the same, except
  the third-party material and the `re/analysis/` split; the spec's own notices changed. 0024
  R7: dated note that the Xiegu files in `re/analysis/firmware/` stay, knowingly against R7 for
  that folder (2026-12-25).
- T-A3-76 (fw-m4's triage, through openg7250): the row's order follows A3.9a, which wins: RF
  off, `t_rf_off` (RF gone), SEND released, the relays, `t_settle`, SEND (items 1, 2, 4), not
  SEND released before `t_rf_off`; "no relay write while SEND is asserted" stated as a
  consequence of that order and of A3.1b (no RF-path change applied while keyed) (2026-12-25).
- B10.7 "DUC I&Q bursts", firmware note (what the text meant; fw-m4's capacity report on
  fw/v2-m1 dedd9601, through openg7250): its 2 ms read of port 1029 "keyed or not" holds, like
  the figures above it, while keyed and unkeyed only while DDC0 does not run; unkeyed beside DDC0,
  DDC0 has the bus first and port 1029 is read as the bus and core time left allow, losses in
  `gap_1029` (item 2; item 3 while not armed) (2026-12-25).
- T-B11-17 and T-B11-18 after 0149 (a1) (tb's count triage, through openg7250): at 192 ksps the
  64 MHz core loses with each loss marked (B6.7), which 0149 did not carry into these rows.
  T-B11-17: the retunes and the keys and unkeys at 96 ksps, the rate changes between 48 and 96
  judged as written, a change to or from 192 (and 384 if offered) judged by the marks of T-B6-09
  at that rate, the rest of the row unchanged. T-B11-18 runs at 96 ksps, so that no background
  loss enters its counter windows (2026-12-25).
- 0151 and `LICENSES.md` (gate review 284 F1 and F2, ON8ST's word through openg7250): MIT covers
  everything except the third-party material listed; Xiegu's own files in `re/analysis/firmware/`
  added to that list, under Xiegu's terms (0024 R7), excluded only and kept where they are (the
  owner's choice); `re/analysis/`'s holder per part: Joeri Van Dooren (Guru-RF) for the RE
  material moved in on 2026-11-19, ON8ST for the documents written since (2026-12-24).
- B2.3 "during flash work" and T-B5-22 (what the text meant; openg7250, from emu's run): the bus
  hold covers each erase and each word program from its start to the end of its programming, not
  the gaps between the word programs of one write, where the flash is idle and bus cycles may
  run; T-B5-22 judges per erase and per word program (2026-12-22).
- 0149's correction (fw-m4's recount of the DRDY service, 2026-12-22; gate review 257): A3.10's
  figure, B6.7 (96 ksps without loss from fw/v2-m1 eec20e76 on) and T-B6-09 (at most 18 % lost
  on emulator builds from eec20e76 on: 120 % of the budget at the tolerance, 16.7 %); the
  decision's table corrected for 8b798c0d and eec20e76; (a1) unchanged.
- T-B6-09, T-B10-55, T-B10-56 and T-B10-57 after 0149 (a1) (tb's questions through openg7250):
  DDC0 at 192 ksps judged by the marks of T-B6-09 in all four, not "without a skip and with
  `rx_lost` unchanged"; T-B10-55's planned-pause skip stays uncounted and without byte 30 bit
  [0]; T-B6-09's loss share is at most 18 % of the sample blocks on the emulator builds (fw-m4's
  count, 1 − 500/605 ≈ 17.4 %, rounded up), on the radio a bound set after F4-Q1 is measured
  (2026-12-22).
- B2.3 "during flash work" and T-B5-22 (what the text meant; openg7250, after fw 8b798c0d and
  gate review 248): with the bus gate open, STB and CMD are low from the start of every erase or
  program to its end; low is their inactive level as active-high strobes ([HIS] HIS 80 F4-Q1,
  MEDIUM), a precondition of opening the gate. T-B5-22 judges both cases per operation from the
  emulator's flash log, the open case on the emulator DDC0 build (not the reference model), every
  erase and program, an operation without the bus field a part (2026-12-22).
- A3.6 "Stall while keyed" (gate review 233's N1, through openg7250): the check measures time on
  a base the network, DUC and FPGA bus handling cannot hold off, since a time driver extended by
  its own interrupts can be starved by a sample-ready livelock (2026-12-22).
- A3.6 "Stall while keyed", 0147 (a) and T-A3-82 (what 0147 meant; the gate through openg7250,
  from emu's snapshot of a sample-ready interrupt livelock): the backstop's check runs on its own
  timer interrupt above every task and every interrupt of the network, DUC and FPGA bus
  handling, the DRDY service included, not only above their tasks; T-A3-82 gains case (e), a
  sample-ready interrupt that never ends (if the fixture can). A3.10: the radio's own
  sample-ready service MUST NOT delay safety timing either; past a fixed budget per millisecond
  it sheds edges, counted as unintended losses of B11.7 (DL1) (2026-12-22).
- B10.5a "Keyer timing" item 4 and T-B10-51 (what the text meant; fw-m4 through openg7250): once
  key-on has started the key sequence of A3.9a item 4, the first element is sent whole whatever
  the paddles do; a paddle released during the bounded wait of A3.9a item 3, before key-on,
  forms no element; with iambic clear, a press released before RF is enabled sends nothing.
  T-B10-51 gains the three cases (2026-12-22).
- A3.6 "Stall while keyed" and A3.9a item 1c (gate review 226's N1 on 0147): the open radio check
  is cited as [HIS] HIS 90 row KH1, his/next since 458f9882; the backstop's reset uses the unexpected-stop path without its pin
  step (the backstop moves no relay) (2026-12-22).
- A3.4d and T-A3-51 (what the text meant): the CW hang delay runs from the end of the last
  element's mark (its key-off, B10.5a item 6), the space after it included, not from the keyer
  going idle; the transmission ends no earlier than the hang delay in force after that and no later
  than 10 ms after it (0020 §16's tolerance); T-A3-51 judges 2000 to 2010 ms after the last mark
  with packets continuing (an end 2061 ms after the mark was seen on an emulator image) (openg7250,
  tb) (2026-12-21).
- T-B5-23 (what the text meant): "while a renewal borrows the management socket" means that in
  (a) and (b) alike at least one of the case's packets arrives while a borrow holds the radio's
  DHCPREQUEST, until the socket is back on port 7251; a run where none does is a part. A borrow
  that only falls inside (b)'s span, between two packets 10 ms apart, does not count (the borrow
  lasts 2 to 18 ms on the emulator) (tb, openg7250) (2026-12-21).
- Annex P "Emulator keying build", the CW element word (c8e72a5e): an element's start and end are
  its key-on and key-off as B10.5a item 6 measures them on the emulator; the end is written when
  the firmware stops the element's RF, and at the 1 s cap with the unkey's RF off, not after RF
  gone, SEND or the relays of A3.9a (what the text meant; an end mark 66 ms after the drive stop
  was seen on an emulator keying image) (openg7250, tb) (2026-12-21).
- B10.5, the Table A3-2 note, T-A3-81 and T-A3-73 (what the spec meant, 0022 §80): "unkeyed" in
  B10.5's tolerance, and in every timed unkey (underrun time, Table A3-2's reaction times, maximum
  TX time, ATU tune time), is the unkey's first step of A3.9a item 4: RF off, `TX_STATE` bit 0
  clear. SEND follows once RF is gone (A3.9a item 1), so in the guard-time mode `t_rf_off` later;
  A3.10 bounds that step too: SEND between `t_rf_off` and `t_rf_off` + 10 ms after RF off, or no
  later than 10 ms after the first reading below `P_rf_off`. T-A3-81 (a) and (b) judge RF off
  within the bound and SEND after it; T-A3-73 likewise. Before, T-A3-81 judged SEND within
  +10 ms, which no image can meet while keeping A3.9a's order (fw-m4) (2026-12-20).
- T-A3-81 new (A3.10 under a DUC stream, emulator keying build): keyed with the owner's DUC I&Q
  at 192 ksps on port 1029 throughout, the keyed timeout acts within B10.5's tolerance and an SWR
  `UNKEY` and `REDUCE` of Table A3-2 within 10 ms of the injected sample, each 100 times at a
  random phase, the latest time judged; no existing row had a DUC stream as the load (T-A3-13 is
  a flood, T-A3-02 the reference model, T-B10-50 and T-A3-73 no load) (fw-m4's run) (2026-12-20).
- B2.3 firmware note and B10.7 "DDC0 beside a DUC stream" item 2 (0142): beside a DUC stream, where
  High Priority item 2 holds at 10 ms, each packet is out of port 1027 within 10 ms of its arrival;
  unkeyed, how many DDC0 packets go between two reads of port 1029 (for example two in a row) is
  the firmware's choice within that bound (fw-m4) (2026-12-15).
- T-B6-09 and T-B5-23 follow 0142: T-B6-09 judges every rate without loss with no DUC stream and
  unkeyed beside one, keyed beside one only up to `ddc0_keyed_max` (the pause above it is
  T-B10-55's); T-B5-23 keeps the 1 ms sequence under management and DHCP load with no DUC stream
  and takes 10 ms with the DUC stream added (B2.3 "Beside a DUC stream") (tb) (2026-12-15).
- B10.7 "DDC0 beside a DUC stream" (0142): "beside a DUC stream" means while the owner's DUC
  I&Q feeds the DUC; keyed with radio-formed CW or the tune carrier the host's I&Q is discarded as
  in item 3 and DDC0 runs at its rate; Annex P and record `ddc0_keyed_max`: the combined emulator
  build carries 48 as its value under test, other builds keep 0 until the run passes, no run-time
  override (fw-m4) (2026-12-15).
- Annex P "Emulator test builds" and a new "Emulator keying and DDC0 build" (0142 addendum,
  ON8ST's choice): one gate-reviewed emulator-only image may hold both features; the run that sets
  `ddc0_keyed_max` to 48 and the keyed DDC0 parts of T-B10-55 and T-B10-56 run on it; record
  `ddc0_keyed_max`, T-B10-55, T-B10-56 reworded (2026-12-15).
- B2.3 "High Priority bursts" and B10.7 "DUC I&Q bursts" firmware notes, Table B2-2 row
  1029: item 2 (packets 1 ms apart, two in the buffer) means each packet is taken out of the socket
  within 2 ms of its arrival, the read included; neither a read started every 2 ms nor 2 ms from
  the end of one read to the next start is enough (fw-m4 on the DDC0 cap) (2026-12-15).
- A3.9a item 6: the samples "fed to the DUC" (0022 §88 item 1, "after the drive scaling") are
  the samples as the DUC gets them, after a scaling of the samples where the drive acts that way,
  as received where it acts by DAC channel 1 alone; the drive level never makes a sample zero
  (fw-m3) (2026-12-15).
- Annex P "Emulator keying build" (0129): the build MAY write each CW element's start and end to
  an emulator-only observation word behind the key path's identity check, never with the identity
  absent and never to the DUC; runs on it are emulator evidence for the keyer rows' element
  timing, not for the RF envelope or ramps (fw-m3 on the keyer rows) (2026-12-15).
- T-A3-70: unkeyed, the RX band-pass segment follows DDC0 only once P-RF-1 maps the receive
  frequencies (before it, the receive state of the P-RF-1 row); the chain A low-pass relays do not
  move while unkeyed where chain A's output enable stays at its safe level, and are set at the
  key (A3.1b, Table A3-6b); the keyed part is unchanged (T-A3-70 on emu-keys) (2026-12-14).
- 0139 alternative (d): the SPI clock is "about 17 MHz, P-NET-1", as the HIS gives it (seen in
  use) and as 0140 says (gate review 94 N1) (2026-12-14).
- A1.6 C-1, A1.9, B2.3 "Flash work", A3.9a item 1a, T-A1-30: a `SET_CONFIG` that drops the arm
  unkeys and disarms, waits for RF gone (bounded as A3.9a item 1a), stores, then replies; the
  reply waits for RF gone, as B2.3 lets no flash work start before the unkey sequence ends and
  sends the reply after the flash work; with RF not gone at the bound the write proceeds in the
  fault state (fw-m3) (2026-12-14).
- T-A1-41: its third claim is the atomicity of A1.6a (Table A1-4 changes only with the reset; a
  power loss before it leaves the old values); what the reset restores and keeps is judged in
  T-A1-39 (tb) (2026-12-13).
- T-B9-01: the input-change case runs on byte 4 [4] and byte 5 [0] where `status_fill` bits 2 and 3
  say the build fills them, as byte 4 [0]–[2] stay 0 in v1.0 (0030, T-A3-58); with neither filled
  it does not apply (tb) (2026-12-13).
- Table P-1 P-SEN-2: each kind and index it lists is a sensor the hardware has (HIS-11, as
  `GET_SENSORS_RAW` reports it), checked when the board value is fixed (0094 item 3); one the board
  cannot read faults `SENSOR_IMPLAUSIBLE` as "missing" (fw-m2 on 0137's scope) (2026-12-13).
- Table A3-2, sensor plausibility (0137): the row judges every sensor P-SEN-2 lists, of any kind
  and index, and no other; the set of judged sensors comes from P-SEN-2, not from a fixed list of
  kinds (fw's r1.0 readiness check) (2026-12-13).
- A3.9c: the unkey before a new `TX_MODE_CLASS` is the radio's internal order; on the wire the
  `TX_STATE` push with reason 10 may follow the write's answer within B9.4's bound for event
  registers (fw on B10.3 and A3.9c) (2026-12-12).
- Table B8-2 `LIMIT_SWR`, `SET_CONFIG` tag 9, T-B8-18: a value below SWR 1.0 is no SWR (1 to
  999 in `LIMIT_SWR`, below 100 in tag 9) and is refused (`BAD_VALUE`; status 48), as the
  encodings "1000 × SWR" and "S2 × 100" already bound the domain (fw-m2's Q1 via fw-m3)
  (2026-12-12).
- analysis/measurement-protocols.md protocol 3: P-SEN-2's plausible range (0137) is a board fact
  from the HIS (HIS-11), entered by the operator as `raw_low` and `raw_high` in the sensor file;
  check 3-c: low below high and every raw word of step 1 within its range (ctl) (2026-12-12).
- Table A3-2 forward power: "still over 200 ms after `REDUCE` started" means without a 100 ms
  window back inside since then; a later excursion in the same transmission is a new `REDUCE`
  with its own 200 ms; the lowered drive and the reported `REDUCE` hold to the next TX request,
  as the recovery column says (fw-m2's review of fw-m3's row) (2026-12-12).
- Table M-6 `rx_late` and T-B11-18: a planned pause's skipped sequence numbers (retune, rate
  change, the key and unkey sequence) count in neither counter, and the first read after such a
  pause is no late read; `rx_lost` rises by exactly the packets skipped with byte 30 bit [0], so
  an unintended loss in the same pass counts and shows bit [0] (emu's emu-ddc0 evidence run on
  fw c0672dec) (2026-12-12).
- A1.9 and T-A1-49 (on 976e69e1): an arm during a commanded reset's wait gets `IN_FAULT` over P2
  once "RF while not keyed" has tripped (RF above its threshold after `t_blank`, A3.9a item 6),
  as B10.2 item 3 orders `IN_FAULT` before `MAINTENANCE`; `MAINTENANCE` before that, and over
  TCI throughout (part C order: item 5 before item 1) (tb on T-A1-49) (2026-12-12).
- A1.12 item 1: the rules that join a set value to the build's board values are listed in full:
  beside 0119's P-SEN-3 rule, a set P-RF-2 `t_settle` keeps `t_rf_off` + `t_settle` at or below
  98.75 ms (Table P-1 P-RF-3) and `t_rf_off` + `t_settle` + 1.25 ms at or below the build's
  underrun time (P-TIM-2, B10.5); a set that breaks one gets 48 and a stored one is not held at
  start (A1.12 item 2) (fw-m3 on 064e6de8) (2026-12-12).
- B3.5 and T-B3-30: discovery byte 23 is non-zero on every build that is not a release, the
  measurement build (Annex P, which already says so) and the emulator test builds included, as
  Table B3-1 knows only a release (0) and a beta build (non-zero) (fw's B3 to B6 re-audit)
  (2026-12-11).
- A1.9, B10.2 item 3, part C C5.5.6 item 5, T-A1-49: from the acceptance of a commanded reset
  until the reset or its status 59, an arm request is rejected with `MAINTENANCE`, the reason the
  reset itself drops the arm with, as A1.9 lets no reset start with RF present (fw-m2's Q1 on
  18f98451) (2026-12-11).
- T-A1-52: the row names a foreign `UPDATE_BEGIN`, `RETURN_TO_STOCK` and `ENTER_VENDOR_RECOVERY`,
  as A1.8a item 6 does; a foreign `UPDATE_ACTIVATE` is answered only by the installer, which is
  never armed or keyed and is itself the update in progress, so it was dropped from the row.
  T-A1-80: "after an activation" is after the restart the activation causes (A1.9), as the
  activation's reply is followed by the reset (fw's A1 re-audit) (2026-12-11).
- B11.7 and Table M-6 `rx_lost`: samples discarded at a stop of DDC0 (a stop, a refusal, byte 7
  bit [0] cleared), the buffers' content included, set no byte 30 bit [0] and do not count in
  `rx_lost`, as the resume skips nothing (5c48f8e) (fw-m2's M2) (2026-12-11).
- B4.4 item 2 and 0133: at least 4 tracked destinations stays the floor; the radio may add one
  shared entry for the untracked ones (at most one record per second to all of them together);
  a record left out is not sent later; each destination at most once per second (fw-m2's U1 on
  4b00083e) (2026-12-10).
- B11.7: "holds the reading off" means the key or unkey sequence itself has stopped the reading;
  an overflow while the reading still runs, a slow pass during the settle included, is an
  unintended loss (byte 30 bit [0], `rx_lost`) (fw-m4's reading of f4f38b4 with fw-m3 1f205077)
  (2026-12-10).
- Annex P "Emulator DDC0 build" and 0134: gate review 36's clearance cited as gate/review-2
  37dce61a (not a941c809, review 37's); the host's DDC0 tuning word goes to the offset the
  simulated P-RX-2 names, offset 1 by the build's choice, since HIS 80 F4-Q3 leaves offset 1 or 5
  open (gate review 43, W1 and N1) (2026-12-10).
- Annex P "Emulator test builds": the shared rules cover only the two emulator builds; a
  measurement build's images go to their own folder outside `out/` with that folder's own
  `SHA256SUMS`, not the release's; an emulator build's sums file name is fw's choice (fw's note
  N3 on b4b9290) (2026-12-10).
- Annex P: the two emulator test builds (0129, 0134) carry the same rules under "Emulator test
  builds": refused by the product image check, a folder of their own outside `out/` with their
  own sums file and never in the release's `SHA256SUMS`, never built together, the guard in
  their own path, simulated values never in a calibration set or a radio build, the evidence
  line, and drill F3's radio-only reading for both; `emu-keys` named; the "needs the TX path"
  emulator tests name it (fw-m2's side-by-side review) (2026-12-10).
- Table M-1 `GET_STATS`: the firmware's own entries after Table M-6 are not part of the
  interface; they are optional and may change, be renamed or be absent between versions, and a
  host relies on none of them, as "MAY add" already implies (fw moving its own diagnostics to a
  console line) (2026-12-10).
- B5.8: a link down for any cause, a CH394 reset included, reads `LINK_STATUS` speed 0 with
  refusal reason 1, as "goes down or renegotiates below 100 Mbit/s" already holds; speed 0 tells
  it from a slow link (fw-m2 on 9ce407a0) (2026-12-10).
- Annex P "Emulator DDC0 build" and 0134: the simulated bus permit and P-RX-2 frame come from the
  cleared HIS 80 together with the emulator model's behaviour as cleared by gate review 36, never
  carried to a radio build; 0134 holds the product-side copy H1 to H6, byte 23's bit field marked
  as the model's (gate review 37) (2026-12-10).
- B11.7: a buffer overflow while the key or unkey sequence holds the reading off, absorbed by a
  planned clear of that sequence, is part of the planned discard: skip at least one, no byte 30
  bit [0], not counted in `rx_lost` (fw-m4's question) (2026-12-10).
- A3.9a item 1c and T-A3-80: the bias and PB14 go safe first, at the failure; the fault entry
  with `INTERNAL_ERROR` follows right after, at the latest before SEND is released (fw-m2 on
  fw-m3's 11229ad9) (2026-12-10).
- Table M-6 `rx_lost` and T-B11-18: `rx_lost` counts every unintended DDC0 packet loss with byte
  30 bit [0], the packets dropped at a full CH394Q transmit buffer included, as 0130's "B11.7's
  loss rule" covers both RX bullets (fw-m4's question) (2026-12-10).
- B11.14: "the owner's own traffic is not limited" means its P2 traffic; the management limits of
  A1.10 apply to every source, the P2 owner's included, as A1.10 already states without an
  exception (fw-m2's review R3) (2026-12-09).
- T-A1-57: `IDENTIFY` tag 19 reads 0 (unknown) with the controller present, disconnected or
  silent until HIS-17 tells how the main unit detects it, as A1.5 I-6 says; 1 and 2 wait for that
  answer (tb's question) (2026-12-08).
- A3.9a item 1b: with RF gone judged by `P_rf_off` and no forward-power reading, RF counts as
  gone `t_rf_off` after the unkey (0116's measured decay bound), SEND is released, no hold to
  `t_reset_wait` and no `RF_NOT_KEYED`; the missing reading faults at once as Table A3-2 says.
  B11.7 and T-B11-17: samples lost to the FPGA write at a key or unkey are the radio's own
  planned discard, skipped without byte 30 bit [0] (fw-m2's review of the unkey path)
  (2026-12-08).
- B11.7: a loss of unknown length (a late sample-ready read, HIS 80 F4-Q6) may be counted by
  estimate, the time since the last read over the nominal sample period, rounded up; the skip is
  at least one packet and byte 30 bit [0] is set (fw-m2's review of the DRDY detector)
  (2026-12-08).
- Annex X3: T-A3-79 added for A3.5's failed PA drive DAC write: at the key and at a drive change
  while keyed, the fault entry with `INTERNAL_ERROR` (19, class 2), unkey reason 5, drop reason 6,
  no RF at the key, no re-key, cleared only by a reset; emulator (2026-12-08).
- A3.5 and Table B8-3: a PA drive or bias DAC write the firmware finds failed is an internal
  error (`INTERNAL_ERROR`, class 2) and enters the fault state; keyed, the unkey reads reason 5
  with drop reason 6 `FAULT`, not reason 7 (the host's PA disable); as A3.5's "an internal error"
  already holds (fw-m3's question, M4 F2) (2026-12-08).
- B11.7 and T-B6-24: "consecutive numbers mean contiguous samples" holds within one run of DDC0;
  across a stop that keeps the counter (a refusal, DDC-specific byte 7 bit [0] cleared, a session
  end that keeps the counters) the counter goes on by one per packet, with no skip, as B2.7's
  "increments by one per packet" states; a packet left partial at the stop is discarded without
  a skip (fw-m2's review) (2026-12-08).
- B6.5, B11.7 and T-B11-17: a DDC0 packet holds samples of one rate only, since it carries no
  rate and a host reads it at one; at a rate change the packet the change falls in is dropped
  and the number skipped, unless the change falls on a packet boundary (tb's question, fw-m2's
  note N3) (2026-12-08).
- B11.7 and T-B11-17: at a host's command (a DDC0 retune or rate change) the sequence number
  advances by at least one; the loss rule's count is not required there, since the samples lost
  while the radio's reader is off around the change need not be counted (fw-m2's review)
  (2026-12-08).
- Annex X3: T-B11-17 added for B11.7's samples discarded at a host's command: over a DDC0 retune
  and a rate change, contiguous with consecutive numbers, or the packet dropped and the numbers
  skipped, never mixed samples, byte 30 bit [0] clear; emulator with a known-phase signal and the
  reference model (2026-12-08).
- B11.7: samples the radio discards itself at a host's command (a DDC0 retune or rate change)
  follow the same rule, packet dropped and sequence number advanced so consecutive numbers stay
  contiguous samples, without byte 30 bit [0], which marks an unintended loss (fw-m4's retune
  question) (2026-12-08).
- B11.7: an RX loss inside the radio before packing (a buffer between sampling and packing that
  overruns) is handled as an overrun: the packet it falls in is dropped, no packet carries
  non-contiguous samples, the sequence number advances by the packets the lost samples would have
  filled (rounded up), byte 30 bit [0] is set; as T-B11-05 already states (fw-m4's question)
  (2026-12-08).
- A3.9a item 4: the settle step holds `t_settle` (from the T/R command) and the bias settle (from
  the bias write) at once and ends at the later: the longer of the two, not their sum; where the
  bias settle ends later, the step's length counts as `t_settle` in B10.5's bound (0088 item 4)
  (fw-m3's question S2-4) (2026-12-08).
- B10.8: the law from the drive level to what is applied (DAC channel 1's code) is the firmware's
  choice (0086), not stated by the spec; P-PWR-1 is measured through it, so the measurement build and
  the release, built from the same sources, use the same law (fw-m3's question S2-3) (2026-12-08).
- B3.9 "Netmask and gateway after Set IP": the values applied (address, netmask and gateway in force
  after the Set IP, also when unchanged) are logged in one entry or in several written for that
  Set IP; no entry shape is fixed (tb's question on T-B3-34, fw's two entries) (2026-12-07).
- B11.10 and Table M-6 `icmp_unreach`: "the owner's port" is the owner's source port (A2.2) and
  the register destination it set (B8.1); an ICMP port unreachable for a stream destination port
  or another host is not counted or logged under this rule (fw's reading) (2026-12-06).
- Annex P "Measurement build" (0128): a persistent C-3 limit stored for 50 MHz still applies under
  the flag (A3.4c); before P-PWR-2 it can only be 0, so it keeps 50 MHz closed; protocol 5 asks
  that no C-3 limit be written for 50 MHz before its 50 MHz step (fw's reading) (2026-12-06).
- Annex P "Measurement build" (0128, 0118): under the flag at 50 MHz the `LIMIT_FWD_POWER` answer
  and the B8.4 echo carry the limit in force, the lower of the flag's cap and the session value,
  not the record's 0 W (fw-m2's review of fw 648b2a1d) (2026-12-06).
- A3.9b item 6: a tune cycle that ends during the relay wait, before RF, keyed nothing, so
  `TX_STATE`'s last unkey reason stays as it was; `ATU_STATE` shows the end (fw-m2's question)
  (2026-12-06).
- T-B10-41: its `ATU_TUNE` half (`NOT_CALIBRATED`) holds in a build that does not hold P-ATU-1;
  under 0122 a build that holds it, with an incomplete set, answers as Table B8-2 says for the ATU
  parameters set (tb's point) (2026-12-06).
- Annex P "Measurement build" (0123): the guard time is 98.75 ms − the `t_settle` in force, the
  stored P-RF-2's when the set holds one, so that B10.5's bound holds (fw's reading) (2026-12-06).
- Annex P "Measurement build" (0125): `GET_CHALLENGE` does not end the `RF_PATH_TEST` test state,
  so a renewal (challenge, then command) keeps it; `END_WRITE_SESSION` ends it (ctl's reading)
  (2026-12-06).
- T-A1-109 new (0125): `RF_PATH_TEST` in a release and a measurement build, the TX path check during
  its test state, its ends and refusals; agreed by ON8ST on 2026-12-06 (tb's request) (2026-12-06).
- A1.9 step 2: status 59 can arise only in P-RF-3's threshold mode, with forward power at or above
  `P_rf_off` when `t_reset_wait` ends; not in the guard-time mode, and not while TX is disabled
  (fw-m2's question) (2026-12-06).
- A1.9 list, the C-1 item (0126): a `SET_CONFIG` drops the arm for C-1 only if the address or
  netmask in use changes; a change into DHCP mode (0082) or of the gateway alone does not, and a
  change into static mode only with another address or netmask (fw-m2's reading) (2026-12-06).
- Annex P "Measurement build" and Annex M (0127): a 5-byte `RF_PATH_TEST` is always a test state,
  its frame 0 included; only a 2-byte command with frame 0 and T/R state 0 ends one; a 5-byte
  command restarts the 2 s like a 2-byte one; the arm refusal lasts until any reset, also under the
  flag; the log line is fixed as `rf-path test: frame 0x<hh> tr <t> source <address>:<port>`, a
  5-byte one ending ` latches 0x<hh> 0x<hh> 0x<hh>` (fw's and ctl's questions) (2026-12-06).
- A1.10 "Total reply caps": each limit counts replies sent, so a request one limit drops takes no
  place under the others (an identification request dropped by the 50 per second cap does not
  count toward the 100); a dropped request is counted once, in `mg_rate_drop` for the per-source
  limit, otherwise in `mg_cap_drop` (fw-m2's question on T-A1-42) (2026-12-06).
- Annex P "Measurement build" (0127): a 5-byte `RF_PATH_TEST` logs two entries, the line of a
  2-byte one and then `rf-path test latches 0x<hh> 0x<hh> 0x<hh>`, since one line could exceed a log
  entry's 72 text bytes; hex digits lower case (fw's question) (2026-12-06).
- Table A1-2 and Annex P "Measurement build" (0125): `RF_PATH_TEST` is refused with 48 while
  `SAFETY_STATE` is 1 (fault) and drives nothing, since a fault entry ends a test state and none
  starts while the fault holds; T-A1-109 names it (fw-m2's review of 0125's board half) (2026-12-06).
- Annex P "Measurement build": a test state is logged at its start and at each change, not at a
  renewal with the same bytes, so that renewals do not fill the log ring (ctl's point) (2026-12-06).
- Table A1-2 and Annex P (0125): `RF_PATH_TEST`'s 58 "during an update" includes an unconfirmed
  trial boot, which A1.8 (0043) already counts as an update in progress; so no test state can stand
  while a trial must confirm itself (fw-m2's note) (2026-12-06).

Decisions:
- 0158 accepted by ON8ST on 2027-01-02: (1b) and (4a) (fw-m4's storm guard; proposed the same
  day). (1b) the thread-mode floor as a rule on the outcomes, not (1a)'s 250 µs of each 1 ms
  slice; (4a) the same rule unkeyed, not (4b)'s independent watchdog as the last resort;
  item 2 an open question for the [CH394] datasheet. A3.10 "Interrupt storms"; T-A3-86; T-A3-13.
- 0157 accepted by ON8ST on 2027-01-02: (a) (gap G2 of openg7250's item; proposed the same day).
  While keyed the DUC FIFO holds at least 4800 samples (25 ms at 192 ksps), the
  unkeyed depth, so every lead of B10.7, 0145 and 0148 and the 10 ms of T-B10-55, T-B10-58 and
  T-A3-81 is lawful on every build. B10.7 "DUC FIFO while unkeyed" and "Lead of the DUC I&Q";
  Annex P Table P-1 and the P-TIM-2 encoding row ("at least 4800", was "above 0").
- 0156 accepted by ON8ST on 2027-01-02: (a) (the gate's choice "one"; proposed 2026-12-30).
  One input that cannot be read is one trip in `TRIP_COUNT`, however many rows it makes act
  as tripped; the `SENSOR_IMPLAUSIBLE` fault entry for the same failed reader is the same trip,
  not counted again, whichever unkeys first; unkeyed, the fault entry alone counts once (0107
  item 3 amended, on item 4's principle). The paragraph above Table A3-2, Table B8-2 `TRIP_COUNT`;
  T-A3-84 (a), (e), (f) and T-A3-85 (a) gain "`TRIP_COUNT` up by exactly 1".
- 0155 accepted by ON8ST on 2027-01-02: (b) (the gate's choice, gate review 539; proposed
  2026-12-29). B10.5b item 4: until a version of the
  spec specifies the DUC CW ramp, every image built for a radio refuses every CWX request,
  fail-closed, with break-in set or clear: no key, no element, no RF-path relay, no SEND, no bias
  or drive, not latched; one admission check for every CWX request, the emulator-only keying
  builds' pass at it their one feature line (CWX rows, T-A3-11 and T-B10-51 among them, emulator
  evidence only); host CW as DUC I&Q under PTT a PTT transmission, not touched; pointers in
  B10.5a, B10.9 and Annex P "Emulator keying build"; T-B10-59 new (the refusal on the reference
  model).
- 0154 accepted by ON8ST on 2026-12-28: (a). A3.10: a section with configurable interrupts
  masked is, outside flash work, shorter than one sample-ready period at the rate in force
  (20.8 µs at 192 ksps), holds no unbounded loop and no wait on a peripheral, and runs no SPI
  transfer; flash work's masked erase or program stays under B2.3 and 0055 point 3. A hang inside
  a masked section while keyed is bounded only by the independent watchdog, 2 s nominal and
  2.177 s worst case ([HIS] HIS-13), not by A3.6's 20 ms backstop, stated openly as the last
  resort (the gate's question on a 273 µs section in the console's pump; fw-m4's figures; gate
  reviews 483 N1).
- 0153 accepted by ON8ST on 2026-12-27: (a). For an edge that waits on an unkey, A3.9a item 3's
  bound is `t_rf_off` + `t_step` + `t_settle` from the later of the edge and the unkey, `t_step`
  = 1 ms; the lag to RF gone being judged plus the step to the relay command at most `t_step`, a
  firmware duty under A3.10; B10.5's key latency includes `t_step`, so `t_rf_off` + `t_settle` ≤
  97.75 ms (Table P-1 P-RF-3, A1.12 item 1, Annex P mode 1); T-A3-76 and T-B10-32 follow;
  measurement protocols and the radio-day row follow.
- 0153 (proposed 2026-12-27, not applied): the bounded wait of A3.9a item 3 for an edge right after
  a keyed retune's unkey. On the f3857a77 reruns of T-A3-76 the new PTT edge comes about 0.3 ms
  after the reason-6 unkey (the earlier "5 to 15 ms before" withdrawn); RF gone was judged at the
  next safety tick, 0 to 2.9 ms after `t_rf_off`, so 304 edges were refused at the bound by 0 to
  2.6 ms; *s*, RF gone to the relay command, is 12 to 58 µs (emu; fw-m4; gate review 371 N1, N2).
  fw-m4's fix (fw/v2-m1 07d02618, gate review 378) judges RF gone within about 1 ms of `t_rf_off`, and its host
  test keys every trial at most 49.7 ms after the edge. Item 3 already lets the bound refuse such
  an edge, so the text is consistent. emu's T-A3-76 rerun on 07d02618 (not counted) still refuses
  70 of 1001 keyed retunes (about 7 %) at the bound by a fraction of a millisecond, plus one bench
  pairing artefact (gate review 391 N1). Options: (a) `t_step`
  1 ms in the bound from the later of the edge and the unkey, budget 97.75 ms, recommended (revised
  from (c) on that rerun); (b) an allowance from the edge; (c) no change. For ON8ST.
- 0152 (b1) applied (2026-12-26): the count at fw/v2-m1 660a2a4e (emulator fw-660a2a4-kd, timed
  bus; tb 3a643810) measures 0.3 % margin on the keyed second (fw-m4: 1021980 µs of pass time in a 1025068 µs
  window), under 10 %; with (b1) about 5.6 % expected. ON8ST's decision (2026-12-26; gate review
  347 F1): (b1) applied, with the step-bound firmware item under (a), the long keyed steps (the
  `GET_STATS` answer, 4 to 6 ms, and a console print) made short so that port 1029 is served in
  between, measured by no `gap_1029` rise while keyed on the emulator's rerun; (b2) returns to
  ON8ST only if both together still leave `gap_1029` rising. B9.4: High
  Priority status every 2 ms while keyed beside a DUC stream (B2.3 "Beside a DUC stream"), 1 ms
  kept for the radio's own CW, the tune carrier or no DUC stream; the tolerance with the period
  in force *T* (100 × *T* ± 1 %, gaps at most *T* + 1 ms, the first packet after the key within
  *T* + 1 ms, a DUC stream's start or end while keyed not judged for the mean and its gap at most
  3 ms). Table B4-1 `status_rates`: the 2 ms period stated, the record unchanged. B10.7 "DUC I&Q
  bursts": the firmware sentence. Annex X1 D37 (new). T-B9-01: the 2 ms case and the change
  while keyed. Basis: the emulator count, a floor for the radio; HIS-14 and HIS-18 keep their
  radio check. 0006, dated note; 0152 Status and Applied. Gate review 347 N1 and N2: B9.4's 1 ms
  rules after a DUC stream's end judged from 2 × *T* after its estimated end (the radio places it
  25 ms after the last packet's arrival), and a Host note that keyed gaps beside a DUC stream may
  reach 3 ms (the 2 ms period is in no record); T-B9-01 follows.
- 0105 item 6, third dated note (ON8ST, 2026-12-26): the in-line meter is a Nissei DG-503 (1.6 to
  60 MHz, 0 to 200 W, ±5 %, under 0.1 dB, 50 Ω; new source [DG503-SM]) and is the reference of the
  reserved bench: the HackRF readings get the comparison's correction (same or nearest band,
  nearest level), the uncertainty the maker's ±5 % between 14 and 50 MHz near high power, larger
  and not stated at 1.8 and 3.5 MHz and at low power, in place of the HackRF's known error margin;
  a disagreement above 3 dB, or an offset changing by more than 3 dB between levels on one band,
  stops the step and is a question. The leakage rewiring stays; the DG-503 may stay in line during
  it (protocols 0.2a, 0.3; the P-SEN-3 leakage instruction; radio-day checklist 2).
- 0105 item 6, second dated note (ON8ST, 2026-12-26): an SWR and power meter stays in line on the
  reserved bench between RF port 1 and the 60 dB attenuator (1 to 60 MHz, 200 W, in line
  continuously; calibration and accuracy not known yet), in 0.3's equipment and 0.2a's set-up. A
  one-time comparison before any step above 5 W records per band and level (for example 3.5 to 50
  MHz; 5, 25, 100 W, 100 W only as a high-power check) the meter's reading beside the HackRF's and
  the offset in dB. A cross-check only until ON8ST states the meter calibrated (a large
  disagreement, more than 3 dB unless ON8ST names another figure, stops the step and is a
  question; the HackRF's known error margin stays as decided); once calibrated the meter is the
  reference and the HackRF readings get the recorded correction. Bench condition and power rules
  unchanged, never above 100 W (protocols 0.2a, 0.3; radio-day checklist 2).
- 0105 item 6, dated note (ON8ST, 2026-12-26): on the reserved radio bench of the first radio
  phase the HackRF reading through the 60 dB attenuator replaces the external wattmeter, also for
  absolute power, without a separate calibration; ON8ST accepts its accuracy. With it the bench
  condition (protocols 0.2a): transmit when a step needs it without a separate go, at the least
  power it needs, up to 100 W only where high power is the measurement, never above 100 W; a
  changed set-up brings back TX only after measured values and an explicit go. Also that day, for
  the same bench: protocol 4 step 1's leakage (−90 dBm) is read once, unkeyed, with the HackRF
  directly at each port without the attenuator, run by the host, ON8ST rewiring, under hard
  preconditions and with no keying while it lasts (in place of the mini analyser named earlier
  that day; `analysis/operator-instruction-p-sen-3-leakage.md`),
  which counts as step 1's leakage, P-SEN-3 set from it as written (ON8ST's choice (A)), and the −43 dBc harmonic check runs on the HackRF after a sanity check
  (protocols 0.2a).
- 0152 (b) conditionally decided by ON8ST on 2026-12-26: if fw-m4's measured cut leaves less than
  10 % margin on the keyed second, (b1), 2 ms High Priority status while keyed beside a DUC
  stream, applies; basis the emulator count (a floor for the radio, not a radio measurement);
  HIS-14 and HIS-18 keep their radio check (gate review 293 N1). Applied only once the count
  measures the margin; no normative change now (Decision item 2, Applied 2026-12-26). Also
  decided that day: r1.0 ships with a spec 1.2 tag on spec/draft cut just before the PR, 0122–0152
  in its version note (`analysis/spec-1.2-version-note-draft.md`), the tag on ON8ST's separate go.
- 0152 accepted by ON8ST on 2026-12-25: (a) firmware cost work first, the spec unchanged and the
  tick's work kept; (b) as the named fallback if the cut leaves less than 10 % margin (b1 or b2
  then a new word from ON8ST, with gate review 293 N1's basis line); sub-choice (i): r1.0 ships
  with `ddc0_keyed_max` 0, T-B10-55's second half and T-B10-58 open for later. No requirement
  changes: B10.7 gains two informative sentences (item 1 of "DDC0 beside a DUC stream", the
  firmware note of "DUC I&Q bursts"); checklist and release notes.
- 0152 (proposed 2026-12-25, not applied): the keyed DUC stream at 192 ksps on the 64 MHz core
  (fw-m4's DUC FIFO rerun through openg7250: about 91 % of a keyed second before anything else,
  `gap_1029` +3 to +4 and an underflow). Already decided, no change: `ddc0_keyed_max` stays 0
  until the run shows 48 (0142), and port 1029's 2 ms bound holds keyed (0141). Options for the
  margin: (a) firmware cost work, recommended first; (b) status every 2 ms (b1) or 10 ms (b2)
  while keyed beside a DUC stream (0006 option 5B), the named fallback; (c) 128 MHz (0149 (b));
  sub-choice (i) r1.0 ships with `ddc0_keyed_max` 0, recommended, or (ii) waits for 48. Context
  updated the same day with fw-m4's split (6185106c): the core waits during a 1029 read (BDMA
  with polling; only `DucHeld` overlaps), about 630 ms a second bound to the bus and 360 to the
  core, so 128 MHz frees about 18 % (an estimate); the tick's work is kept.
- 0151 accepted by ON8ST on 2026-12-24 (PLAN 41 settled).
- 0151 (accepted 2026-12-24): MIT for everything in OpenG7250, documents, firmware, g7250ctl,
  reference model, test bench and HIS included; supersedes 0018 for this repository and the
  licence lines of 0019, 0026, 0027 and 0033 (dated notes there and in 0008 and 0024).
  Third-party code and quoted material keep their own licence; the backend contributed to
  AetherSDR stays GPL-3.0, as AetherSDR. Applied: the licence line of every spec header and of
  `register-map.yaml` (CC BY 4.0 to MIT), `LICENSE.md`, the root `LICENSES.md` and the MIT text
  in `LICENSE`. No requirement and no test changes.
- 0150 accepted by ON8ST on 2026-12-22 (proposal (a)).
- 0150 (accepted 2026-12-22, (a)): a simulated P-RF-3 in mode 0 for an emulator build (no
  build holds the threshold mode; `emu-keys` holds mode 1, 30 ms; T-A1-36, -37, -41, -49 need
  mode 0 to run against the firmware): (a) a fourth emulator test build with tb's mode-0 values,
  recommended; (b) mode 0 in place of mode 1 in `emu-keys` (T-A3-76, -80, -81 lose their
  guard-mode cases); (c) the rows stay with the reference model and the radio. Applied: Annex P
  "Emulator test builds" (four) and "Emulator threshold-mode keying build" (mode 0, `P_rf_off`
  1000 mW, `t_rf_off` 30 ms, tb's reference-model values), `analysis/m4-evidence.md` section 7,
  T-A1-36, -37, -41, -49.
- 0149 accepted by ON8ST on 2026-12-22 (proposal (a1)).
- 0149 (accepted 2026-12-22, (a1); applied in A3.10, B6.7, T-B6-09 and Annex X1 D36): the core clock for r1.0 (fw-m4's count of the DRDY
  service on fw/v2-m4 8b798c0d: at 64 MHz 550 µs a ms at 192 ksps, 110 % of A3.10's 500; 96 and
  48 fit; a floor on the radio): (a) 64 MHz, 96 ksps the highest rate without loss, with (a1) 192
  offered with counted losses or (a2) not offered; (b) PLL1 from the HSI to 128 MHz, after
  RM0468 and DS13311 are read and cited, with the supply current, the entry clock (F1-Q4) and
  emu's clock model to check; (c) code levers at 64 MHz; this session's reading (a1); fw's
  standing order (no clock code without ON8ST's word) named. Worded after gate review 252's N1:
  DL1's shed blocks are counted in `rx_late` with byte 30 bit [0] (fw 69daadda) and, per Table
  M-6, the skipped packets in `rx_lost` (confirmed by fw-m4 on 8b798c0d, with its two limits:
  counted only once a later edge is served, and up to 63 warm-up blocks uncounted at a reader
  stop); T-B6-09 under (a1) judges 192 by those marks.
- 0148 accepted by ON8ST on 2026-12-22 (proposal (c)).
- 0148 (accepted 2026-12-22): DDC0 waiting keyed below the DUC margin (fw-m4's
  "keyed 48", through openg7250): today a wait below 0145's 5 ms margin is an unintended loss
  (byte 30 bit [0], `rx_lost`), not reason 15; stopping the reader while DDC0 waits, the loss
  estimated as B11.7 allows, needs no decision; (a) no change; (b) a planned pause as reason 15;
  (c) a planned pause as a new reason 17. Applied: B10.7 item 1 (after one DDC0 packet period
  without a slot, a planned pause, reason 17 "I&Q not far enough ahead", until the DUC FIFO holds
  the 5 ms margin again, the unkey or the DUC stream's end; at its end the skip of the reason 15
  pause, at least one packet; fw-m4's wording),
  Table B8-3 (17 after 15, before 16 in the order), B4.8 `ddc0_keyed_max`, D35; T-B10-58,
  T-B6-09.
- 0147 accepted by ON8ST on 2026-12-21 (proposal (b)).
- 0147 (accepted 2026-12-21): a backstop when the radio stalls while keyed (the
  gate's KH1, to its cleared design): today a stall of the network handling while keyed ends only
  at the processor watchdog, about 2 s; (a) the safety executor, off the network handling, at
  `KEYED_TIMEOUT` + 20 ms after the last High Priority packet acted on takes PB14 low (drive and
  bias at VrefL, never called RF off), latches a stop of every PA DAC write until the ordered safe
  state, logs `restart: stop keyed-stall` and resets on A3.6's unexpected-stop path within 10 ms;
  no FPGA write, no SEND release, no relay move; (b) as (a) and also 20 ms after the last limits'
  safety tick; (c) a shorter watchdog while keyed; (d) a known limit; recommended (b), with
  `INTERNAL_ERROR` (class 2) `keyed-stall` raised at the start after the reset, not reason 2;
  rests on an open radio check (RF out at PB14 low; whether an MCU reset alone clears the FPGA's
  transmit enable). Applied: A3.6 "Stall while keyed" (both triggers), one sentence each in A3.10,
  B10.5 and the Table A3-2 note, A3.5 "Entry", Table B8-3 code 19 (`keyed-stall`); A3.9a item 1c
  notes that its means (bias at 0, PB14 low as the end of RF) rests on the same radio check, its
  text otherwise unchanged; new T-A3-82.
- 0060 and 0134 corrected (2026-12-20) after HIS 80 at his/next 4333c01a (gate review 187): the
  rate index is most likely byte 18 bits 7:6, not byte 23. Table P-1 P-RX-2: the per-rate field
  once named the rate index is frame byte 23 as captured (the same bytes; no set or tool output
  changes), an entry's rate is byte 18 bits 7:6; Annex P "Emulator DDC0 build": the simulated frame
  carries the index in byte 18 and, for the model's H3, in byte 23; P-TX-1: offset 19 the transmit
  word, now PROBABLE; `analysis/measurement-protocols.md` 1.3 follows.
- Table P-1 P-RX-2, part of the 0060 correction (tb and fw-m4): entries matched to the offered
  rates by byte 18 bits 7:6, exactly one per offered rate; two entries for one rate, or an offered
  rate with none, do not decode (48), a stored one is not held at start (2026-12-20).
- 0146 accepted by ON8ST on 2026-12-20 (proposal (a)).
- 0146 (accepted 2026-12-20): P-RX-2's byte 0 bit 2, most likely the FPGA's TX enable ([HIS]
  HIS 80, his/next 72c99f8b, gate review 186), MUST be 0 in every rate's entry: a set with it does
  not decode (48), a stored one is not held at start (DDC0 reason 2); a capture with it set is not
  used; every frame from P-RX-2 has it clear, checked again before each write, `INTERNAL_ERROR`
  if found set. Table P-1 P-RX-2, "P-RX-2 route", B6.1, A3.5; new T-A1-112.
- 0145 accepted by ON8ST on 2026-12-19 (proposal (c), N = 5 ms).
- 0145 (accepted 2026-12-19): keyed beside a DUC stream at a rate up to `ddc0_keyed_max`, DDC0
  takes a slot ahead of port 1029 only while the DUC FIFO holds at least 5 ms and within 0141's
  2 ms read bound, so DDC0 never causes a DUC underflow; a DDC0 loss while it waits is unintended
  (byte 30 bit [0], `rx_lost`). After the emulator's run on fw 3e99a61f (about 1.74 ms per DUC
  packet against one every 1.25 ms, the image's to fix) (B10.7 items 1 and 2; T-B10-55 second
  half, T-B10-56 note, new T-B10-58).
- 0144 accepted by ON8ST on 2026-12-16 (proposal (a)).
- 0144 (accepted 2026-12-16): a new DDC0 rate or frequency while armed or keyed takes effect at the
  next A3.6 safe state (the disarm, or an unkey that ends in it), since B6.1 forbids the
  configuration frame before; until then `STREAM_STATUS` DDC0 reason 16 "set-up waits for the safe
  state" (after 15 in the order of Table B8-3) and no DDC0 packet, a planned pause of B11.7 (B6.1,
  B6.5, B6.8, B11.7, Annex P; T-B10-55 sets its rates while disarmed; new T-B6-29).
- 0143 accepted by ON8ST on 2026-12-15 (proposal (a)).
- 0143 (accepted 2026-12-15): a DUC stream runs from the owner's first DUC packet that feeds the
  DUC and ends 25 ms after the last one, or at once when B10.7 "DDC0 beside a DUC stream" item 3
  applies or the owner changes; then High Priority is back to the 1 ms figure; a host that stops
  its stream SHOULD keep 10 ms until then (B2.3, B10.7, Annex X1 D35; T-B5-26).
- 0142 accepted by ON8ST on 2026-12-15 (proposal (a)).
- 0142 (accepted 2026-12-15): DDC0 and DUC0 share the network bus: keyed, DDC0 runs only up to
  the new record field `ddc0_keyed_max` (0 until an emulator run shows 48 ksps without loss) and
  pauses above it as a planned pause (reason 15); unkeyed, DDC0 has the bus first and DUC drops are
  no fault; 1029 may stay unread while DUC is discarded, and prefix-only while not armed; beside a
  DUC stream the High Priority figure is 10 ms; record version 1.2, 208 registers (B10.7, B2.3,
  B4, B8-3, B11.7, Table M-6, Annex X1 D35; T-B4-12, T-B5-20, T-B5-25, T-B10-55 to T-B10-57).
- 0141 accepted by ON8ST on 2026-12-15 (proposal (a)).
- 0141 (accepted 2026-12-15): port 1029 gets burst figures as 1027 has (0054): the radio takes two
  DUC I&Q packets back to back with no third within 2.5 ms and any sequence at least 1 ms apart;
  a host SHOULD send them at least 1 ms apart, at most two back to back (B10.7, Table B2-2,
  Annex X1 D34; T-B10-54).
- 0140 accepted by ON8ST on 2026-12-14 (proposal (a)).
- 0140 (accepted 2026-12-14): the fast-register, snapshot and wideband frame periods get 0139's
  tolerance on the wire: a mean ± 2 % over a window and a cap per gap of 15 ms (fast registers,
  keyed), 1.005 s (snapshot) and 55 ms (wideband, at sequence number 0, packets in order, no
  bound inside a frame); a drop under B11.7 is a counted loss; event pushes out of scope (B9.4,
  B6.10; T-B9-05, T-B6-21).
- 0139 accepted by ON8ST on 2026-12-13 (proposal (a)).
- 0139 (accepted 2026-12-13): the High Priority status period gets a tolerance on the wire: a
  mean over 100 keyed (100 ms ± 1 %) and 20 unkeyed (1 s ± 2 %) periodic gaps, a cap per gap of
  2 ms keyed and 55 ms unkeyed, the first keyed packet within 2 ms of the key; status packet only
  (B9.4; T-B9-01).
- 0138 accepted by ON8ST on 2026-12-13 (proposal (a)).
- 0138 (accepted 2026-12-13): a T3 set at or below T2 or T1 (`LIMIT_PA_TEMP`, tag 10) lowers them
  in force (T2 the lower of T2 and T3, T1 the lower of T1 and that T2; T4 unchanged; nothing
  stored); no floor; a host SHOULD NOT set T3 below ambient (Tables A3-2, B8-2, M-3; T-A3-03).
- 0137 accepted by ON8ST on 2026-12-12 (proposal (a)).
- 0137 (accepted 2026-12-12): P-SEN-2 gives each sensor's plausible range of raw words (low and
  high, low below high, else 48); Table A3-2's plausibility row judges missing, out of range and
  stuck on raw words against it (Tables P-1, P-4, A3-2; T-A1-105).
- 0136 accepted by ON8ST on 2026-12-12 (proposal (a)).
- 0136 (accepted 2026-12-12): within each band P-PWR-1's forward power must not fall as drive
  rises (a flat top allowed), else 48 and a stored set not held at start; the A3.4 rule 4 cap is
  the highest drive mapped at or below *L*, on a flat top at *L* its lowest drive (Table P-4,
  A3.4, T-A1-105).
- 0135 accepted by ON8ST on 2026-12-11 (proposal (a)).
- 0135 (accepted 2026-12-11): A1.10's authentication-failure limit is tracked for at least 16
  addresses, an address under status 34 is not evicted while it holds, and untracked addresses
  share one entry (5 failures within 10 s put every untracked address under 34 until 10 s pass
  without an untracked failure).
- 0134 accepted by ON8ST on 2026-12-10 (proposal (a)).
- 0134 (accepted 2026-12-10): an emulator-only DDC0 test build (`emu-ddc0`) under 0129's rules,
  with the bus permit and a simulated P-RX-2 frame from the cleared HIS 80, its transmit enable
  cleared, the emulator's identity checked in the bus path; its runs are emulator evidence for
  T-B11-05, -17 and -18 (Annex P "Emulator DDC0 build").
- 0133 accepted by ON8ST on 2026-12-09 (proposal (a)).
- 0133 (accepted 2026-12-09): the unasked record's 1 s limit tracks at least 4 destinations, a
  further one while all are within 1 s is left out (B4.4 item 2); the management channel's
  per-source limit tracks at least 16 sources, untracked sources sharing one 20 per second window
  (A1.10).
- 0132 accepted by ON8ST on 2026-12-09 (proposal (a)).
- 0132 (accepted 2026-12-09): no outgoing stream packet later than 100 ms after a stop, the start
  of a watchdog standby or another session end that stops the streams; discovery and management
  go on (B5.4 "Bound on the stop"; T-B6-14, T-B5-08).
- 0131 accepted by ON8ST on 2026-12-09 (proposal (a)).
- 0131 (accepted 2026-12-09): an RF off write that keeps failing at an unkey enters the fault
  state with `INTERNAL_ERROR`; the bias goes to 0 and PB14 low at once, ahead of RF gone; RF gone
  counts from there, then SEND and the relays as usual; the write stays owed and the transmit
  enable is never written meanwhile (A3.9a item 1c; Table B8-3 code 19; T-A3-80).
- 0130 accepted by ON8ST on 2026-12-09 (proposal (a)).
- 0130 (accepted 2026-12-09): `GET_STATS` gains `rx_lost` (DDC0 packets skipped by B11.7's loss
  rule) and `rx_late` (late sample-ready services); Table M-6 holds 48 names; B11.7 points to
  them; test T-B11-18.
- 0129 accepted by ON8ST on 2026-12-09 (proposal (a)).
- 0129 (accepted 2026-12-09): an emulator-only test build may key on simulated board values and
  HIS pin facts, guarded by the emulator's identity in the key path, a header mark and a start
  log line, never in `out/`, a release or a measurement build; its keyed emulator runs count for
  0109 item 1 only; drill F3's line is read as radio only (Annex P "Emulator keying build").
- 0105 addendum (ON8ST, 2026-12-07, "(1)"): a measurement build is shown by discovery byte 23
  non-zero and its start lines "measurement build: P-RF-2 ... P-RF-3 ..." and "measurement build:
  chain A bits ..." through `READ_LOG`, not by a version string ending in `-measure`, which no
  field carries (Annex P "Measurement build") (fw-m2's end-to-end check).
- 0128 accepted by ON8ST on 2026-12-06 (proposal (a)).
- 0128 (accepted 2026-12-06): in a measurement build, while the flag is set, the cap in force at
  50 MHz is the flag's cap, so that protocol 5 can measure P-PWR-2's 50 MHz maximum; 50 MHz keys
  only with its confirmed TX filter bit; the record, `GET_CONFIG` tag 8, C-3 and release builds
  keep 0 W until P-PWR-2 (Annex P "Measurement build"; protocol 5) (ctl's report).
- 0127 accepted by ON8ST on 2026-12-06 (proposal (a), both questions).
- 0127 (accepted 2026-12-06): `RF_PATH_TEST` in a measurement build gains a 5-byte form (T/R state 0
  only) that writes the ATU latches PD13, PG2 and PG5 unkeyed, for the latch checks of P-ATU-1 and
  P-ANT-1; no safe value is restored, so every arm gets `NOT_CALIBRATED` until the next start, and
  the bench removes the power before any keyed step. During a test state a passive probe (1 MΩ or
  more) may watch the rear SEND contact, with a pull-up (10 kΩ or more, 5 V or less) only if it
  shows nothing. Table A1-2, Annex M, A1.7, A3.6, A3.9b, Annex P "Measurement build"; T-A1-111 new;
  `analysis/measurement-protocols.md` 0.7 steps 5 and 6.
- 0126 accepted by ON8ST on 2026-12-06 (proposal (a)).
- 0126 (accepted 2026-12-06): a `SET_CONFIG` while armed or keyed that holds no item which drops
  the arm itself (C-3, a C-1 address or netmask change, a C-7 allow-list closing a connection of
  the arm holder or a keying client) is refused with status 50 and changes nothing; one with such
  an item drops the arm, then writes all its items. B2.3 "Flash work", the A1.9 list, T-A1-02;
  T-A1-110 new.
- 0125 accepted by ON8ST on 2026-12-06 (proposal (a)).
- 0125 (accepted 2026-12-06): a measurement build offers `RF_PATH_TEST` (0x0071), authenticated:
  one unkeyed test state of chain A and the T/R lines with the PA DAC held in reset, for protocol
  0.7; refused in a session, armed, keyed, updating or under the flag; ended after 2 s, at frame 0
  with T/R 0, or at any session, fault, reset or other request; logged. The TX path check judges
  PB14 and the bias DAC during it. Table A1-2, Annex M, Annex P, the Table A3-6b note, A1.7;
  `analysis/measurement-protocols.md` 0.7.
- 0124 accepted by ON8ST on 2026-12-06 (proposal (a)).
- 0124 (accepted 2026-12-06): in a measurement build with the flag set, the flag counts as `tx`
  bit 4 for the owner's DUC I&Q (bit 4 itself stays 0), the FIFO emptied when the flag clears;
  provisional P-TIM-2: underrun time the `KEYED_TIMEOUT` in force, FIFO capacity the unkeyed depth.
  B10.7, Annex P "Measurement build", Table P-1 P-TIM-2.
- 0123 accepted by ON8ST on 2026-12-06 (proposal (a)).
- 0123 (accepted 2026-12-06): a measurement build holds provisional RF-path values from the unkeyed
  relay checks (P-RF-1's placeholder with the confirmed TX filter bit per band; `t_settle` measured
  + 10 %; P-RF-3 mode 1, guard 98.75 ms − `t_settle`), and keys nothing until they are built in.
  Annex P "Measurement build"; `analysis/measurement-protocols.md` 0.1 step 0 and 0.7.
- 0122 accepted by ON8ST on 2026-12-06 (proposal (b)).
- 0122 (accepted 2026-12-06): P-ATU-1 is a board value, built into the firmware like P-ANT-1, never
  data of a set; a set entry for it gets 48 as a board id; tuned states stay in RAM (0103). Table
  P-1 (P-ATU-1), Table P-4's paragraph on values with no encoding.

## 1.1 — version 1.1, 2026-12-06 (tag `spec-v1.1`, tag object `9fb579a` on `ebe02c9`)

Decisions 0067–0121, all accepted by ON8ST between 2026-11-22 and 2026-12-05, the editorial
changes and the tools below. Tagged on 2026-12-06 on ON8ST's go.

- 0067, 0068, 0069, 0070 and 0071 accepted by ON8ST on 2026-11-22, as they stand at `f3c15c1`.
- The 0067 addenda (log words; full store, status 64) and the 0068 addendum (build readings)
  accepted by ON8ST on 2026-11-22.
- The 0069 addendum (start check) accepted by ON8ST on 2026-11-22, as it stands at `78aa233`.
- 0072 (C-3 limits that may be lost) accepted in principle by ON8ST on 2026-11-22, held, and
  accepted in full on 2026-11-23 (reading (b), points A to I, option (i)).
- 0079 accepted by ON8ST on 2026-11-23 (option (a)).
- 0080 accepted by ON8ST on 2026-11-23 (with the counter `mg_auth_required`).
- 0081 accepted by ON8ST on 2026-11-24 ("Beperk de 55"; reading (a), 2026-11-25).
- 0082 accepted by ON8ST on 2026-11-25 (the proposal as written).
- 0083 accepted by ON8ST on 2026-11-27 (proposal (a)).
- 0084 accepted by ON8ST on 2026-12-05 (proposal (a)).
- 0085 accepted by ON8ST on 2026-12-05 (proposal (a)).
- 0086 accepted by ON8ST on 2026-12-05 (proposal (a)).
- 0087 accepted by ON8ST on 2026-12-05 (proposal (a)).
- 0088 accepted by ON8ST on 2026-12-05 (proposal (a)).
- 0089 accepted by ON8ST on 2026-12-05 (proposal (a), as amended).
- 0090 accepted by ON8ST on 2026-12-05 (proposal (a)).
- 0091 accepted by ON8ST on 2026-12-05 (proposal (a)).
- 0092 accepted by ON8ST on 2026-12-05 (proposal (a)).
- 0093 accepted by ON8ST on 2026-12-05 (proposal (a)).
- 0094 accepted by ON8ST on 2026-12-05 (proposal (b)).
- 0095 accepted by ON8ST on 2026-12-05 (proposal (a)).
- 0096 accepted by ON8ST on 2026-12-05 (proposal (a)).
- 0097 accepted by ON8ST on 2026-12-05 (proposal (a)).
- 0098 accepted by ON8ST on 2026-12-05 (proposal (a)).
- 0099 accepted by ON8ST on 2026-12-05 (proposal (a)).
- 0100 accepted by ON8ST on 2026-12-05 (proposal (a)).
- 0101 accepted by ON8ST on 2026-12-05 (proposal (a)).
- 0102 accepted by ON8ST on 2026-12-05 (proposal (a)).
- 0103 accepted by ON8ST on 2026-12-05 (proposal (a)).
- 0104 accepted by ON8ST on 2026-12-05 (proposal (a), as amended).
- 0105 accepted by ON8ST on 2026-12-05 (proposal (a)).
- 0106 accepted by ON8ST on 2026-12-05 (proposal (a)).
- 0107 accepted by ON8ST on 2026-12-05 (proposal (a), as amended).
- 0108 accepted by ON8ST on 2026-12-05 (proposal (a)).
- 0109 accepted by ON8ST on 2026-12-05 (proposal (a)).
- 0110 accepted by ON8ST on 2026-12-05 (proposal (a)).
- 0111 accepted by ON8ST on 2026-12-05 (proposal (a)).
- 0112 accepted by ON8ST on 2026-12-05 (proposal (a)).
- 0113 accepted by ON8ST on 2026-12-05 (proposal (c)).
- 0114 accepted by ON8ST on 2026-12-05 (proposal (b)).
- 0115 accepted by ON8ST on 2026-12-05 (proposal (a)).
- The 14 emulator tests of the coverage audit accepted by ON8ST on 2026-12-05, as T-A3-69 to T-A3-77 and T-B10-49 to T-B10-53 (ON8ST, 2026-12-05, "accept every proposed decision as the answer sheet recommends", relayed by the openg7250 session).
- 0116 accepted by ON8ST on 2026-12-05 (proposal (a)).
- 0117 accepted by ON8ST on 2026-12-05 (proposal (a)).
- 0118 accepted by ON8ST on 2026-12-05 (proposal (a)).
- 0119 accepted by ON8ST on 2026-12-05 (proposal (a)).
- 0120 accepted by ON8ST on 2026-12-05 (proposal (a)).
- 0121 accepted by ON8ST on 2026-12-05 (proposal (a)).
- 0073, 0074, 0075, 0076, 0077, 0078 accepted by ON8ST on 2026-11-22.

- 0121 (accepted 2026-12-05): a Set IP is applied and logged at once, but stored at most once per 60 s, the newest address written when the 60 s have passed; a reset inside them starts with the last stored address. B3.9, A1.6 C-1; T-B3-36.
- 0120 (accepted 2026-12-05): at every start each stored calibration entry is checked as a write would be now; failing entries count as not held and are logged, the rest are used, and the stored set is kept unchanged. A1.12 item 2, A1.7; T-A1-108.
- 0119 (accepted 2026-12-05): a set value is checked against a rule joining it to a board value of the build (P-SEN-3's threshold at or below `P_rf_off`, in P-RF-3 mode 0 only): 48 at the write while the build holds P-RF-3, not held at start. A1.12 items 1 and 3, Table P-1 P-SEN-3; T-A1-107.
- 0118 (accepted 2026-12-05): a `LIMIT_FWD_POWER` write is looser only above the loosest band's persistent value; the limit in force stays per band; the answer shows the band of DUC0's frequency. A3.4 rule 2, Table B8-2; T-A3-03, T-B8-20; T-A3-78.
- 0117 (accepted 2026-12-05): when the CH394 gives no usable MAC address (all zeros, all ones, a group address), the radio uses a locally administered unicast address derived from the MCU's unique id, stable per unit and build, and logs it. B3.6, discovery reply bytes 5–10, A1.7, P-NET-2; T-B3-35.
- 0116 (accepted 2026-12-05): in P-RF-3's threshold mode, `t_rf_off` is the measured bound on the RF decay to `P_rf_off`; it bounds the wait of A3.9a item 3 and enters the 98.75 ms check, while RF still counts as gone only below `P_rf_off`. Table P-1 (P-RF-3), A3.9a item 3; protocol 4 step 5.
- 0115 (accepted 2026-12-05): r1.0 includes the run-time TX path, so record `tx` bit 4 comes from the stored calibration set (A1.12 item 3), and r1.0 is released only once M4 is closed (0036, 0109). No spec text.
- 0114 (accepted 2026-12-05): r1.0 does not include the streaming installer; a foreign `UPDATE_BEGIN` gets 56 whatever F1 shows, and the return to stock goes through the controller. A1.8a item 3 ("Gate") names it; the installer stays specified for a later release.
- 0113 (accepted 2026-12-05): on the radio day, in the keyed stage only, each test that holds PTT without its own I&Q declares its feed (quiet, zero or its own), logged in its result. A bench rule; no spec text.
- 0112 (accepted 2026-12-05): a measurement build takes its bias while keyed from P-PWR-5 in the stored calibration set, also when the set is incomplete. Annex P "Measurement build"; T-A1-106 new.
- 0111 (accepted 2026-12-05): while the radio uses a link-local address, every source counts as inside its own subnet. B11.15, A1.10, A1.6 C-7; T-B11-12, T-A1-12 extended.
- 0110 (accepted 2026-12-05): the radio-wide stream reason order is 10, 8, 9, so on a link below 100 Mbit/s every `STREAM_STATUS` byte reads 8. Table B8-3, B5.8; T-B5-12 extended.
- 0109 (accepted 2026-12-05): M4 closes by an ON8ST decision on a fixed list of evidence (model and emulator; radio checks with dummy loads after `tx` bit 4 and 0093; what was not shown). Design note §6 M4 row; no spec or test changes.
- 0108 (accepted 2026-12-05): a stop packet stops the session and changes nothing else; a restart by the same host uses the receive state in force before it. B5.4, Table B7-2 note; T-B5-24 new.
- 0107 (accepted 2026-12-05): `WARN` hysteresis; a reset clears no inhibit; a trip counts when its action takes effect; one sample over T3 and T4 is one trip. Table A3-2, Table B8-2 `TRIP_COUNT` and `LIMIT_STATUS`; T-B8-13 extended; T-A3-68 new.
- 0106 (accepted 2026-12-05): the encodings of Table P-4 are in force; P-RF-1, P-RF-4, P-RF-5, P-ANT-1 and P-ATU-1 wait for the HIS; T-A1-105 new.
- 0105 (accepted 2026-12-05): keyed calibration steps run only with a measurement build: an operator's flag in RAM (`SET_MEASUREMENT_FLAG` 0x0070), a cap from 5 W, provisional limits, bench conditions; `tx` bit 4 unchanged. Annex P, A1.12 item 3, B10.2 item 3, Tables A1-2 and M-1; T-A1-104 new.
- 0104 (accepted 2026-12-05): a store map shipped with each build for the bench, and a log line for every compaction with its cause (six causes). A1.6 "Store writes"; T-A1-86 and T-A1-92 extended.
- 0103 (accepted 2026-12-05): tuned ATU states kept in RAM only, one per `tx_band` entry and antenna. A3.9b item 7, A3.6, A3.9 (ATU memory recall: no case of its own in this version); T-A3-25 rewritten; T-A3-67 new.
- 0102 (accepted 2026-12-05): a new Annex P entry P-SEN-6, the conversion of the PA temperature and current sensors, in the freeze rule. Table P-1, freeze rule, Table B8-1 group 3; T-B9-07 new.
- 0101 (accepted 2026-12-05): once P-RF-4 is set, byte 1443 is honoured to the nearest step; `RX_PREAMP` and `FRONTEND_STATE` in group 6. Table B7-2, Tables B8-1 and B8-2, Table P-1 P-RF-4; T-B8-24 new.
- 0100 (accepted 2026-12-05): `ATU_MODE` 0x0402 switches the ATU in or out on level 1, `NOT_CALIBRATED` until P-ATU-1, bypass by default. Table B8-2, A3.9b item 7, Table P-1 P-ATU-1; T-B8-23 new.
- 0099 (accepted 2026-12-05): `ANT_SELECT` 0x0501 selects the antenna on level 1, `READ_ONLY` until P-ANT-1. Table B8-2, B8.3, B4.8 `antennas`, Table P-1 P-ANT-1; T-B8-22 new.
- 0098 (accepted 2026-12-05): `GET_SENSORS_RAW` 0x0063, the raw sensor words over the management channel, no session or authentication needed. Table A1-2, Table M-1, B9.5; T-A1-103 new.
- 0097 (accepted 2026-12-05): the safety core uses the P-SEN-1 constants through the [P2] Appendix A formula, as a host does. B9.3, Table P-1 P-SEN-1.
- 0096 (accepted 2026-12-05): the freeze rule names P-SEN-1 to P-SEN-4; P-SEN-5 stays pending for level 2. Annex P freeze rule (A1.12 item 3 follows it).
- 0095 (accepted 2026-12-05): the encodings of P-SEN-1 and P-PWR-2 (Annex P Tables P-2 and P-3) are in force; Table M-5 note; record `telemetry`: `SENSOR_VALID` bits 0, 1 and 3 follow the record's constants, P-SEN-2 no longer cited as a calibration; T-A1-102 new.
- 0094 (accepted 2026-12-05): Table P-1 marks each value unit or board; board values are fixed in the spec and the build and never written over the network; S2 and T3 are held by the build. Annex P, A1.12 item 3, A3.4 rule 1, A1.6 "Lost", Tables M-1 and M-3; T-A1-64, T-A1-87, T-A1-96 reworded.
- 0093 (accepted 2026-12-05): the first key on the radio needs P-SYS-1 shown or a mitigation decided; a gate for M4, not a calibration entry. Table P-1 P-SYS-1, Annex P "Tests", design note §6 M4 row.
- 0092 (accepted 2026-12-05): M3 closes by an ON8ST decision on a fixed list of evidence. B10 first paragraph, design note §6 M3 row; no test changes.
- 0091 (accepted 2026-12-05): while unkeyed, a supply below the lower `UNKEY` value holds the inhibit. Table A3-2 supply row, Table B8-2 `LIMIT_INHIBIT`; T-B8-14 extended.
- 0090 (accepted 2026-12-05): sensor plausibility judged once `tx` bit 4 = 1: missing and out of range at every read, stuck only where a change is expected. Table A3-2, Table P-1 P-SEN-2; T-A3-66 new.
- 0089 (accepted 2026-12-05): no separate start-up self-test in this version; a cause found at start takes the code of the check that finds it; code 18 reserved; code 19 for flash work that fails and for a consistency check that does not stop. A3.5, Table B8-3; T-A3-65 new.
- 0088 (accepted 2026-12-05): the arm opens nothing; the bias and chain A leave their safe levels only in the key sequence; the TX path check runs whenever unkeyed, armed or not. A3.6b, A3.9a item 4, B10.9; T-A3-21, T-A3-61, T-B10-13 changed.
- 0087 (accepted 2026-12-05): once P-PWR-2 gives P50, the 50 MHz AM field is 25 W, or P50 / 4 if lower. B4.8 `tx_band`, Table P-1 P-PWR-2. T-A1-28 changes only when P-PWR-2 is set.
- 0086 (accepted 2026-12-05): one drive path for every TX source (PTT with DUC I&Q, CWX, KEY); the tune cycle uses the tune power. B10.8, A3.4c, A3.9a item 6 wording; T-B10-48 new.
- 0085 (accepted 2026-12-05): once P-PWR-1 is set, the drive is capped at the key, before RF, at the drive that maps to *L* for the band; the closed loop stays as the backstop. A3.4 rule 4, Table P-1 P-PWR-1; T-A3-64 new.
- 0084 (accepted 2026-12-05): a `tx_band` entry whose limit in force is 0 W is not a transmit range in force: no key, a retune into it unkeys (reason 4, `LIMIT_TX_FREQ`), `ATU_TUNE` `NOT_KEYABLE`. A1.6 C-6, A3.1a, Table A3-2; T-A1-28, T-A1-87, T-A3-16, T-B8-16, T-B10-12 extended; T-A3-63 new.
- 0067 (accepted 2026-11-22; testbench finding SF-31): what an image of this firmware must be. A1.8
  "Image check" (record, slot, length, own integrity check, entry point and stack pointer,
  every word readable; layout the firmware's), "`UPDATE_VERIFY`" (hash, then image check,
  then record–header agreement, each 55), "Boot-stage refusals", "Integrity in `IDENTIFY`"
  (tag 9: none, good, bad, and when each is judged) and "Packages that are not a runnable
  image". A1.5 integrity bullet, Table A1-3 status 55, Table M-2 tag 9. Tests T-A1-88,
  T-A1-89, T-A1-90.
- 0067, testbench points before acceptance: Context states the contract only, with no pointer
  into firmware documents; "Blocks sent again" (a block sent again with a new request id
  replaces the received data); slots named `A` or `B` in log lines, with the check names;
  `ROLLBACK` to a slot whose trial failed is accepted (tag 9 = 1) and starts a trial.
- Annex P, P-SYS-9: the persist block is stated as a firmware-chosen range of AXI SRAM
  (currently 0x2401FF80–0x2401FFFF, as [HIS] `069ea0b` names it), without a pointer into the
  firmware documents; its radio check is the spec's own test T-A3-60.
- 0067 (bench question on T-A1-88): the image check is judged over the length the image record
  gives; an intact image with bytes appended is refused with `header`, not `integrity`.
- 0068 (accepted 2026-11-22; bench question on T-A1-34, firmware input): the log ring is kept over a reset
  without power loss, each entry with a check word, sequence numbers continuing; the reason
  is logged before every commanded reset; a start entry `start after <cause>: log kept|lost`
  and the boot-stage lines follow each start. Survival through the stage before the boot
  stage is part of P-SYS-9; P-SYS-2 keeps the reset cause only. A1.7, P-SYS-2, P-SYS-9;
  T-A1-34 rewritten, T-A1-91 new.
- 0068, firmware questions: the boot stage writes the start entry and its own lines; the cause
  is named from the reset flags (order watchdog, software, power-on, brown-out, pin; `unknown`
  only with no flag), read once and cleared; tag 17 values; P-SYS-2 is only whether the flags
  are trustworthy on this radio.
- 0069 (accepted 2026-11-22; emulator flash-model finding): a request does at most one sector erase and
  programs at most one sector; its reply comes within `t_flash_reply` = 15 s; a host keeps
  retransmitting such requests every 500 ms for at least 16 s. A1.4, B2.3; T-B5-22 and
  T-A1-85 extended.
- 0069, firmware question: a request that ends in a commanded reset may do up to two sector
  erases after its reply and before the reset (reset within 17 s of the reply); `FACTORY_RESET`
  erases the old secret from both store sectors this way.
- 0069: `CHANGE_SECRET` writes the new secret by a compaction before its reply; the stale
  sector with the old secret is erased by the next compaction or by a start check (the
  non-live sector erased once, logged, if it holds a secret other than the live one). A1.10 "The old secret in flash"; T-A1-92 new.
- 0070 (accepted 2026-11-22; g7250ctl Q5): A1.1a says what `g7250ctl` must do against the reference model
  (every command, and its host-side behaviour tested) instead of passing the radio's tests.
- 0071 (accepted 2026-11-22; g7250ctl Q6): the package file, Table M-4 header followed by the image;
  name, writer and host checks (Annex M "Package file"). Test T-A1-93 new. Released builds
  carry a version not used before; development builds are told apart by the image's SHA-256.
- 0067 addendum (accepted 2026-11-22; firmware question): a failed `UPDATE_VERIFY` names `missing-blocks`
  or `unreadable` before `hash`. A1.8 "Log names"; T-A1-88 has a `missing-blocks` case.
- 0067 addendum (accepted 2026-11-22; firmware question): a full store during a transfer. New status 64
  (room made, nothing taken, send the block again with a new request id); the transfer goes on;
  55 still discards it; a verify makes room and completes. Table A1-3, A1.8; T-A1-88.
- 0068 addendum (accepted 2026-11-22; firmware build readings): power loss means a power-on or
  brown-out flag, or no flag at all, for the log and the counters; P-SYS-2's check shows that
  every reset without power loss sets a flag, before P-SYS-9 is set; oldest entry failing means
  log lost; the `ROLLBACK` line is logged last before the reset; fallback line `boot: fallback
  to slot <s> (active slot refused, no trial)`. A1.7, A1.8, A3.5, P-SYS-2; T-A1-90, T-A1-91.
- 0069 addendum (accepted 2026-11-22; firmware readings): after a fall-back the start check erases the
  sector with the failed newer generation (meant); the start check also erases a non-live
  sector holding data it cannot place in a complete record, so no part of an old secret
  survives the next start. A1.10; T-A1-92. The start check runs only with a live generation;
  the drill F1 checks that a second start erases nothing in sector 6 (P-SYS-5). "Complete
  generation": a readable commit word, or the first generation with at least one checked
  record of a closed list (secret, configuration, calibration); an erased sector never qualifies;
  only the start check is limited (other start writes compact as A1.6 says); the erase of the
  lost sector after the owner's first `SET_CONFIG` is an accepted consequence; a first generation
  is recognised by having no commit word (a double fault accepted).
- 0073 (accepted 2026-11-22; firmware question): time over flash work. Uptime and every limit
  counted on it include flash work (within 1 ms per request); the trial's 60 s, the
  first-secret window, the 10-minute abandonment, the write-session idle time and the
  stored-reply time act within 100 ms after they fall due, or after the flash work they fall
  due in, before queued management requests; a confirmation write started before 60 s counts;
  the P2 watchdog is not on the list. B2.3 "time over flash work", A1.8, A1.10; T-B5-22,
  T-A1-16 extended, T-A1-94 new.
- 0074 (accepted 2026-11-22; g7250ctl runs M1 to M4): `UPDATE_ABORT` with no update state gets 0,
  restart needed 0 (also in the installer before its first erase); write failure clarified;
  `GET_CONFIG` leaves out tags 9 and 10 before S2 and T3; `GET_CALIBRATION` with no set is
  37 bytes; Table M-6 names the 45 counters `GET_STATS` lists first, every place that requires
  a count names its counter (B10.7 and B11.1: one total, the source or reason in the log);
  `READ_LOG` flag bit 1; opening and ending the write session; an address change ends it; host
  rule for requests that end in a reset. A1.4, A1.7, A1.8, A1.8a, A1.10, Tables M-1, M-3, M-6;
  T-A1-15, T-A1-62, T-A1-80, T-A1-85, T-A1-93 extended, T-A1-95 to T-A1-98 new.
- 0075 (accepted 2026-11-22; firmware question): unexpected stop of the firmware. On a processor
  fault or the firmware's own stop, the RF control pins go to their safe levels within 20 µs,
  a log line follows where it can, and a reset within 10 ms; during flash work the 20 µs count
  from when the flash answers again. At the next start, a software reset without a reason line
  of A1.7 counts as an unexpected stop (`WDT_RESET_AT_START`, class 1). In force before the
  first build that can arm TX. A3.6, A3.5, A1.7; HIS-21; T-A3-62 new.
- 0076 (accepted as text 2026-11-22; emulator finding): radio drill F3 and P-SYS-10, whether the
  store reads a double-ECC word without a fault or reset on the radio. Kept RAM at power-on,
  200 power cuts in store writes, the bus fault of 0075. The drill runs only with its own go
  from ON8ST. Open: whether a second program of a flash word gives a double ECC error, to be
  settled from RM0468 (not read). Annex P; T-A1-87, T-A3-62.
- 0077 (accepted 2026-11-22; installer and testbench questions on A1.8a item 3): the write session
  continues in the installer and `END_WRITE_SESSION` is answered there; the idle time does not
  run during the holder's own request (in the installer and in this firmware; the one exception
  to 0073); power lost with every sector written may leave an unchecked stock image; from the
  first erase `IDENTIFY` reports no secret and no window, and `SET_FIRST_SECRET` gets 36.
  A1.8a item 3, A1.10, B2.3; T-A1-60, T-A1-15 extended.
- 0083 (accepted 2026-11-27; a test-bench question): after a DHCPDECLINE the first DHCPDISCOVER
  goes no earlier than 10 s ([RFC2131] 3.1 item 5) and no later than 12 s after it, or within
  2 s of the end of the link-local probe if that is later; then the back-off of A1.11. A1.11
  "Conflict on a DHCP or static address"; T-A1-73 extended.
- 0082 (accepted 2026-11-25; a firmware question): a running `SET_CONFIG` into DHCP mode is no
  address change in itself. From link-local the radio keeps the address and DHCP runs by
  borrows; from a static address it keeps it for at most 6 s of DHCP attempts by borrows (source
  the static address, `ciaddr` 0, BROADCAST), then a lease or a link-local address with the
  probe, each an address change; a lease with the same address and netmask changes nothing;
  DHCP set again in DHCP mode changes nothing. A1.11; T-A1-100 new.
- 0081 (accepted 2026-11-24 and 2026-11-25; the emulator's hung-erase run): on the single flash
  bank a fetch waits while the bank is erased or programmed, so the 55 within 15 s holds only for
  flash work that ends with an error flag or within its bound; a late end, after the give-up, is
  answered with 55 within 0.5 s of its end; flash work that never ends takes the stall path (a
  watchdog reset, no reply, store and boot record as before, `WDT_RESET_AT_START`). No firmware
  change. A1.4, B2.3; T-A1-85, T-A1-15, T-A1-16, T-A1-94.
- 0080 (accepted 2026-11-23; g7250ctl's reference-model run): an authenticated command without an
  HMAC trailer, or with no secret set, gets 32 and is not executed; 33 only with a secret set (in
  the installer, the secret kept in RAM); a 32 is no authentication failure (not toward 34, no
  challenge used, no session refresh) and is counted in `mg_auth_required` (Table M-6, 46 names).
  A1.10, A1.9 step 3, A1.4 "Requests that end in a reset", Table M-6; T-A1-99 new.
- 0079 (accepted 2026-11-23; firmware questions while fixing T-A1-28): the built-in power limit
  at 50 MHz is 0 W until P-PWR-2, so the record and `GET_CONFIG` carry 0 there and a C-3 limit
  above 0 gets 49; the `SET_CONFIG` reply gives the items as `GET_CONFIG` does (tags 9 and 10
  only with S2 and T3 in the calibration set). A1.6 C-3, A3.4c, B4.8 `tx_band`, Table M-1;
  T-A1-28, T-A1-96 extended. Table A3-2, Forward-power row: 0 W at 50 MHz until P-PWR-2 (ON8ST,
  2026-11-23).
- 0072 (accepted 2026-11-23; a C-3 limit with no readable record): a lost tightening never
  comes back as a looser limit. A C-3 write always compacts into a new generation; the
  generation number is kept in two places; a failed newer generation counts and gives the
  stricter values; a C-3 state record keeps the judgment before a newer uncommitted sector is
  erased; C-3 that cannot be read is lost, TX closed on every band until a `SET_CONFIG` of
  every C-3 item (48 for a partial one while lost). A1.6 C-3 and "Store writes", Table A1-4,
  A1.8a item 9; T-A1-86, T-A1-87, T-A1-92, T-A1-39, T-A3-47 extended; the 0069 addendum's
  accepted consequence narrowed to a `SET_CONFIG` with no C-3 item.
- 0078 (accepted 2026-11-22; testbench questions on 0073 to 0077): the evidence of a commanded
  reset is a commanded-reset word in kept RAM, set last on every commanded-reset path, cleared by
  the fault handler and, at every start, by the boot stage; it names the reason line's sequence
  number. Closes a hole of 0075 (a run that leaves nothing in the ring read as a commanded reset).
  A read of kept RAM at start never stops the start. Test timings so that the limits fall due
  during the flash work (T-A1-94, T-A1-15, T-A1-60). Counters: when they start at 0,
  `reset_unknown`, counting in `drop_<port>` too, `cap_rate_drop` row reworded, the definition of
  a gap. A1.7, A3.6, B11.1, B11.6, Table M-6, P-SYS-9; T-A1-95, T-A3-62 and T-B11-04 extended.
- Lint L6 counts a test id as defined only in a table row whose first cell is the id, so that
  a row may cite another test; a second definition is still a finding (542 ids, as before).

### Editorial changes and tools since 1.0

Clarifications that change no decision, each with its commit on `spec/draft`:

- B2.3 "Flash work that fails", T-A1-85: RX goes on after a failed flash write, except in the
  update state of A1.8, which wins (`68c0ff5`).
- T-A1-101 new: a stored static C-1 configuration is in force after a power cycle, a `RESTART`
  and a watchdog reset (`cab14fe`).
- B6.11: the microphone byte of `STREAM_STATUS` reads only 10, 9, 8 or 2; [P2] has no host enable
  for it (`7ba936d`).
- Table P-1, P-RX-2 encoding: every field MSB first; the rate index is byte 23 of the captured
  frame, not a bit of `ddc_rates` (`8da4764`).
- T-A1-58 runs with the F1 gate simulated as open; with it closed the foreign `UPDATE_BEGIN`
  gets 56 (`ef736e5`).
- B4.8 `status_fill`: a bit means the field carries data, calibrated or not (`e0b6df3`).
- Table B9-1 byte 5: the ADC0 overload bit is 0 while the firmware does not read it (`d0ee54d`).
- B10.5a: the first element of a CW transmission is the key and keeps its full mark; the
  transmission starts later by the key sequence (`41325c5`).
- Table B8-2 `TX_STATE` bit 0: keyed for the whole continuous transmission of A3.4d, the hang
  delay included, not per element (`b1b8b62`).
- PA temperature thresholds read "at or above" throughout: `LIMIT_INHIBIT`, Table B8-3,
  T-A3-12, T-A3-31, T-B8-13 (`7a62517`).
- B11.6a: the packet that resynchronises is not one of the three that engage numbered mode; a
  key waiting under A3.9a item 3 counts as keyed for a release (`1d1da6b`).
- A3.1b: a DUC0 outside every transmit range while unkeyed moves no relay (`022ce25`).
- B3.8: how a host rounds the phase word is its choice; every check uses the frequency the word
  gives (`071057f`).
- B2.3 "High Priority bursts": a firmware note (read port 1027 at least every 2 ms) and a host
  note (keep packets within the 0054 figures) (`cd8acde`).
- B5.6: a C&C packet the G7250 discards (too short, or stale in numbered mode) does not feed the
  watchdog (`a4f30fc`).
- B7: an ignored field is no RF-path change; T-A3-10, T-A3-49 and T-A3-55 follow (`ef61499`).
- A3.1b: the TX low-pass filter's MAY never overrides the TX path check (`8012cf2`).
- T-A3-21: the A3.6 relay set at a stop, standby, link loss or takeover is its TX-side part
  (`174e2f9`).
- B2.3: reads, DHCP and DUC I&Q are not flash work; T-B5-23 new, the burst cases under load
  (`c98f5c2`).
- Table B8-2 `LIMIT_SWR`, `LIMIT_PA_TEMP`: read 0 until S2 (T3) is known; T-A3-03 follows
  (`d619a19`).
- A3.6: lockups include a fault raised with FAULTMASK set; T-A3-62 follows (`ae417cd`).
- B10.6 DUC0 rate and bits: `STREAM_STATUS` reasons 3 and 4; T-B10-10 follows (`1e52198`).
- A3.9b item 1, T-B8-16: an `ATU_TUNE` in fault gets `NOT_ARMED` (`ecca1e4`).
- Test rows cite their sections: 76 rows that named no section now cite the 34 sections that
  `analysis/coverage-audit-m1-m5.md` section 2 assigns them to; no test changes what it judges
  (`befde40`).
- B4.8 `regmap_groups` bit 6: 1 once P-RF-4 is set, as 0101 point 2 and Table B8-1 group 6 say;
  the acceptance build left the record row at "0 in this version" (2026-12-05).
- B3.9 Set IP: the discovery rate limit (B3.2, B11.14) limits only the Discovery reply to a Set IP;
  the Set IP itself is applied whatever the load, as "no preconditions" says (2026-12-05).
- Table B8-3, stream reasons: the order ranks only the reasons that apply to a stream; each
  General-packet refusal applies to the streams its section names, so the wideband byte takes none
  (2026-12-05).
- B3.9: 0121's write after the 60 s is flash work the radio starts on its own (B2.3), so it waits
  while a P2 session runs; a C-1 change by `SET_CONFIG` or the C-4 fallback cancels it (2026-12-05).
- Table P-4, P-RF-3: `P_rf_off` is above 0 in mode 0 and `t_rf_off` above 0 in both modes; such a
  value gets 48 (fw-m2's review) (2026-12-05).
- Table P-4, P-SEN-6: a linear law's scale is not 0; such a value gets 48 (fw review L5)
  (2026-12-05).
- Table P-4: the P-SEN-6 row, the encoding of 0102 point 4 (accepted 2026-12-05), which the
  acceptance build left out; the count, the point limits and the linear interpolation follow
  P-SEN-2 and P-PWR-1 (2026-12-05).
- A1.12 item 1: a value of a parameter that Annex P does not yet encode does not decode, whatever
  its bytes, and gets 48 with the whole set; it is never stored as opaque data (the reading of
  `analysis/m5-skips-fw-de0c2e0.md`, made explicit) (2026-12-05).
- Table P-1, P-SEN-3: the shortest CW element gap where the check runs is a consequence of
  `t_blank` and the read period, stated for hosts, and adds no condition; the check starts
  `t_blank` after each element in every gap (A3.9a item 6) (2026-12-05).
- T-B6-28: the generator on one antenna port and a dummy load on the other, under the
  signal-generator rule of [HIS] HIS 90; it said a dummy load on both ports (2026-12-01).
- Part B Sources: 0020 and 0022 are no longer marked "proposed"; both are accepted (2026-12-01).
- Test rows cite a section: the 180 rows (108 in parts A and B, 72 in part C) that still named
  none now cite their chapter, the one the test id names (for example T-B3-18 "(B3)"); no test
  changes what it judges (2026-12-01).

Tools: `tools/trace.py` lists a decision whose status is "proposed" as "proposed, not applied"
instead of failing it as untraced (`75a35d4`); `tools/spec_lint.py` (L1, L3) and `tools/trace.py`
check every four-digit decision number, not only those below 0100 (`bb0160b`). `tools/spec_lint.py` L11: every test row cites at least one section, table or
annex; L12: every address of `spec/register-map.yaml` appears in B8's text, and every 4-digit
address B8 names outside Table B8-1 falls in a register of the YAML (0xFFFF, padding, excepted)
(2026-12-01).


## 1.0 — version 1.0, 2026-11-21 (tag `spec-v1.0`)

- Accepted by ON8ST on 2026-11-21. Contains every change listed under "After rc7" below;
  decisions 0001–0066 are all accepted.
- Headers of `network-interface.md`, part C and the AetherSDR annex set to version 1.0.
- What still needs the radio is listed in Annex P (Table P-1) with a safe placeholder per
  value; the radio checks are in HIS 90 and in T-B6-28.

## After rc7 (2026-11-20)

- HIS cleared (gate review 2) and read at `2a38b7f`; answer status per question in
  `open-questions-his.md`; impact in `analysis/his-2a38b7f-impact.md`; source key [HIS].
- 0027: the test bench is `testbench/` in the umbrella repository.
- 0028: first install once through the vendor path on the controller; return to stock by a
  one-way streaming installer over the network (status 60 added); no retained stock image,
  `RETURN_TO_STOCK` and `ENTER_VENDOR_RECOVERY` reserved (status 56); own updates in two slots
  behind a boot stage of our own; FPGA never touched. A1.1a, A1.5, A1.8, A1.8a, Tables A1-2 and
  A1-3, T-A1-08, T-A1-52 to T-A1-59 rewritten, T-A1-60 added.

- 0029–0032: headless power and quiet idle; local PTT/KEY not used in v1.0; no audio in v1.0;
  own ATU control with bypass and write reject reason 11 `NOT_CALIBRATED` until calibrated.
  Tests T-A3-07, T-A3-42, T-B10-15, T-B10-37 marked "not in v1.0".

- 0035 (v1.0 freeze): no open hardware value left unnamed. New Annex P, Table P-1 (pending hardware parameters with
  safe placeholders); freeze rule: arm reject reason 12 `NOT_CALIBRATED` and record `tx` bit 4
  until the transmit parameters are set (B10.2, part C C5.5.6 item 7; T-B10-41). Settled from
  the HIS: C-1 default DHCP with link-local fallback [RFC3927]; A1.11 final; TRNG; MAC from the
  CH394; link-status register; socket split as 0004; 192 ksps maximum until P-NET-1; one ADC;
  Alex words and step attenuator ignored; sidetone and mic bytes ignored; local factory reset
  through the vendor path. Lint L9.
- 0036: transmit in r1.0, armable once calibrated. 0037 (proposed): `g7250ctl` in Rust.
  0038 (proposed): AetherSDR backend after F2; annex AetherSDR G-08, G-10, G-12, Q-O1 and the RFC
  draft updated.

- Review of everything since rc7 (independent review, 4 HIGH, about 12 MEDIUM): streaming
  installer keeps the A3.6 TX-side state, services the watchdog (P-SYS-7) and answers only the
  listed commands; abort before the first erase returns to this firmware with the secret, which
  is now erased with the first sector erase; the way back to stock is gated by F1 (P-SYS-5,
  status 56, T-A1-61); status 61 (image too large) and 17 (missing foreign flag); TX gate also
  covers P-TX-1, P-ATU-1, P-ANT-1; `ATU_STATE` 5 / TCI `unknown`; `NOT_CALIBRATED` precedence in
  A3.9b, part C C5.7, B10.2 order of arm reasons; register groups 3–5 always present; no
  microphone stream in v1.0 (B6.11); T-A3-58 for unused local PTT/KEY; footswitch absent in
  v1.0; citations corrected; tools: trace.py --check, lint L9 "per HIS-nn", L10.

- 0039 (proposed), from the testbench's review by test (SF-01..SF-18): calibration set with
  `GET_/SET_/CLEAR_CALIBRATION` (A1.12, I-7, status 62); one region with the manual's ten
  transmit ranges (Table A3-0); Annex M with every management payload (16-byte challenge, HMAC
  over challenge then message, IDENTIFY, configuration and calibration TLVs, package header);
  DUC I&Q discarded and stream reason 14 while not calibrated; `BAD_TOKEN` first; smaller fixes
  (SF-06, 09, 10, 11, 13, 16, 18). Tests T-A1-63..65, T-B10-42.

- 0040–0059, answers to firmware and testbench questions: see `product-handover.md`.
- 2026-11-21: ON8ST accepted 0033–0035 and 0037–0059; every decision 0001–0059 is now
  accepted.
- 0060 (proposed): P-RX-2 from the unit's factory calibration, confirmed on the radio; encoding
  in Table P-1; Annex P "P-RX-2 route"; T-B6-28; HIS-02 question on the EEPROM.
- 0061: the store is in flash sectors 6 and 7 (A1.8 "Store location", A1.12, P-SYS-5).
- 0061 addendum (SF-26): an image of this firmware too large for its slot gets 61; updates
  touch sectors 6 and 7 only as store writes; T-A1-77, T-A1-78.
- 0062 (proposed, SF-27): `IDENTIFY` tag 25 reports the flash layout, which the two SF-26
  tests now use; new test T-A1-79.
- Firmware questions of 2026-11-21: 0060 carries the two other tuning words from the capture
  and fixes the flag order (swap, then negate Q); `UPDATE_BEGIN` code order 51, 56, 63, 61, 52
  (0061 addendum).
- 0063 (proposed): update commands with no transfer get 54 or 55; a package header with a bad
  magic or version gets 17, an unsupported component 56; new tests T-A1-80 and T-A1-81.
- 0063 addendum: only update commands answered 0 or 1 restart the 10-minute timer; the state
  after `UPDATE_ABORT` is set out in A1.8; new test T-A1-82.
- 0064, 0065 (proposed), from the testbench run-sheet gaps: torn boot-record writes, `ROLLBACK`,
  flash erase timing and failure, power loss in store writes, flash ECC; source [STM32H72x];
  new tests T-A1-83 to T-A1-87 and T-B5-22.
- SF-28: the update-state test expects `BUSY` for a P2 arm during an update, not `MAINTENANCE`.
- 0066 (proposed, SF-29): A3.6b TX path check: configuration and pin level, every 5 ms, fault
  after 10 ms of mismatch; new test T-A3-61.
- 0066 addendum (SF-30): Table A3-6b lists the checked pins; SEND and TUNER join it with P-SYS-8.
- 0066 addendum: first check within 100 ms of the boot stage's first instruction; DAC rows by
  host test until a DAC driver exists.
- 0066 addendum: during flash work the check samples in the wait loop and runs at the end; fault
  within 20 ms after the end.
- P-SYS-9: the persist block's range is named as the firmware's design (now 128 bytes at
  0x2401FF80); radio check over the whole block.
- 2026-11-21: ON8ST accepted 0060 and the 0061 addendum.
- 2026-11-21: ON8ST accepted 0062–0066 with their addenda; every decision 0001–0066 is
  accepted. `t_erase_max` from [STM32H72x] (DS13311 Rev 5, Table 48): at most 4 s.

## rc7 — release candidate 7 (tag `spec-rc7`)

- ON8ST accepted 0025 and 0026 (2026-11-20). `product/tools/g7250ctl/` and `product/refmodel/`
  created with READMEs.

## rc6 — release candidate 6 (tag `spec-rc6`)

- 0023 note: ON8ST confirms option A; CTRL stays idle and the controller is not used as a
  front panel on either level (part A "Scope of the firmware", A3.7).
- 0025 (proposed, amends 0024): one installation path on the main unit for both directions,
  with no step that needs the controller; the foreign-image upload is the main mechanism;
  first install uses the same path, pending HIS-19, with an explicit open risk (A1.8, A1.8a
  "One installation path", items 1, 4, 9; T-A1-58, T-A1-59; HIS-19). No new management
  command.
- 0026: firmware management lives on the host side; the part A management
  protocol is the only protocol; the CLI `g7250ctl` (`product/tools/g7250ctl/`) is its reference
  implementation; AetherSDR follows on the same protocol (A1.1a).

## rc5 — release candidate 5 (tag `spec-rc5`)

- ON8ST reviewed rc4 and accepted 0020–0024 (2026-11-20).
- 0023: only the main-unit firmware is replaced; the controller keeps its stock
  firmware and is out of scope (part A "Scope of the firmware", B1.9).
- 0024: switching between stock and new firmware is reversible; the vendor's own
  update and recovery path is never disabled; an owner-supplied stock image can be installed
  from the new firmware; `RETURN_TO_STOCK` and `ENTER_VENDOR_RECOVERY` management commands
  (A1.8a).
- `review-guide-rc4.md` for ON8ST's review.

## rc4 — release candidate 4

- Fixes from the full reviews of rc3 and the rc4 draft (0022 §74–§87, 0021 §43–§46): keyer
  elements and the CW hang delay count as keyed for RF-path purposes; CW break-in set/clear and
  CW with PTT (B10.5b); "RF while not keyed" in element gaps; restart by the run bit keeps the
  RX-side settings of the same host ([P2] "Detailed operation"); frequency encoding fixed to a
  phase word on a virtual 122.88 MHz clock; limit reaction times; write-session timer only
  refreshed by authenticated requests; one commanded reset at a time; TCI: TX source frozen
  while keyed, TX_ENABLE as permission, AetherSDR rewrites TCI session state after every P2
  session end, DUC0 is the effective TX frequency on level 1, level-1 CW hang bounded at 2 s.

## rc3 — release candidate 3

- Fixes from the reviews of rc2 (0022 §62–§73, 0021 §27–§42): PEP estimate from the DUC
  samples when the detector has no PEP; DUC FIFO bounded while unkeyed; TX settings reset at
  session end; bounded RF-gone waits; factory reset atomic; management reply caps; TCI keyed
  liveness table covering every source; AetherSDR never arms on a TX request; level-1 mode
  class follows the transmitted signal.

## rc2 — release candidate 2

- Fixes from the independent review of rc1 (0022 §33–§51) and of the rc2 draft (0022 §52–§61):
  RF path set for the TX frequency at every key (split included), set-up phase so the arm is
  reachable for standard P2 hosts, ordering of High Priority packets (numbered and unnumbered
  hosts), CWX bit meaning and key-down cap, ATU tune retries and state after a failed tune,
  commanded resets only after RF is gone (bounded wait), one conservative power mapping for
  every limit in force, DHCP address changes end the session, P2 accepted from the own subnet
  only, factory-reset scope.
- Tools: register map lists G7250 extensions and checks itself (lint L8).

## rc1 — release candidate 1 (tag `spec-rc1`)

Covers `network-interface.md` (parts A and B), `part-c-tci-profile.md` (part C),
`annex-aethersdr.md`, `glossary.md` and the generated `register-map.yaml` and
`traceability-auto.md`.

- Every requirement cites a source; every remaining TBD names a HIS question (or G6).
  Checked by `tools/spec_lint.py` (0 findings, 299 test ids), `tools/trace.py` (every
  decision cited or explained), `tools/budget.py` (all required scenarios within the 60 % SPI
  target).
- Contains proposed decisions 0020 (rc1 detail choices), 0021 (TCI profile choices) and 0022
  (fixes from two independent reviews and a byte-by-byte check against P2 V4.4), for review by
  ON8ST.
- Open: hardware values from the HIS (`open-questions-his.md`, HIS-01 to HIS-20).

## History of the drafts

| Part | Draft | What changed |
|------|-------|--------------|
| A, B | 1 | M1 sections: transport, discovery, session, RX IQ; annexes for P2 differences, clarifications and tests. |
| A, B | 2 | Aligned with accepted decisions 0003–0008: capability record, streams, telemetry, safety, management channel. |
| A, B | 3 | All open points without a HIS dependency resolved (0020); B11 error handling written; register addresses. |
| A, B | 4 | First independent review and P2 byte check fixed (0022 §1–§21). |
| A, B | 5 | Second review of the transmit side fixed (0022 §22–§32): key rule, relay switching sequence, ATU tune cycle, CW backstop, fault hold-off, `LIMIT_INHIBIT`. |
| C | 1 | TCI 2.1 profile: transport, initialization, command subset, `G7250_` extensions, multiple clients, safety. |
| C | 2 | Open points without a HIS dependency resolved (0021 §1–§17). |
| C | 3 | First review fixed (0021 §18–§26): keyed liveness without Pong, part B symbols verbatim, arm holder. |
| C | 4 | Second review fixed, rules referenced from part A/B (0022 §22–§32). |
| Annex | 1–2 | Changes needed in AetherSDR, from its public source; follow-ups from parts B and C. |
