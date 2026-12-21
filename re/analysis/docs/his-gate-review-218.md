# HIS gate review 218: tb/v1.1 7a84415f..6012eb8b

Requested by openg7250 on 2026-12-21. Two commits, ceb8cb54 and 6012eb8b, pushed.

## Range checks
- 7a84415f is an ancestor of 6012eb8b. The range has two commits and no merges.
  origin/tb/v1.1 is 6012eb8b.
- Author and committer are on8st.
- **ceb8cb54 (spec import):** `git diff 61a067ba ceb8cb54 -- product/spec` and
  `git diff 61a067ba 6012eb8b -- product/spec` are both empty, so the import is exact.
  catalogue.json and catalogue.md are rebuilt. This meets review 217's note 1.
- **6012eb8b:** testbench/testbench/t_p2.py and testbench/unit/test_b5_23_renewal.py,
  108 lines in and 43 out.
- Saved for the record: .work/clean-room/r218/tb.diff and msgs.txt.

## The change (6012eb8b)
- **renewal_burst:** up to 7 bursts, one per renewal. Each burst's first packet is at
  R + 1 + 1.5k ms. Every burst is judged on hp_rx +20, the ones that miss as well, so a
  retry cannot hide a lost packet. The loop stops at the first burst that meets the spec's
  rule. If none does, the case is a part that names each burst's times. Each burst sees only
  the borrows and REQUESTs from its own start.
- **next_renewal_us:** R now comes from the earliest phase of the REQUESTs one T1 apart
  (within 100 ms), not from the last REQUEST alone. The 1 to 18 ms delay is the project's own
  image observed on the emulator.
- **renewal_cover:** a covering borrow that holds no REQUEST is passed over for the next one.
  The run is a part only when no borrow both covers and holds a REQUEST. This meets review
  217's note 2.

The retries choose only where a burst is placed, never how it is judged. The spec's
reading in 61a067ba is unchanged: at least one packet inside a borrow that holds the
DHCPREQUEST, otherwise a part.

## The four checks
- **Traceability:** no new hardware statement. The terms are protocol and bench terms:
  T1, DHCPREQUEST, port 7251, sock.log, dhcp.log, net.inject and hp_rx.
- **Tags:** none claimed.
- **Indirect leaks:** none.
- **Safety under 0023 and 0025:** test placement only, with no key or drive path.
  openg7250 reports clean export 1640 OK, and the model gives the same results as before
  for T-B5-23, T-B5-20 and T-B10-33.

## Scans
- **Token scan:** one hit, EXTI15_10, in product/spec/analysis/r1.0-pr-checklist.md. It is
  part of the exact import of spec 61a067ba. The line entered at 8ddd3638 and names the
  project's own firmware change f7a89436, so it adds nothing new.
- **Commit-message scan:** no hits.

## Verdict
CLEARED, no findings. Both notes from review 217 are met. The cleared tb head is now
6012eb8b.
