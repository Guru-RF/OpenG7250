# HIS gate review 295 (part B): spec/draft db509927..f631d764 and tb/v1.1 bce46b76..79ce00ac

Requested by openg7250 on 2026-12-25. Part A (spec 486d7a36..db509927) is
his-gate-review-295.md. Everything here is pushed and on the product side.

## (1) spec/draft db509927..f631d764

### Range checks
- db509927, the cleared spec head, is an ancestor of f631d764. origin/spec/draft is f631d764.
- There are two commits, 8355c038 and f631d764, and no merges. Author and committer are on8st
  on both.
- 2 files changed, 34 lines in and 13 out: the r1.0 PR checklist and the release-notes draft.
- Saved for the record: .work/clean-room/r295b/diff-spec.txt and msgs.txt.

### Clean-room scan
The scan hits only firmware commit ids and test names, and "HIS key-sequence facts" as a
category. There are no hits for "stock", "V1.0.1", "V2.0.1" or "factory" in the changed lines
or the messages.

### Content
- **The status of the dedd9601 count.** Both texts now say the count is done:
  - its image fixes are on fw/v2-m1: 8076a607, f2d99291, 2927adea, dbaae19c (tests only),
    6185106c and 68872e55;
  - its bench fixes are on tb/v1.1: c872817a and bce46b76;
  - the rerun on 6185106c or later is pending.

  No figure from either run is claimed. T-A3-76's relay order is called a likely image finding
  on dedd9601, under rerun. This matches reviews 286 to 294.
- **The licence by branch.** Spec, firmware (fw/v2-m1 95e781b2) and tb/v1.1 are done. g7250ctl
  on ctl/main is open and still states GPL-3.0. This matches 0151 and reviews 286, 288 and 290.
- **The TX path's state.** It is built as far as the facts allow, and keyed only in the emulator
  keying build. A release or measurement build takes no step until the key-sequence and pin
  facts are complete, and the bias stays 0 until P-PWR-5. This matches the checklist's S2 and
  docs/tx-lock-audit.md.
- **The TX lock audit (checklist section 4).** The text records that fw/v2-m1 is at dbaae19c,
  equal to fw/v2-m4. It leaves open who rechecks the audit for the fixes after the count.

  The gate's answer:
  - **The recheck is fw-m4's, recorded in docs/tx-lock-audit.md, and the gate reviews it.**
    Earlier rechecks were done that way: 3dc9ce64 on d0421b5a, and 7fba7df5 on bcec14b3.
  - The audit's last recheck is at bcec14b3. Since then the fixes touch paths the audit names
    in section 10:
    - the keyed-stall backstop (68872e55);
    - the keyer timer's sync (2927adea);
    - the unkey's relay order behind `unkey_pending` (8076a607);
    - the key path's fault report at a failed key (f2d99291).
  - Review 287 found each of these safe in itself:
    - the hold only delays relay moves;
    - the stamps come only from the wait's own steps;
    - no fix makes a permit, calls `key`, or writes the drive, the bias, a T/R line or an FPGA
      command.

    That is not a recheck of the audit. The audit document should get its recheck line at
    dbaae19c before the rerun's results are used as TX evidence.
  - This is a request to fw-m4, not a finding on the spec text, which records the state
    correctly.

### Verdict (1)
CLEARED, no findings. The cleared spec head becomes f631d764.

## (2) tb/v1.1 bce46b76..79ce00ac

### Range checks
- bce46b76, the cleared tb head, is an ancestor of 79ce00ac. origin/tb/v1.1 is 79ce00ac.
- There are eleven commits and no merges. Author and committer are on8st on all eleven.
- 26 files changed, 942 lines in and 153 out.
- The product/spec tree at 79ce00ac equals spec f631d764 (`git diff f631d764 79ce00ac --
  product/spec` is empty), so the two imports, 2ccb0c3e and 823875e6, are exact.
- Saved for the record: .work/clean-room/r295b/diff-tb.txt.

### Clean-room scan
- Outside product/spec, the tb hits are:
  - the catalogue's titles and its sha256_of_inputs;
  - t_0142's sequence arithmetic;
  - t_emu_a3's T/R line note.
