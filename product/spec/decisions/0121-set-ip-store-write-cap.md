# 0121 — A cap on store writes from Set IP

- Status: accepted (ON8ST, 2026-12-05, "0121 (a)", relayed by the openg7250 session); proposed 2026-12-05. From fw-m2's review note on Set IP and flash wear,
  with fw's store figures, relayed by the openg7250 session.
- Date: 2026-12-05
- Builds on: 0008 point 6 (Set IP without preconditions), 0065 and 0104 (the store and its map),
  B3.9 (Set IP applied and logged whatever the rate limit, 2026-12-05), B11.14 (rate limits);
  A1.6 C-1.
- Question for ON8ST: is the store write of a Set IP held to at most one per 60 s, the newest
  address written when the 60 s have passed, while the address itself is still applied at once
  (yes = (a))?

## Context

B3.9: a Set IP MUST be accepted without preconditions and stored, and since 2026-12-05 it is
applied and logged even above the discovery rate limit; only its reply is limited. Set IP carries
no authentication. It is taken from the radio's own link (limited broadcast) or its subnet.

fw's figures from the store (store map, 0104): two store sectors of 128 KiB; a Set IP writes one
configuration record of 64 bytes typically, 288 bytes at most; about 2,000 records per erase
typically and about 440 at most; an unchanged address writes nothing, so only alternating
addresses wear the store. With 10,000 erase cycles per sector (the STM32H7 datasheet minimum, fw's
assumption, not in the HIS), the store lasts about 40 million alternating Set IPs typically and
about 9 million at most. A sustained flood at an assumed 50 per second would wear it out in about
9 days typically and about 2 days at most. Each Set IP also closes the sockets and resets the
CH394 set-up, so the real rate is lower, but it is not measured.

A worn store loses the configuration, the C-3 limits and the calibration set, and C-3 that cannot
be read keeps TX closed (A1.6 "Store writes"; 0072): safe, but the unit then needs the controller.

## Decision (proposed default, (a))

1. A Set IP is applied at once and logged as B3.9 says; the cap concerns only its store write.
2. At most one store write from Set IP per 60 s. A Set IP within 60 s of the last such write is
   applied in RAM, and the newest address is written once the 60 s have passed, unless it equals
   the stored one. So the store holds the last address at most 60 s after the last Set IP.
3. A reset or power loss inside the 60 s starts with the last stored address (A1.6 C-1), with the
   fallback of C-4 as before.
4. With 60 s the store takes at most 1,440 Set IP records a day: about 3.3 erases a day at the
   largest record size (440 records per erase), so about 16.7 years for 2 × 10,000 erases, and far
   longer at the typical size. 10 s would give about 2.8 years at the largest size (fw's figures,
   corrected 2026-12-05); about 36 s is the shortest that reaches 10 years.
5. Other store writes (authenticated management writes, the calibration set) are not capped by
   this decision.

## Alternatives considered

- (b) Drop the store write of a Set IP within the 60 s: the address applies in RAM only, and a
  start uses the last stored one, which may be older than the last Set IP the host saw answered.
- (c) No cap: record it as a known limit beside B11.14's. A flood on the radio's own link can then
  wear the store in days.
- (d) Rate-limit Set IP itself. It is against B3.9's "no preconditions" and 0008 point 6.

## Cost

- Spec text: B3.9 (a sentence: the store write follows at most every 60 s), A1.6 C-1, and one
  test: 20 Set IPs alternating between two addresses within 1 s: each is applied and logged; the
  store gets at most one Set IP write in any 60 s, and 60 s after the last Set IP it holds the last
  address; a `RESTART` inside the 60 s starts with the address stored before.
- Firmware: a timer for the deferred write (fw).

## Consequences

- Spec B3.9, A1.6, Annex X3 (one T-B3 test).

## Sources

- Spec B3.9, B11.14, A1.6 (C-1, C-4, "Store writes"); decisions 0008, 0065, 0072, 0104; fw's store
  figures (crates/store, the store map), as reported on 2026-12-05; STM32H7 flash endurance as fw
  assumes it (public datasheet; not checked against the HIS).
