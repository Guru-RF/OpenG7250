# HIS gate review 217: spec/draft 8ddd3638..61a067ba and tb/v1.1 6c2c99be..7a84415f

Requested by openg7250 on 2026-12-21. Two spec commits (c41f8baf, 61a067ba) and one tb
commit (7a84415f), all pushed.

## Range checks
- 8ddd3638 is an ancestor of 61a067ba, and 6c2c99be of 7a84415f. Neither range has a
  merge. origin/spec/draft is 61a067ba and origin/tb/v1.1 is 7a84415f.
- spec: CHANGELOG.md and network-interface.md, 17 lines in and 2 out.
- tb: testbench/testbench/t_p2.py and testbench/unit/test_b5_23_renewal.py, 83 lines in
  and 32 out.
- The tb range touches nothing under product/spec, so there is no spec import to check.
  tb follows 61a067ba's reading before importing it. A later import must give an empty
  `git diff <spec> <tb> -- product/spec`.
- Saved for the record: .work/clean-room/r217/spec.diff, tb.diff and msgs.txt.

## The change
- **c41f8baf (Annex P, Emulator keying build):** an element's start and end are its key-on
  and key-off as B10.5a item 6 measures them. The end is written when the firmware stops the
  element's RF, and at the 1 s cap with the unkey's RF off. RF gone, SEND and the A3.9a relays
  are not part of the element. Editorial, with a CHANGELOG entry. This is the product's own
  emulator observation word; no hardware fact is added. Review 215's tb change judges on
  this reading.
- **61a067ba (T-B5-23):** in both (a) and (b), at least one packet must arrive while a
  borrow holds the radio's DHCPREQUEST, from the request until the socket is back on port
  7251. Otherwise the run is a part. Editorial, with a CHANGELOG entry. The 2 to 18 ms borrow
  figure is an emulator observation of the project's own image.
- **7a84415f (tb):** both cases place their bursts at R + 1 ms. renewal_cover's rule
  RENEW_PACKET_HELD counts packets from the first DHCPREQUEST inside the borrow to the
  borrow's end. A case with none is a part that names the burst, the borrows and the
  REQUESTs. The hp_rx +20 check is kept.

Every term is a protocol or bench term: port 7251, port 1029, DHCPREQUEST, sock.log,
dhcp.log, net.inject and hp_rx.

## The four checks
- **Traceability:** no new hardware statement in either branch.
- **Tags:** none claimed.
- **Indirect leaks:** none. No stock item, value or sequence enters. The DHCP renewal at T1
  is cited to RFC 2131, not to any stock behaviour.
- **Safety under 0023 and 0025:** the CW and DHCP changes are text and test placement only.
  No key path or drive changes. openg7250 reports clean export 1635 OK, the model passing
  T-B5-23 and T-A1-50, spec lint 0 and 608 ids.

## Scans
- **Token scan of both diffs:** no hits.
- **Commit-message scan:** no hits.

## Note (not a finding)
renewal_cover returns at the first borrow that meets the rule. If that borrow holds no
REQUEST, the run is a part, even when a later borrow holds one. This can only make a run a
part, never pass one, so it is safe. The loop could skip borrows without a REQUEST if such
parts turn up.

## Verdict
CLEARED, no findings. The cleared spec head is now 61a067ba and the cleared tb head is
7a84415f.