- The T/R lines are cleared HIS 85. The "1 all four at TX, 0 all at RX" reading is the format of
  rf.log's `tr` event, which is already in testlist-format.md under HIS 85. The note "the key's
  latch writes the relay word with the T/R lines still at TX, back to RX 0.5 to 3 ms later"
  describes our own image (dedd9601) on the emulator, as emu read it. It is not stock behaviour.
- No pin or register map beyond cleared HIS is added.
- The messages hit only "latch". There are no hits for "stock", "V1.0.1", "V2.0.1" or
  "factory".

### Content
- **T-A3-76 (8a930a96, 99f92c29).** The order is now A3.9a after spec 617728e1 (A3.1b): RF off,
  t_rf_off, SEND released, the relays, t_settle, SEND.
  - SEND is taken from the model's `send` where rf.log has it, else the emulator's `tr`, else
    `key`.
  - A relay entry with the same t_us as the release counts as one latch with it, as spec's
    same-latch rule says.
  - A repeated relay value is not a move.
  - The t_rf_off check is new: the SEND release must come at least t_rf_off after the RF off.

  With `tr`, dedd9601's shape fails, which is the expected image finding. The band-change count
  going from 2 to 1 comes with its reason.
- **T-B6-09 (22dd8856, fb6f033c, 79ce00ac).**
  - rx_late is now information only, after 617728e1.
  - The armed and unkeyed sub-run beside the owner's DUC stream gives a part on a build that
    refuses the arm. It judges 48 and 96 without loss, and 192 by the marks.
  - rx_lost must rise by exactly the packets skipped. Edge skips may count on either side:
    any subset of them is accepted, and nothing else.
- **The GET_STATS bracket (76841957).**
  - `Host.recv_ready` and `Watch.drain` take the queued packets before the request and after
    the answer.
  - `counted_skips` judges only the skips wholly inside the two brackets, and shows the edge
    skips.
  - T-B10-55's first GET_STATS now comes before the pre-key run.
  - The resume check names the first packet after the unkey (6c36e6c2).
- **T-B10-58 (de372664, 06fc10cc).**
  - The top-up is paced 500 µs a packet through `net.inject` on the emulator. On the model,
    only `ahead()`'s catch-up is paced.
  - The depth is checked before the judging, with one more move if it is short.
  - A run that never reaches 10 ms ahead is NotHeld, not a pass. The judged check then always
    holds, because its condition has become the precondition. This is stricter, not looser.
- **The units.** openg7250 reports the clean-extract units OK at every id, and the model passing
  T-B6-09 and T-B10-55 to -57 on rgate27. I did not rerun them.

### openg7250's point: the edge of the bracket
- **What spec says.** db509927 lets a skip within one DDC0 packet period of an answer count in
  either window.
- **What tb does.** Its edge is every packet taken in the bracket around an answer, from before
  the request to after the answer. That can be wider than one packet period, by the request's
  round trip.
- **What that means.**
  - It can only accept more, never less. A skip in the bracket that the image did not count in
    either window would pass, where spec's one-period rule would fail it.
  - The bench cannot place the answer more finely than its bracket, so tb cannot apply spec's
    figure as written.
- **The gate's answer.** It is acceptable as the bench's limit, but spec should say so, so that
  the test matches its row. The rule would read: "the window's edge is as fine as the bench can
  place the answer: the packets received between the request and the answer". tb should also
  print each bracket's width in packets with the result, so that a wide bracket shows. Without
  the spec sentence, T-B6-09 as run is looser than its row.

  This is N1. It does not hold up this review, because it widens only the window's edge and the
  exact rule still applies inside it.

### Verdict (2)
CLEARED, no findings. The cleared tb head becomes 79ce00ac.

- **N1 (spec, with tb).** Covered above: a spec sentence for the bracket edge, and the bracket
  width shown in tb's output.

## Not blocking, seen in passing
The catalogue's header reads "Spec `spec/draft` at `2ccb0c3e`". That is a tb commit id, not a
spec id; the header gave a tb id before this range too (c0c723ac). The content is current:
T-B6-09's title has the GET_STATS-answer window. This is cosmetic and is for tb.
