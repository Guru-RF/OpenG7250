# HIS gate review 253: spec/draft 7d95a4a9..8a37fc0b (0149, the loss counters)

Requested by openg7250 on 2026-12-22. Two commits, befd23cc and 8a37fc0b, pushed. 0149 is
still proposed. The commits answer review 252's N1.

## Range checks
- 7d95a4a9 (the cleared spec head, review 252) is an ancestor of 8a37fc0b. The range has two
  commits and no merges. origin/spec/draft is 8a37fc0b. Author and committer are on8st.
- Two files changed, 25 lines in and 5 out: decisions/0149 and CHANGELOG.md. No spec text,
  register map or test row changed.
- Saved for the record: .work/clean-room/r253/spec.diff and msgs.txt.

## The counters, checked in fw 8b798c0d
- **rx_lost:**
  - rx.rs lines 181 to 187: Service::Take and Service::Lost call RING.push_lost.
  - ddc.rs samples_lost (lines 508 to 517): it drops the packet the loss falls in, moves the
    sequence on by the packets the lost samples would have filled, rounded up, and adds them
    to lost_packets.
  - net.rs 2566: server.stats.rx_lost = p2.rx_lost().
  
  So shed blocks do raise rx_lost.
- **rx_late:** late_services() through the grid (net.rs 2567), as I said in review 252.

My review 252 N1 was therefore half right. The firmware raises both rx_late and rx_lost for
a shed block, with byte 30 bit 0 and the sequence skip. 0149 now says exactly that, finds
nothing against Table M-6, and judges T-B6-09 under (a1) by those marks: 48 and 96 without
loss, 192 with every loss marked and counted. A shed block is counted only once a later edge is
served, otherwise the stop's rule of B11.7 applies. That matches the code.

## The four checks
- **Traceability:** no hardware statement. The counters are product names (Table M-6, B11.7,
  decision 0130).
- **Tags:** none claimed.
- **Indirect leaks:** none.
- **Safety under 0023 and 0025:** a proposal only; no change to safety timing.

## Scans
- **Token scan of the added lines:** no hits.
- **Commit-message scan:** no hits.

## Note (not a finding)
- **N1:** 0149's Context says the board half is "pinned by fw's build check". At 8b798c0d,
  forbidden.rs has no pin on push_lost, as fw-m4 itself says (only admit, shed, serve and time
  are pinned), and rx.rs lines 183 to 187 are not host-tested. Either fw-m4's pin lands
  before 0149 goes to ON8ST, or spec changes the words to "to be pinned".

## Verdict
CLEARED, no findings. Review 252's N1 is closed, my half-right counter corrected. The cleared
spec head is now 8a37fc0b.

## Extension: 8a37fc0b..a2aa18f6

openg7250 extended the review to a2aa18f6 after b3888891 was committed. It is one commit,
pushed, with no merges. Two files changed: decisions/0149 and CHANGELOG.md. Saved as
.work/clean-room/r253/spec-ext.diff and msgs-ext.txt.

- **The line ids are given and match what I checked:** rx.rs 181 to 187 push_lost, ddc.rs 514
  to 517 samples_lost, net.rs 2566 rx_lost.
- **N1 above is closed:** the text now says the board line (rx.rs 183 to 187) is "neither
  host-tested nor pinned by fw's build check, which pins the shed path and its order only".
  That is true at 8b798c0d. fw-m4's pin still comes as its own review.
- **Two limits, from fw-m4:**
  - a shed block is counted only once a later edge is served; otherwise the stop discards it
    with no loss counted (B11.7, spec d8a4468e);
  - a reader stop inside the warm-up after a long loss leaves up to 63 warm-up blocks
    uncounted in rx_lost (fw-m2's N1), while the long loss itself is counted.
  
  Both are stated as limits of the count, not as passes.
- **Scans:** no hits in the added lines or the message.

**Verdict for 7d95a4a9..a2aa18f6:** CLEARED, no findings. The cleared spec head is now
a2aa18f6.
