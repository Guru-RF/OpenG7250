# Questions for the HIS: the DDC0 configuration frame while armed (2026-12-16)

- Status: analysis, 2026-12-16. A hardware question that the spec cannot answer (AGENTS.md rule 7).
  The openg7250 session routes it to the RE side; this session does not look for the answer.
  Changes nothing normative.
- Source: decision 0144, option (c) "write the frame while armed with the TX bits off", left open
  as a gate and HIS question (0144, Alternatives considered). Hardware facts appear only as the
  spec and `analysis/his-questions-transmit-2026-11-30.md` already cite them from [HIS].
- An answer is wanted as HIS facts with a confidence tag. It feeds a later decision that would
  take up 0144 (c), and the P-RX-2 entry of Annex P.

## Background, from the spec

- B6.1 (0042): the firmware MUST NOT write the FPGA configuration frame (command 0x01) unless the
  RF section is in the safe state of A3.6, because its status byte may hold a transmit enable
  ([HIS] HIS 80, HIS 85). A3.6's safe state includes "not armed".
- 0088 (a): the arm opens nothing; every pin of Table A3-6b keeps its safe level while armed and
  unkeyed, and only the key sequence of A3.9a item 4 moves them.
- 0144 (a): while armed or keyed, a new DDC0 rate (B6.5) or frequency (B6.8) therefore waits for
  the next safe state (the disarm, or an unkey that ends in it), with `STREAM_STATUS` DDC0 reason
  16 and no DDC0 packet until then. A host that arms for a whole session loses reception at every
  VFO move until it disarms.
- What the HIS gives so far (gate review 12, as mapped in
  `analysis/his-questions-transmit-2026-11-30.md`, question 1, "FPGA transmit enable"): the 0x01
  frame carries transmit status bits; that they are the FPGA's transmit enable is PROBABLE, and
  that they sit in byte 0 is PROBABLE (HIS 80). The meaning and safe values of byte 0 and bytes
  9–18 are open (P-RX-2; HIS-02).

## Question

1. **The 0x01 frame while armed and not keyed, with the transmit bits off.** May a DDC0
   configuration frame (a new rate or a new receive tuning word) be written while TX is armed but
   not keyed, every line of Table A3-6b at its safe level (0088), provided the frame's transmit
   bits are off?
   - (a) Which bits of the 0x01 frame, in byte 0 or elsewhere, enable or prepare transmit in the
     FPGA, and what is the value of each that enables nothing? Is any of them needed by receive,
     so that it cannot simply be held off?
   - (b) With those bits off, does writing the frame change anything toward transmit (an FPGA
     output, the DUC, or any line that the key sequence of A3.9a item 4 relies on being at rest),
     whatever else the frame holds?
   - (c) Does the write itself have a transient that is not safe while armed: an output that
     moves while the frame is being written or the FPGA takes it, before the transmit bits are
     read as off?
   - (d) Does the receive part of the frame (the receive tuning word, bytes 9–18, the rate) take
     effect without the transmit bits, or does the FPGA need a whole frame with them to apply it?
   - Spec context: B6.1 and A3.6 (the frame only in the safe state; 0042); 0088 (a) (the arm
     opens nothing); A3.9a item 4 (the FPGA write at the key and the unkey); B6.5 and B6.8 (the
     rate and frequency that need the frame); Annex P P-RX-2 (its "no configuration frame written
     outside the A3.6 safe state").
   - Feeds: a later decision on 0144 (c); P-RX-2; P-TX-1 (if the transmit bits turn out to share
     the frame with the transmit tuning word); HIS-02.

## What depends on it in the spec

None of these changes until the answer is cleared and a decision takes it up.

- B6.1, the sentence 0144 added (a new rate or frequency waits for the safe state, reason 16).
- Table B8-3 stream reason 16 and its place in the order; B11.7, the wait among the planned
  discards.
- T-B6-29 (reason 16 while armed, the resume after the disarm) and the set-up note of T-B10-55
  (rates set only while disarmed).
- Annex P, the P-RX-2 row ("no configuration frame written outside the A3.6 safe state") and
  T-B6-28 (writing the frame keys nothing, judged in the safe state today).
- If the answer is yes for (a) to (d): a decision could let the frame be written while armed and
  unkeyed with the transmit bits off. Reason 16 would then remain only while keyed, and T-B6-29
  would test a retune and a rate change while armed with DDC0 following at once. The order of
  that write against a key that starts while it runs (A3.9a item 4) would be the product side's
  to decide, not the HIS's.
- If the answer is no, or is only PROBABLE or HYPOTHESIS: 0144 (a) stands as it is.

## The radio check that would settle it

Proposed by the product side for the RE side to judge; any hardware detail it needs comes from the
HIS, not from here.

- A test build that arms on the radio (the measurement build of Annex P, never a release), only
  with ON8ST's go, under the signal-generator rule ([HIS] HIS 90): a generator on one antenna port
  and a dummy load on the other, as for T-B6-28.
- With TX armed and not keyed, write DDC0 frames with the transmit bits off as the HIS names them:
  at every offered rate, and with the receive tuning word moved across the range of B6.8.
- Pass: no forward power above `P_rf_off` and the rear SEND released through every write (as
  T-B6-28 judges it); every line of Table A3-6b stays at its safe level, seen on a scope or logic
  analyser across the write; the generator's tone appears at the new frequency or rate, as
  T-B6-28 requires in the safe state.
- Then the same writes just before a key and just after an unkey, to show that the key sequence
  of A3.9a item 4 is not disturbed by a frame written while armed.
- Emulator runs count as model consistency only, not as evidence for this question (CLEANROOM.md).
