# HIS gate review 192: tb/v1.1 652a46af..94faaf5f (T-A1-26 drain, T-B11-04 duc.fifo)

Requested by openg7250, 2026-12-20. Range on origin, fetched. Cleared HIS base: his/next 4333c01a.

## Range

- 652a46af is an ancestor of 94faaf5f; two commits (0a1b587b, 94faaf5f), no merges. Author and
  committer on8st on each.
- Files: testbench t_mgmt.py, t_details.py and two unit files. No product/ change and no spec
  import.

## Scans

- Token scan of the diff: no hits.
- Commit-message scan: no hits.

## Content

- 0a1b587b, T-A1-26: `drain_per` keeps reading the 16 sources' replies after `flood_per`'s
  window. It stops when each source has its 5 replies, when the radio has sent nothing for 2 s
  of its own time (RadioClock), or after 60 s of wall time. Late replies go into a note. The
  checks (no source short, mg_rate_drop unchanged) are the same. Units cover the late-reply and
  quiet cases.
- 94faaf5f, T-B11-04: `fifo_counts` reads duc.fifo only on the reference model, the same way
  T-B10-58 does. On the emulator that case is a part. Unit included.
- Bench code only, on cleared management and DUC interfaces. No pin, register, clock or format,
  and no stock behaviour.
- Safety under 0023 and 0025: test code, with no limit or keying path change.

## Verdict

CLEARED, no findings. Cleared tb head 94faaf5f.

- Nit (not a gate matter): in test_mgmt_0133.py the new class DrainPer comes after the
  `if __name__ == "__main__"` block. Discovery runs it, but running the file directly does not.
