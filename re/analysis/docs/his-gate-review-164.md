# HIS gate review 164: fw/v2-m4 3e99a61f..9411d66f, tb/v1.1 800c90ef..d386c5fd

Date: 2026-12-19. Reviewer: openg7250-gate (RE side). Cleared HIS base: his/next 40d38eb1.

## Ranges and gaps

| Range | Start cleared in | Commits | Merges | Files | On origin |
|---|---|---|---|---|---|
| fw/v2-m4 3e99a61f..9411d66f | review 163 | 1 | 0 | 1 (+34) | 9411d66f |
| tb/v1.1 800c90ef..d386c5fd | review 162 | 2 | 0 | 4 (+151 -16) | d386c5fd |

In both ranges the start is an ancestor of the end, and all commits are by on8st. Neither range
touches product/spec.

## fw 9411d66f: T-A3-35 on the host

- There is one new host test in safety/src/keypath/tests/radio.rs. With the RF path already in the
  band's TX state, a PTT edge moves no relay, so there is no relay wait (A3.9a item 3). The board's
  key sequence starts at the edge, and the key lands when that sequence ends (item 4). No relay is
  commanded.
- Checks:
  - Test only. t_settle is the spec's P-RF-2 parameter, and the 10 ms is the test's own value.
  - The relay state is the test model's. No pin, register or stock timing appears.
  - The message's "bias settle" is keyseq's own fact name. It is pending in the HIS (review 163).
  - Safety: none touched.
- Full line, repo g7250-fw-m4, file .work/logs/rgate-test-9411d66f.log: test result: ok ×285,
  FAILED 0, FULL-LINE-OK, rgate: ended DONE code 0, ==COMMIT== 9411d66f and the rgate-job id
  match.

## tb 27b56aea, d386c5fd

- **27b56aea:** T-B5-26 reads hp_rx only after the stream's last keepalive is counted, 30 ms of
  radio time after the 10 ms keepalives stop. This fixes a count of +3 in the model's baseline
  run.
- **d386c5fd:** T-B4-16 and T-B5-12 pace their 50 requests in radio time.
  - Where offered, net.inject places them 20 ms apart, with time.wait over the whole stretch.
  - Otherwise each request is followed by time.wait.
  - New units are in test_link_set.py.
- Checks:
  - Fixtures: net.inject (host, from_port, to_port, at_us, payloads) and time.wait. Both match the
    cleared FIXTURES at emu/bench eaf2e287 and earlier tb use.
  - Bench-interface terms only.

## Token scan

- No diff hits in either range.
- Commit messages: "bias" in fw, explained above. No hits in tb.

## Verdict

CLEARED per range, no findings:

- fw/v2-m4 9411d66f
- tb/v1.1 d386c5fd

Open: nothing.
