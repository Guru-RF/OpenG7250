# HIS gate review 473: spec/draft 277e6cf3..4579ce66 (the 0cec9687 count)

Verdict: **CLEARED**, no findings, one note (N1, for tb and fw-m4).
Cleared spec/draft head: 4579ce66.

## Range
- 277e6cf3 is an ancestor of origin/spec/draft 4579ce66. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Files changed: analysis/release-notes-r1.0-draft.md (section 6) and analysis/r1.0-pr-checklist.md (sections 3 to 5).
- Saved in .work/clean-room/r473/.
- openg7250 reports ff, lint 0 of 609 and scan clean.

## Scans
- Diff token scan: no hits. Message scan: no hits.
- stock, V1.0.1, V2.0.1, factory: 0.
- Removed asserts: none.

## The figures, checked against emu's rows file
I recounted 0cec9687-count-rows.md in the shared reports folder (emulator b915a855, tb eb91dab3, as the file names them):

| Status | 0cec9687 | 660a2a4e |
|---|---|---|
| total | 320 | 320 |
| pass | 248 | 245 |
| fail | 7 | 9 |
| skip | 41 | 42 |
| blocked | 22 | 22 |
| error | 2 | 2 |

- The fails are T-A1-26, T-B10-51, T-B10-55, T-B11-18, T-B6-09, T-B6-29 and T-B9-01. The errors are T-A3-13 and T-B10-58. All exactly as the text says.
- **Better:** T-A3-75, -76, -79, -81, T-B11-17 and T-B3-36.
- **New:**
  - T-B10-51, the keying fault (452, placed in 453, fixed in 08e38ede, 462);
  - T-A1-26 and T-B9-01, under load;
  - T-A3-13 an error (request timeout, since raised in tb 3d1ff92e, 448).
- **As before:** T-B11-18, T-B6-29, T-B6-09, T-B10-55 and T-B10-58.
- **Checklist 5's stop:** 0cec9687 gets no radio go, on the new keying fault. That matches 452 and 453.

## Are the new fails keying faults?
- **T-A1-26** (B11.14, management requests rate-limited to 20 per second): with 16 sources at 5 per second each, two sources got 3 replies of 4. A management-reply fault under load. Not keying.
- **T-B9-01** (B9, status periods): "keyed with the bench's DUC feed: 380 gaps over the 1 ms period, the largest 2.25 ms (limit 2 ms)". A status-timing fault. It does not touch the unkey order, RF off, SEND or the relays, and T-A3-81 (a) holds from arrival on its own. Not a keying fault, but see N1.

## Note
- **N1 (tb and fw-m4). T-B9-01's limit beside a DUC stream.** B9.4 with 0152 (b1) gives a 2 ms period and gaps of at most 3 ms while keyed beside a DUC stream, and 1 ms with gaps of at most 2 ms otherwise. The fail reads "keyed with the bench's DUC feed" but judges against the 1 ms period and 2 ms. So one of two things is true:
  - tb applied the no-stream limit to a run with a DUC stream, a tb fault; or
  - the firmware stayed at 1 ms beside a stream (b1 not applied there), a firmware fault against B9.4.
  - Place which before the 08e38ede count is read. It also bears on 426's reasoning that the keyed timeout is judged within the status packet's 1 or 2 ms wake.

## Clean-room
Status text and count figures. No stock behaviour.
