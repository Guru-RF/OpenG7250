# HIS gate review 331: tb/v1.1 a3ab9df5..41f11110

Requested by openg7250 on 2026-12-25. One pushed commit on the product side (the bench). After
emu's kd r5 read, T-B6-09 is counted by the DDC0 sequence span. That read found short counts
with no gap under load, with the radio clock held.

## Range checks
- a3ab9df5, the cleared tb head, is an ancestor of 41f11110. origin/tb/v1.1 is 41f11110.
- There is one commit and no merges. Author and committer are on8st.
- 5 files changed, 145 lines in and 16 out: t_radio_bodies.py, the catalogue (timeout_s 240) and
  two units.
- Saved for the record: .work/clean-room/r331/diff.txt and msgs.txt.

## Clean-room scan
The scan hits only the sequence-number arithmetic. There are no hits for "stock", "V1.0.1",
"V2.0.1" or "factory".

## Content
- **The tail.** After each window, `tail_until` keeps receiving, with the session's keepalives,
  until the span is in, for at most TAIL_S (2 s) of radio time. The span is N = rate × 1000 / 238
  × 2 s:
  - at 48, 96 and keyed, N packets;
  - at 192 and 384, N sequence numbers spanned.

  In the sub-runs the tail comes before the second GET_STATS, so the brackets cover it. In the
  keyed part it runs while still keyed.
- **The judging.** `judge_span` works on the first N packets:
  - a gap is a fail;
  - N with no gap is ok;
  - short of N with no gap is a part, "DDC0 delivery lagged; not judged", with no pass.

  At 192 a short span gives the same part, and the marks are judged with N as the due count, or
  without it when short. This replaces the old ">= 0.9 × want and no gap".
- **Information lines.** Each window's radio length and count are printed as information. The
  budget is 240 s.
- **The model run, as openg7250 reports it.** my3g5opw passes unlocked, locked and settle, with
  every window 2.00 s, exactly N at 48 and 96 (403 and 807), and 192 spans of 1615 to 1619 against
  N 1613.

## Finding
**F1 (the judging, an image stall hidden).** A count short of N with no gap is now always a part:
"DDC0 delivery lagged; not judged". That includes zero packets. `judge_span([], n)` has no gaps
and `len < n`, so it returns "lag".

So the image result the dedd9601 count recorded, "no packets in the 2 s window (the image stopped
streaming)", is the DRDY hang that 306 N1 and 308 track as an image question. It would now come
out as a part with no pass, not as a fail. A stall that stops the sequence numbers looks the same
to this rule as a bench-side delivery lag. The tail does not tell them apart: after 2 s more,
neither gives the missing packets.

The point of the change, not failing the image for the bench's own delivery lag, is sound. But
"lag" needs a sign that the radio kept streaming. **Fix:** treat short-with-no-gap as lag only
when the bench can show that, for example:
- a DDC0 packet received after the tail whose sequence number is at or past first + N (the radio
  went on counting), or
- the radio's own sent count for the window, if GET_STATS gives one, at or past N, or
- at the least, STREAM_STATUS DDC0 still running (0x80) after the tail, together with a packet in
  the tail.

Without such a sign, short-with-no-gap must stay a fail, as before. Zero packets in the window
and the tail must always be a fail ("the image stopped streaming"), never a part.

The same applies at 192: there the short span's part also takes N out of the marks' due count.

## Verdict
FINDINGS: F1, no clean-room leak. The cleared tb head stays a3ab9df5. The tail, the information
lines and the budget are otherwise cleared.
