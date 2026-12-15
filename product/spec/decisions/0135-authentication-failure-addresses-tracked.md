# 0135 — How many addresses the authentication-failure limit tracks

- Status: accepted (ON8ST, 2026-12-11, (a), relayed by the openg7250 session); proposed
  2026-12-11. From fw-m2's note A1, relayed by the openg7250 session; reading by this session
  the same day.
- Date: 2026-12-11
- Builds on: A1.10 "Authentication-failure limit and status 34" (0022 §73 item 21), A1.10's
  per-source reply limit and 0133 (bounded tables with a shared entry), B11.14 (flood
  resistance); Annex X3 T-A1-44.
- Question for ON8ST: may the radio track the authentication-failure limit for a bounded number
  of addresses (at least 16), never evicting an address while its limit holds, with the untracked
  addresses limited together through one shared entry (yes = (a))?

Applied (2026-12-11, at acceptance): A1.10 "Authentication-failure limit and status 34", two
sentences; T-A1-44 unchanged.

## Context

A1.10: after 5 authentication failures (status 33) from one source IP address within 10 s, every
authenticated request and `GET_CHALLENGE` from that address gets status 34 until 10 s pass
without a failure. That needs a failure count and time per address. fw keeps them in a bounded
table and evicts the least recently used entry. An attacker who cycles source addresses can then
evict a limited address and lift its 34 early, so the limit no longer slows a guessing attack on
the secret from that address.

0133 settled the same question for the reply limits (B4.4 item 2, A1.10's per-source limit): a
floor of tracked entries, and one shared entry for the rest. 0133's question named those two
tables only. This limit guards the secret, so its overflow rule is put to ON8ST on its own.

## Decision (proposed default, (a))

1. A1.10's authentication-failure limit is tracked for at least 16 source addresses, as A1.10's
   reply limit (0133).
2. An address whose limit holds (status 34 until 10 s without a failure) is never evicted while
   it holds; an entry is free only once its 10 s have passed without a failure.
3. Failures from an address not tracked, while no entry is free, count in one shared entry: after
   5 such failures within 10 s, every untracked address gets status 34 for its authenticated
   requests and `GET_CHALLENGE` until 10 s pass without a failure from any untracked address. A
   tracked address keeps its own count. Status 33, 34 and the log follow A1.10 as before.
4. Spec text: two sentences in A1.10; T-A1-44 unchanged; no new test (the case needs more than 16
   failing addresses).

## Alternatives considered

- (b) Least recently used eviction, as today: an attacker cycling addresses lifts a limited
  address's 34 early.
- (c) While the table is full, every untracked address gets 34 at once: stricter, but a
  legitimate host arriving during a flood cannot authenticate at all.
- (d) One global limit for all addresses: simplest, but one attacker locks out every host.

## Recommendation

(a). It keeps the limit's purpose (no early lift by cycling addresses) and the same shape ON8ST
accepted for the reply limits in 0133; a legitimate host is held back only while many addresses
fail at once.

## Cost

- Spec text: A1.10, two sentences.
- Firmware: the floor, no eviction while limited, the shared entry.
- ctl, tb: none.

## Consequences

- Applied as above. fw builds (a) in place of the least recently used eviction.

## Sources

- Spec A1.10 (authentication-failure limit, per-source reply limit), B11.14; decisions 0022 §73
  item 21, 0133; Annex X3 T-A1-44; fw-m2's note A1 relayed by the openg7250 session (2026-12-11).
