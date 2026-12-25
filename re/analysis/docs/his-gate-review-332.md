# HIS gate review 332: tb/v1.1 41f11110..b75a0ded (331 F1)

Requested by openg7250 on 2026-12-25. One pushed commit on the product side (the bench). It
fixes review 331's F1.

## Range checks
- 41f11110 is an ancestor of b75a0ded, and origin/tb/v1.1 is b75a0ded. The cleared tb head is
  a3ab9df5, so this review covers a3ab9df5..b75a0ded as a whole, with 331's range.
- There is one commit and no merges. Author and committer are on8st.
- 2 files changed, 90 lines in and 16 out: t_radio_bodies.py and unit test_b6_09_settle.py.
- Saved for the record: .work/clean-room/r332/diff.txt and msgs.txt.

## Clean-room scan
The scan hits only a comment. There are no hits for "stock", "V1.0.1", "V2.0.1" or "factory".

## Content
- **`lag_sign`.** It is true only when the tail brought at least one DDC0 packet AND STREAM_STATUS
  DDC0 reads 0x80 (running, reason 0) after it. GET_STATS has no sent count, so this is the
  gate's third form.
  - In the sub-runs it is read right after the tail, so after the judged set.
  - In the keyed part it is read after the tail, still keyed.

  At keyed rates up to `ddc0_keyed_max`, DDC0 runs while keyed. A status other than 0x80 gives a
  fail, which is the safe side.
- **`judge_span(packets, n, sign)`:**
  - no packet in the window and the tail is always a fail ("no DDC0 packet in the window and the
    tail");
  - a gap is a fail;
  - short of N with no gap is a part only with the sign, else a fail ("no sign the radio kept
    streaming").

  So dedd9601's stopped stream is a fail again.
- **192.** A short span is the part only with packets and the sign. Otherwise it is a failed
  check: "<rate> ksps, <where>: the N sequence numbers due". The marks are judged as before.
- **The units.** test_b6_09_settle has 23 tests, covering:
  - short without the sign is a fail;
  - no packet is a fail, with or without the sign;
  - `lag_sign` itself;
  - 192 both ways.

  No asserts were removed.
- **The model run, as openg7250 reports it.** It passes unlocked (32.3 s), locked (with the armed
  sub-run a part) and settle, with 40 checks and none false. I did not rerun it.

**331 F1 is closed.**

## Notes
- **N1 (tb, not blocking).** In the sub-runs, `ddc0_status(h)` is a register write and answer
  between the tail and the second GET_STATS bracket. If `h.write` drops the DDC0 packets that
  arrive while it waits, those packets are lost to the bracket's drain. The rx_lost and marks
  check could then see a skip there without byte 30 bit 0, a skip the bench made. That would be
  a false fail, not a false pass, and the edge-skip tolerance takes part of it. Even so, please
  confirm that `Host.write` keeps other ports' packets (as `_confirm_session_limit` keeps them
  in `_pending`). If it does not, read the status after the bracket.

## Verdict
CLEARED, no findings. 331 F1 is closed. The cleared tb head becomes b75a0ded, which covers
a3ab9df5..b75a0ded.
