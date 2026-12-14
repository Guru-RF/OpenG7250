# HIS gate review 117: tb/v1.1 4ee3f3b1..502b731e

Date: 2026-12-14. Reviewer: openg7250-gate (RE side). Cleared HIS base: his/next 40d38eb1.

## Range

The range starts at the cleared head tb 4ee3f3b1 (review 114), so there is no gap. It is two
commits with no merge, both by on8st, and the start is an ancestor of the end. On origin,
tb/v1.1 = 502b731e.

### 66bc424f bench: T-B3-36 (t_setip.py and two unit files)

- burst_replies judges the Discovery replies to a Set IP burst against the discovery rate limit.
  A burst within 1 s gets at least one reply and at most 10. A slower burst gets 10 per started
  second.
- disc_rate_drop is read through GET_STATS before and after the burst. Replies plus the counter's
  rise must reach 20. It is "at least 20" because the bench's own discoveries may also be counted.
- The last drain goes from 0.3 s to 1.0 s.
- The rules are the product's own: B3.9 (the rate limit is no precondition of a Set IP, only its
  reply is dropped and counted) and B11.14 (10 per second per source).

### 502b731e refmodel (radio.rs, tests/details.rs)

- on_set_ip answers only where lim_disc allows. Otherwise it counts disc_rate_drop. The Set IP is
  applied either way.
- The cargo test now expects 10 replies and 10 counted drops out of 20 Set IPs, each applied. The
  addresses are loopback test values.

## Checks

- Token scan (r67/scan.py): no hits.
- No pin, register, stock sequence, timing or value, EEPROM calibration or crystal value appears.
- openg7250 reports 1349 units OK. The commit reports cargo tests at 201 each, debug and release,
  all passing.

## Verdict

CLEARED, no findings. The cleared head is now tb 502b731e. No findings are open.
