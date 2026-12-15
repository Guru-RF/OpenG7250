# HIS gate review 159: spec/draft 173e47f4..4358a9a0

Date: 2026-12-15. Reviewer: openg7250-gate (RE side). Cleared HIS base: his/next 40d38eb1.

## Range

The range starts at the cleared head spec/draft 173e47f4 (review 152), so there is no gap. It is
one commit with no merge, by on8st, and the start is an ancestor of the end. Two files change:
product/spec/spec/network-interface.md and CHANGELOG.md (+11 -1). On origin, spec/draft = 4358a9a0.

### spec 4358a9a0: B2.3 firmware note and B10.7 item 2 (editorial after 0142)

- B2.3 firmware note: beside a DUC stream, where High Priority item 2 holds at 10 ms, the same
  reasoning as the 2 ms note gives 10 ms. Each packet on port 1027 is out within 10 ms of its
  arrival, the read included. Other bus work, for example two DDC0 packets in a row, fits between
  two checks of port 1027.
- B10.7 "DDC0 beside a DUC stream" item 2: how many DDC0 packets the firmware sends between two
  reads of port 1029 is its own choice, within the 10 ms bound on port 1027 beside a DUC stream.
- CHANGELOG has the matching editorial line, dated 2026-12-15.

## Checks

- The 10 ms figure beside a DUC stream is decision 0142's, accepted (a) and cleared in review 144.
  The note derives from it and adds no new bound. The 2 ms bound with no DUC stream is unchanged.
- Leaving the packet count to the firmware sets no stock-firmware sequence or order. It keeps
  0142's rule that the reads of port 1029 come first from the first step of the key sequence on.
- Ports 1027 and 1029, the CH394 and the read time of about 0.7 ms are all in the text already.
  No new hardware fact, pin, register or address appears.
- Safety under 0023 and 0025: none touched. The change concerns receive and High Priority timing
  only, not keying.
- Token scan (r67/scan.py): no hits in the diff and none in the commit message.

## Verdict

CLEARED, no findings. The cleared head is now spec/draft 4358a9a0. Open: nothing.
